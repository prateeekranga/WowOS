//! The App Switcher: a sheet of glass in the middle of the display with an icon for each open app, which Alt+Tab opens in place of the list
//! of windows that Windows shows. It is on only when the person has switched it on (`overview.appSwitcher`).
//!
//! The keys come from the keyboard hook (`wowos_shell::keys`), whose thread hands each step to `Switcher::step`. Everything that follows
//! is done here, away from that thread: the choice is kept in the core (`wowos_shell::switcher::Cursor`), so that it is right when the page
//! is slow or not there, and letting go of Alt goes to the app that is chosen whatever the page has drawn.
//!
//! The window is made like the previews: a surface that never takes the keyboard (the program in front keeps it the whole time and does
//! not notice anything), made while the setting is on and gone when it is off, shown only after its page has drawn and said how large
//! it is. It is not an overlay: those take the keyboard and close when they lose it.
//!
//! A quick press goes to the app before this one and nothing is drawn: the sheet is asked for only when Alt is still held after
//! `SHOW_AFTER`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::displays::Display;
use wowos_shell::keys::{self, KeyHook};
use wowos_shell::model::Pane;
use wowos_shell::switcher::{Cursor, Step, order, touch};
use wowos_shell::tracker::{Front, Snapshot, in_front_now};
use wowos_shell::util::hwnd;
use wowos_shell::{PxRect, surface};
use serde::Serialize;
use tauri::{Emitter, Manager};
use windows::Win32::Foundation::HWND;

use crate::engine;
use crate::panels::{self, Placement};
use crate::previews::on_main;
use crate::store::{Shared, lock};
use crate::{commands, dry};

/// The name of the window, and of its page.
pub const LABEL: &str = "switcher";

/// How long Alt must be held after the first Tab before the sheet is drawn. Before that a press goes to the app before this one, quietly.
const SHOW_AFTER: Duration = Duration::from_millis(120);
/// How often the session is looked at while it is open.
const WATCH: Duration = Duration::from_millis(40);
/// How long Alt may be up, as far as Windows says, without the hook having said so, before the session is given up. A release that
/// the hook saw arrives as a step within a few milliseconds, so this only ever catches one that went where no hook sees (a locked screen).
const STALE: Duration = Duration::from_millis(400);
/// How much of the display's width the sheet may take. The icons get smaller before it takes more, and there is never a second row.
const WIDTH_SHARE: f64 = 0.9;
/// A window for the switcher that could not be made so many times in a row is not tried again.
const MOST_FAILURES: u32 = 3;
/// The most apps that go forward at the same moment. More than a person can ask for; this only bounds the threads.
const MOST_GOING: u64 = 3;

static GOING: AtomicU64 = AtomicU64::new(0);

/// Development builds only: a test plays the steps (`played`), so Alt counts as held although nobody holds it.
#[cfg(debug_assertions)]
static PLAYED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether Alt is held, as far as Windows says.
fn alt_held() -> bool {
    #[cfg(debug_assertions)]
    if PLAYED.load(Ordering::SeqCst) {
        return true;
    }
    keys::alt_down()
}

/// The step that a word of a test stands for. Development builds only.
#[cfg(debug_assertions)]
fn step_of(word: &str) -> Option<Step> {
    Some(match word {
        "begin" => Step::Begin { back: false },
        "begin back" => Step::Begin { back: true },
        "next" => Step::Move { back: false, repeat: false },
        "back" => Step::Move { back: true, repeat: false },
        "first" => Step::First,
        "last" => Step::Last,
        "go" => Step::Go,
        "let go" => Step::Commit,
        "escape" => Step::Cancel,
        _ => return None,
    })
}

/// An app as the page draws it: its name and the key of its icon as the dock has them.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub name: String,
    pub icon: String,
    /// One of its windows asks for attention.
    pub attention: bool,
    /// Every window of it is minimised.
    pub minimized: bool,
}

/// What the page is told to draw.
#[derive(Serialize)]
struct Show<'a> {
    token: u64,
    apps: &'a [Item],
    selected: usize,
    /// The pane the sheet was opened with, flat: `scheme`, `material` and `step`.
    #[serde(flatten)]
    pane: Pane,
    /// The room there is for the sheet, CSS pixels.
    room: Room,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
struct Room {
    width: f64,
    height: f64,
}

/// The apps to offer, in the order of last use, as the dock shows them. Each is one icon, whatever its windows.
fn items(snapshot: &Snapshot, as_dock_has: impl Fn(&str) -> Option<(String, String)>) -> Vec<Item> {
    order(&snapshot.apps, &snapshot.used)
        .into_iter()
        .map(|at| {
            let app = &snapshot.apps[at];
            let (name, icon) = as_dock_has(&app.meta.id).unwrap_or_else(|| (app.meta.name.clone(), app.meta.id.clone()));
            let minimized = app.windows.iter().all(|window| window.minimized);
            Item { id: app.meta.id.clone(), name, icon, attention: app.attention, minimized }
        })
        .collect()
}

/// The snapshot in step with who has the keyboard `now`: which window, and whether it is an ordinary one of WowOS's own (Settings). The tracker's
/// word alone is not enough. With Settings in front it goes on naming the app behind it, as the menu bar does, but someone who presses Alt+Tab
/// there means that very app. And it hears of an app that was just gone to a moment later than the next quick Alt+Tab can come.
fn as_of_now(mut snapshot: Snapshot, (window, ours): (isize, bool)) -> Snapshot {
    if ours {
        snapshot.front = Front::default();
    } else if let Some(app) = snapshot.apps.iter().find(|app| app.windows.iter().any(|known| known.id == window)) {
        let id = app.meta.id.clone();
        touch(&mut snapshot.used, &id);
        snapshot.front.app_id = Some(id);
    }
    snapshot
}

/// Whether the app in front is the first of the list, which is where the choice starts from. It is not when the desktop is in front, or a
/// window of WowOS's own, or an app that has all its windows put away (the list has it after the others).
fn front_first(snapshot: &Snapshot, apps: &[Item]) -> bool {
    apps.first().is_some_and(|first| snapshot.front.app_id.as_deref() == Some(first.id.as_str()))
}

/// Whether there is somewhere to go: another app than the one in front, or any app at all when the thing in front is none of them.
fn something_to_go_to(count: usize, front_first: bool) -> bool {
    count > usize::from(front_first)
}

/// Whether the app has a window to go to. One that ended while the sheet was up is not started again by letting go of Alt.
fn has_window(snapshot: &Snapshot, id: &str) -> bool {
    snapshot.apps.iter().any(|app| app.meta.id == id && !app.windows.is_empty())
}

/// The room for the sheet in CSS pixels: most of the display's width, and all of its height.
fn room(display: PxRect, scale: f64) -> Room {
    Room { width: (f64::from(display.width()) / scale * WIDTH_SHARE).floor().max(0.0), height: (f64::from(display.height()) / scale).floor().max(0.0) }
}

/// Where the sheet goes: in the middle of the display, as large as the page says it is.
fn centred(display: PxRect, size: (i32, i32)) -> PxRect {
    let left = display.left + (display.width() - size.0) / 2;
    let top = display.top + (display.height() - size.1) / 2;
    PxRect::new(left, top, left + size.0, top + size.1)
}

/// What is open: the apps as they were when it opened, and where the choice stands.
struct Session {
    number: u64,
    apps: Vec<Item>,
    cursor: Cursor,
    since: Instant,
    /// The page has been asked to draw, and this is what it was asked: until it says so there is nothing to show.
    token: Option<u64>,
    /// The window is on the screen.
    shown: bool,
    display: Option<Display>,
    pane: Pane,
}

#[derive(Default)]
struct Record {
    /// The native window, 0 until it is made.
    window: isize,
    making: bool,
    failures: u32,
    /// The page has loaded and is listening.
    loaded: bool,
    session: Option<Session>,
}

impl Record {
    /// Where the choice stands, for a page that is on the screen. One that still draws is told when it has.
    fn chosen(&self) -> Option<usize> {
        self.session.as_ref().filter(|session| session.shown).map(|session| session.cursor.at())
    }
}

#[derive(Default)]
pub struct Switcher {
    record: Mutex<Record>,
    /// The last number given to an opening or to something the page was sent.
    last: AtomicU64,
    /// How often it was opened with the sheet drawn, and how often it went quietly. For the report.
    drawn: AtomicU64,
    quiet: AtomicU64,
}

impl Switcher {
    fn next(&self) -> u64 {
        self.last.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// The native window, once it is made.
    pub fn window(&self) -> Option<HWND> {
        Some(lock(&self.record).window).filter(|window| *window != 0).map(hwnd)
    }

    pub fn is_open(&self) -> bool {
        lock(&self.record).session.is_some()
    }

    /// For the report: whether the page is listening, how often the sheet was drawn, and how often it was not needed.
    pub fn line(&self) -> String {
        let loaded = lock(&self.record).loaded;
        let (drawn, quiet) = (self.drawn.load(Ordering::Relaxed), self.quiet.load(Ordering::Relaxed));
        format!("switcher listening={loaded} open={} drawn={drawn} quiet={quiet}", self.is_open())
    }

    /// Sees to it that there is a window while it is `wanted`, and none while it is not: not made for those who do not use it, and nothing
    /// is held while it is closed. Waits for nothing. For the look thread.
    pub fn fit(&self, shared: &Arc<Shared>, wanted: bool) {
        let mut record = lock(&self.record);
        if !wanted {
            let was = std::mem::take(&mut *record);
            // One that is being made is given up when it is there.
            record.making = was.making;
            drop(record);
            if was.window != 0 {
                destroy(shared);
            }
            return;
        }
        if record.window != 0 || record.making || record.failures >= MOST_FAILURES {
            return;
        }
        record.making = true;
        drop(record);
        let maker = shared.clone();
        if let Err(error) = thread::Builder::new().name("wowos-switcher-make".into()).spawn(move || make(&maker)) {
            log::error!("cannot create {LABEL}: the thread that makes it could not be started ({error})");
            let mut record = lock(&self.record);
            (record.making, record.failures) = (false, record.failures + 1);
        }
    }

    /// The page has loaded and is listening.
    pub fn loaded(&self) {
        lock(&self.record).loaded = true;
    }

    /// The page is gone and being loaded again: what is on the screen is blank. The choice goes on without it.
    pub fn page_lost(&self, shared: &Shared) {
        let (window, shown) = {
            let mut record = lock(&self.record);
            record.loaded = false;
            let shown = record.session.as_mut().is_some_and(|session| std::mem::take(&mut session.shown));
            (record.window, shown)
        };
        if shown {
            on_main(shared, move |core| core.switcher.put_away(core, window));
        }
    }

    /// One step of the keys, from the thread of the keyboard hook: it only counts, hands over, and goes on.
    pub fn step(&self, shared: &Arc<Shared>, step: Step) {
        match step {
            Step::Begin { .. } => self.begin(shared, step),
            Step::Commit | Step::Go => {
                let target = self.end(shared);
                if let Some(id) = target {
                    go_to(shared, id);
                }
            }
            Step::Cancel => {
                self.end(shared);
            }
            Step::Move { .. } | Step::First | Step::Last => self.moved(shared, step),
        }
    }

    /// Plays a step as if the keys had made it, for a test that must not press a key: someone else's program would get it. Only in a dry run,
    /// where going to an app does nothing. Development builds only.
    #[cfg(debug_assertions)]
    pub fn played(&self, shared: &Arc<Shared>, word: &str) -> Result<(), String> {
        let step = step_of(word).ok_or("no such step")?;
        if !dry::is_on() {
            return Err("only in a dry run".into());
        }
        PLAYED.store(!matches!(step, Step::Go | Step::Commit | Step::Cancel), Ordering::SeqCst);
        self.step(shared, step);
        Ok(())
    }

    /// The first Tab. With no app to go to nothing is drawn.
    fn begin(&self, shared: &Arc<Shared>, step: Step) {
        // The dock is asked after the snapshot is let go of: two locks are never held together.
        let snapshot = lock(&shared.snapshot).clone();
        let snapshot = as_of_now(snapshot, in_front_now());
        let apps = items(&snapshot, |id| shared.dock_app(id).map(|app| (app.name, app.icon)));
        let in_front = front_first(&snapshot, &apps);
        if !something_to_go_to(apps.len(), in_front) {
            KeyHook::switcher_over();
            return;
        }
        let number = self.next();
        let mut cursor = Cursor::new(apps.len(), in_front);
        cursor.apply(step);
        let pane = shared.pane();
        let session = Session { number, apps, cursor, since: Instant::now(), token: None, shown: false, display: None, pane };
        // One that was left open (a release that was never seen) is replaced.
        let before = lock(&self.record).session.replace(session);
        if before.is_some_and(|before| before.token.is_some()) {
            let window = lock(&self.record).window;
            on_main(shared, move |core| core.switcher.put_away(core, window));
        }
        let watcher = shared.clone();
        if let Err(error) = thread::Builder::new().name("wowos-switcher-watch".into()).spawn(move || watch(&watcher, number)) {
            log::warn!("the switcher cannot be watched ({error}); it is given up");
            self.close(shared);
        }
    }

    fn moved(&self, shared: &Shared, step: Step) {
        let changed = lock(&self.record).session.as_mut().is_some_and(|session| session.cursor.apply(step));
        if changed {
            self.tell(shared);
        }
    }

    /// Tells the page which app is chosen, from any thread. The choice is looked up at the moment of telling, always on the main thread: so the
    /// last word to the page is what holds, whichever of a key, the pointer and the page's own word that it has drawn came last.
    fn tell(&self, shared: &Shared) {
        on_main(shared, |core| {
            let chosen = lock(&core.switcher.record).chosen();
            if let Some(selected) = chosen {
                let _ = core.app.emit_to(LABEL, "switcher://move", serde_json::json!({ "selected": selected }));
            }
        });
    }

    /// Ends what is open, from any thread, and says which app it chose. Puts the sheet away when it was up.
    fn end(&self, shared: &Shared) -> Option<String> {
        let (window, session) = {
            let mut record = lock(&self.record);
            (record.window, record.session.take())
        };
        let session = session?;
        // Asked to draw is enough: Alt is often let go while the page is at it, and it must not go on for nobody.
        if session.token.is_some() {
            on_main(shared, move |core| core.switcher.put_away(core, window));
        }
        if session.token.is_none() {
            self.quiet.fetch_add(1, Ordering::Relaxed);
        }
        session.apps.get(session.cursor.at()).map(|item| item.id.clone())
    }

    /// Ends whatever is open when it is not a key that does, from any thread, and gives its keys back at once. Nothing is gone to.
    pub fn close(&self, shared: &Shared) {
        KeyHook::switcher_over();
        self.end(shared);
    }

    /// The sheet is asked for. Main thread.
    fn show(&self, shared: &Arc<Shared>, number: u64) {
        let Some(screen) = shared.screen_in_use() else { return };
        let token = self.next();
        let display = screen.display;
        let show = {
            let mut record = lock(&self.record);
            let (window, loaded) = (record.window, record.loaded);
            let Some(session) = record.session.as_mut().filter(|session| session.number == number && session.token.is_none()) else { return };
            if window == 0 || !loaded {
                // Blind: the keys still count, and Alt let go goes to the right app.
                return;
            }
            session.token = Some(token);
            session.display = Some(display.clone());
            serde_json::to_value(Show {
                token,
                apps: &session.apps,
                selected: session.cursor.at(),
                pane: session.pane,
                room: room(display.bounds, display.scale),
            })
        };
        let Ok(show) = show else { return };
        // Before the page is told: it measures what it draws.
        engine::set_scale(&shared.app, LABEL, display.scale);
        shared.engine_visible(LABEL, true);
        let _ = shared.app.emit_to(LABEL, "switcher://show", show);
    }

    /// The page has drawn what `switcher://show` asked for and says how large it is. Main thread.
    pub fn ready(&self, shared: &Shared, token: u64, width: f64, height: f64, pad: f64) -> Placement {
        let (window, display, pane) = {
            let mut record = lock(&self.record);
            let window = record.window;
            // Alt may have been let go while the page drew: then nothing is shown.
            let Some(session) = record.session.as_mut().filter(|session| session.token == Some(token)) else {
                return Placement { backdrop: None };
            };
            let Some(display) = session.display.clone() else { return Placement { backdrop: None } };
            session.shown = true;
            (hwnd(window), display, session.pane)
        };
        let scale = display.scale;
        let size = panels::panel_size(width, height, scale, display.bounds);
        let content = centred(display.bounds, size);
        surface::place(window, panels::grown(content, panels::shadow_room(pad, scale)));
        if !surface::is_visible(window) {
            surface::show(window, false);
        }
        surface::raise(window);
        self.drawn.fetch_add(1, Ordering::Relaxed);
        // Whatever was chosen while the page drew.
        self.tell(shared);
        Placement { backdrop: shared.glass.backdrop(LABEL, display.bounds, content, pane) }
    }

    /// The pointer is on the icon of this app, or has clicked it (`go`). Main thread.
    pub fn pick(&self, shared: &Arc<Shared>, id: &str, go: bool) {
        {
            let mut record = lock(&self.record);
            let Some(session) = record.session.as_mut() else { return };
            let Some(at) = session.apps.iter().position(|item| item.id == id) else { return };
            session.cursor.put(at);
        }
        if go {
            // Alt is still held, and may stay so.
            self.close(shared);
            go_to(shared, id.to_owned());
        } else {
            self.tell(shared);
        }
    }

    /// Main thread.
    fn put_away(&self, shared: &Shared, window: isize) {
        if window != 0 {
            surface::hide(hwnd(window));
        }
        let _ = shared.app.emit_to(LABEL, "switcher://hide", ());
        shared.engine_visible(LABEL, false);
    }
}

/// Looks at one opening until it is over: asks for the sheet when Alt has been held long enough, and gives the opening up when Windows says
/// that Alt is up and the hook has not said so.
fn watch(shared: &Arc<Shared>, number: u64) {
    let mut up_since: Option<Instant> = None;
    let mut asked = false;
    loop {
        thread::sleep(WATCH);
        let since = {
            let record = lock(&shared.switcher.record);
            match &record.session {
                Some(session) if session.number == number => session.since,
                // Over, or another one has begun.
                _ => return,
            }
        };
        if !asked && since.elapsed() >= SHOW_AFTER {
            asked = true;
            on_main(shared, move |core| core.switcher.show(core, number));
        }
        if alt_held() {
            up_since = None;
        } else if up_since.get_or_insert_with(Instant::now).elapsed() >= STALE {
            log::debug!("switcher: Alt is up and nobody said so; given up");
            let ours = lock(&shared.switcher.record).session.as_ref().is_some_and(|session| session.number == number);
            if ours {
                shared.switcher.close(shared);
            }
            return;
        }
    }
}

/// Brings the app forward as asking for it by name does: the window of it used last, back from the taskbar if it is minimised. On a thread of its
/// own, since that waits for Windows.
fn go_to(shared: &Arc<Shared>, id: String) {
    // One that has ended is not started again, here or when `activate_app_now` looks once more: letting go of Alt never starts anything.
    let runs = has_window(&lock(&shared.snapshot), &id);
    if !runs || dry::would("go to an app with the App Switcher") {
        return;
    }
    if GOING.fetch_add(1, Ordering::SeqCst) >= MOST_GOING {
        GOING.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    let shared = shared.clone();
    let started = thread::Builder::new().name("wowos-switcher-go".into()).spawn(move || {
        commands::activate_app_now(&shared, &id, false);
        GOING.fetch_sub(1, Ordering::SeqCst);
    });
    if started.is_err() {
        GOING.fetch_sub(1, Ordering::SeqCst);
    }
}

fn destroy(shared: &Shared) {
    if let Some(window) = shared.app.get_webview_window(LABEL) {
        let _ = window.destroy();
    }
}

fn make(shared: &Arc<Shared>) {
    crate::wait_until_gone(&shared.app, LABEL);
    let made = crate::create_surface(&shared.app, LABEL, false);
    let mut record = lock(&shared.switcher.record);
    record.making = false;
    match made {
        Ok(window) => {
            (record.window, record.failures) = (window, 0);
            drop(record);
            // Nothing to draw until Alt+Tab.
            shared.engine_visible(LABEL, false);
        }
        Err(error) => {
            record.failures += 1;
            log::error!("cannot create {LABEL}: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use wowos_shell::tracker::{AppMeta, AppSnapshot, WindowSnapshot};

    use super::*;

    fn app(id: &str, minimized: bool, attention: bool) -> AppSnapshot {
        let meta = AppMeta { id: id.into(), name: format!("name of {id}"), aumid: None, exe: None, elevated: false };
        AppSnapshot { meta, attention, windows: vec![WindowSnapshot { id: 1, title: String::new(), minimized }] }
    }

    #[test]
    fn the_items_are_in_the_order_of_last_use_with_the_names_and_icons_the_dock_has() {
        let snapshot = Snapshot {
            apps: vec![app("a", false, false), app("b", true, true), app("c", false, false)],
            used: vec!["c".into(), "a".into(), "b".into()],
            ..Snapshot::default()
        };
        let dock = |id: &str| (id == "a").then(|| ("Files".to_owned(), ":files".to_owned()));
        let shown = items(&snapshot, dock);
        assert_eq!(shown.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
        assert_eq!((shown[1].name.as_str(), shown[1].icon.as_str()), ("Files", ":files"));
        assert_eq!((shown[0].name.as_str(), shown[0].icon.as_str()), ("name of c", "c"), "an app that the dock does not show is named as it is");
        assert!(shown[2].minimized && shown[2].attention && !shown[0].minimized);
    }

    #[test]
    fn the_sheet_is_in_the_middle_and_takes_at_most_nine_tenths_of_the_width() {
        let display = PxRect { left: 1920, top: 0, right: 3840, bottom: 1080 };
        assert_eq!(centred(display, (600, 200)), PxRect { left: 2580, top: 440, right: 3180, bottom: 640 });
        assert_eq!(room(display, 1.0), Room { width: 1728.0, height: 1080.0 });
        assert_eq!(room(display, 1.5), Room { width: 1152.0, height: 720.0 });
    }

    fn in_front(id: Option<&str>) -> Front {
        Front { app_id: id.map(str::to_owned), ..Front::default() }
    }

    #[test]
    fn a_single_app_is_somewhere_to_go_only_when_it_is_not_in_front() {
        let one = |front| Snapshot { apps: vec![app("a", false, false)], used: vec!["a".into()], front, ..Snapshot::default() };
        for (front, goes) in [(in_front(Some("a")), false), (in_front(None), true), (in_front(Some("an app that is not listed")), true)] {
            let snapshot = one(front);
            let apps = items(&snapshot, |_| None);
            assert_eq!(something_to_go_to(apps.len(), front_first(&snapshot, &apps)), goes);
        }
        assert!(!something_to_go_to(0, false), "no app, nowhere to go");
        assert!(!something_to_go_to(0, true));
        assert!(items(&Snapshot::default(), |_| None).is_empty());
    }

    #[test]
    fn the_choice_starts_on_the_app_in_front_only_when_the_list_has_it_first() {
        let snapshot = |front: Option<&str>, used: &[&str]| Snapshot {
            apps: vec![app("a", false, false), app("b", true, false)],
            used: used.iter().map(|id| (*id).to_owned()).collect(),
            front: in_front(front),
            ..Snapshot::default()
        };
        let first = |snapshot: &Snapshot| front_first(snapshot, &items(snapshot, |_| None));
        assert!(first(&snapshot(Some("a"), &["a", "b"])));
        assert!(!first(&snapshot(None, &["a", "b"])), "the desktop is in front");
        assert!(!first(&snapshot(Some("b"), &["b", "a"])), "an app with all its windows put away is listed after the others");
        assert!(!first(&Snapshot::default()), "no app at all");
    }

    #[test]
    fn who_is_in_front_is_asked_of_windows_when_the_first_tab_comes() {
        let window = |mut app: AppSnapshot, id: isize| {
            app.windows[0].id = id;
            app
        };
        let apps = vec![window(app("a", false, false), 1), window(app("b", false, false), 2), window(app("c", true, false), 3)];
        let snapshot = Snapshot { apps, used: vec!["a".into(), "b".into(), "c".into()], front: in_front(Some("a")), ..Snapshot::default() };
        // The first app that the first Tab chooses, with the keyboard where Windows says it is.
        let first = |now: (isize, bool)| {
            let snapshot = as_of_now(snapshot.clone(), now);
            let apps = items(&snapshot, |_| None);
            let mut cursor = Cursor::new(apps.len(), front_first(&snapshot, &apps));
            cursor.apply(Step::Begin { back: false });
            apps[cursor.at()].id.clone()
        };
        assert_eq!(first((1, false)), "b", "from the app in front to the one before it");
        assert_eq!(first((99, true)), "a", "from Settings to the app behind it");
        assert_eq!(first((2, false)), "a", "b was gone to a moment ago and the tracker has not heard of it: back to a");
        assert_eq!(first((3, false)), "a", "the same with one that is still coming back from the taskbar");
        assert_eq!(first((99, false)), "b", "a dialog, a menu or nothing at all: the tracker knows whose it is");
        // The sheet has the one that is in front first, also when the tracker has not heard of it yet.
        let offered = items(&as_of_now(snapshot.clone(), (2, false)), |_| None);
        assert_eq!(offered.iter().map(|app| app.id.as_str()).collect::<Vec<_>>(), ["b", "a", "c"]);
    }

    #[test]
    fn a_page_is_told_of_the_choice_only_while_it_is_on_the_screen() {
        let mut record = Record::default();
        assert_eq!(record.chosen(), None, "nothing is open");
        let apps = items(&Snapshot { apps: vec![app("a", false, false), app("b", false, false)], ..Snapshot::default() }, |_| None);
        let mut cursor = Cursor::new(apps.len(), true);
        cursor.apply(Step::Begin { back: false });
        let pane = Pane::default();
        record.session = Some(Session { number: 1, apps, cursor, since: Instant::now(), token: Some(2), shown: false, display: None, pane });
        assert_eq!(record.chosen(), None, "the page still draws");
        record.session.as_mut().unwrap().shown = true;
        assert_eq!(record.chosen(), Some(1));
        record.session.as_mut().unwrap().cursor.put(0);
        assert_eq!(record.chosen(), Some(0), "what is chosen now, and not what was when it was shown");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_test_can_play_each_step_by_its_word_and_nothing_else() {
        let words = ["begin", "begin back", "next", "back", "first", "last", "go", "let go", "escape"];
        let steps: Vec<_> = words.iter().map(|word| step_of(word).expect(word)).collect();
        assert!((1..steps.len()).all(|i| !steps[..i].contains(&steps[i])), "each word is a step of its own");
        assert!(step_of("").is_none() && step_of("Begin").is_none());
        assert_eq!(alt_held(), keys::alt_down(), "as long as nothing is played, Windows is asked");
    }

    #[test]
    fn an_app_that_has_ended_is_not_gone_to() {
        let snapshot = Snapshot { apps: vec![app("a", false, false), app("b", true, false)], ..Snapshot::default() };
        assert!(has_window(&snapshot, "a") && has_window(&snapshot, "b"), "an app that is put away is gone to as well");
        assert!(!has_window(&snapshot, "gone"));
        let mut windowless = app("c", false, false);
        windowless.windows.clear();
        assert!(!has_window(&Snapshot { apps: vec![windowless], ..Snapshot::default() }, "c"));
    }
}
