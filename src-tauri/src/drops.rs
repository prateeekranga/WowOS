//! What is dragged onto the dock from other programs: the program's half of `wowos_shell::drops`.
//!
//! Windows says what is dragged and where the pointer is; only the dock's page knows which icon is there, because the icons
//! grow and move under the pointer. So there is a conversation. The page is told where the pointer is (`dock://files`), moves
//! as it does for a pointer of its own, and answers with the item that is there (`files_aim`). What that item does with what is
//! dragged is decided here and not there: the page is told only which item takes it (`dock://files-takes`), and never what it
//! is. No path is sent to a page or written to the log.
//!
//! While something is dragged, the program it comes from waits for every answer. So `over` never waits for the page: it goes by
//! the page's last answer, which is a frame or two old. When it is let go the page is asked once more, for exactly that point,
//! and waited for, though not for long (`ANSWER_BY`). Without an answer nothing is done, rather than something with the wrong app.
//!
//! Folders that are dragged can stay in the dock: the page is told that there is nothing else among what is dragged (`folders`),
//! and may then name a place between the kept folders instead of an item. That they are folders is found out on a thread, and so
//! is whether the place of a kept folder answers when it is on a server: until that is known the dock takes nothing there.
//!
//! An app over which something is held for a while comes forward, one window after the other, so that what is dragged can be
//! dropped in it. The dock stands where the taskbar was, and the taskbar does this.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::com::ComGuard;
use wowos_shell::dock_model::ID_DOWNLOADS;
use wowos_shell::drops::{self, Aim, Host, Load, Words};
use wowos_shell::model::KeptFolder;
use wowos_shell::open_with::{self, Way};
use wowos_shell::util::hwnd;
use wowos_shell::{control, dock_model, folders, places, surface};
use serde_json::json;
use tauri::Emitter;

use crate::pointer::in_window_css;
use crate::slots::Slots;
use crate::store::{Shared, lock};
use crate::{commands, dry};

/// The page is told where the pointer is no more often than this.
const TELL_EVERY: Duration = Duration::from_millis(12);
/// A question that has had no answer is asked again after this long, while the pointer rests.
const ASK_AGAIN: Duration = Duration::from_millis(250);
/// How long the page has for its answer when something was let go. The other program waits as long.
const ANSWER_BY: Duration = Duration::from_millis(500);
/// How long what is not known yet when something is let go may still take to be found out.
const KNOWN_BY: Duration = Duration::from_millis(300);
/// How long something is held over an app until a window of it comes forward, and how long that one has until the next does.
const HOLD_FIRST: Duration = Duration::from_millis(700);
const HOLD_NEXT: Duration = Duration::from_millis(1200);
/// The most characters of the words the page sends for the pointer.
const MOST_WORDS: usize = 120;

/// The threads that ask whether the place of a folder answers, one for each folder, with those that have not come back.
static ASKING: Slots = Slots::new("folder-place", 4);

// The conversation with the page ----------------------------------------------------------------------

/// What is at a point of the dock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    /// The item with this id.
    Item(String),
    /// A place where a folder can stay: in front of the kept folder with this id, or behind them all.
    Place(Option<String>),
}

impl Spot {
    fn item(&self) -> Option<&str> {
        match self {
            Spot::Item(id) => Some(id),
            Spot::Place(_) => None,
        }
    }
}

/// What the page answered: to which question, what is there, and the words for something that is given the paths.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Answer {
    ask: u64,
    spot: Option<Spot>,
    words: String,
}

/// Questions are numbered, and the numbers go on from one drag to the next: a late answer is then known for what it is.
#[derive(Debug, Default)]
struct Talk {
    asked: u64,
    /// The first question of the drag that is over the dock now.
    first: Option<u64>,
    answer: Option<Answer>,
}

impl Talk {
    fn begin(&mut self) {
        self.first = Some(self.asked + 1);
        self.answer = None;
    }

    fn end(&mut self) {
        self.first = None;
        self.answer = None;
    }

    fn ask(&mut self) -> u64 {
        self.asked += 1;
        self.asked
    }

    /// Takes an answer to a question of this drag that is not older than the one there is. The page answers a question again
    /// when its icons move under a pointer that rests.
    fn take(&mut self, answer: Answer) -> bool {
        let fits = self.first.is_some_and(|first| (first..=self.asked).contains(&answer.ask))
            && self.answer.as_ref().is_none_or(|last| last.ask <= answer.ask);
        if fits {
            self.answer = Some(answer);
        }
        fits
    }
}

/// What has been dragged onto the dock so far. For the report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DropCounts {
    pub listening: bool,
    pub drags: u64,
    pub let_go: u64,
    pub opened: u64,
    pub kept: u64,
    pub filled: u64,
    pub unanswered: u64,
    pub raised: u64,
}

/// The shared side of it: what the page's command and the report need.
#[derive(Default)]
pub struct Drops {
    talk: Mutex<Talk>,
    answered: Condvar,
    listening: AtomicBool,
    drags: AtomicU64,
    let_go: AtomicU64,
    opened: AtomicU64,
    kept: AtomicU64,
    filled: AtomicU64,
    unanswered: AtomicU64,
    raised: AtomicU64,
}

impl Drops {
    /// The page's answer to question `ask`. Its words are not trusted: they are cut to a length and lose their control characters.
    pub fn answer(&self, ask: u64, spot: Option<Spot>, words: &str) {
        let words = words.chars().filter(|c| !c.is_control()).take(MOST_WORDS).collect();
        if lock(&self.talk).take(Answer { ask, spot, words }) {
            self.answered.notify_all();
        }
    }

    /// The answer to question `ask` or a later one, waited for.
    fn wait_for(&self, ask: u64, patience: Duration) -> Option<Answer> {
        let until = Instant::now() + patience;
        let mut talk = lock(&self.talk);
        loop {
            if let Some(answer) = talk.answer.as_ref().filter(|answer| answer.ask >= ask) {
                return Some(answer.clone());
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            talk = self.answered.wait_timeout(talk, left).unwrap_or_else(|poisoned| poisoned.into_inner()).0;
        }
    }

    pub fn counts(&self) -> DropCounts {
        let of = |count: &AtomicU64| count.load(Ordering::Relaxed);
        DropCounts {
            listening: self.listening.load(Ordering::Relaxed),
            drags: of(&self.drags),
            let_go: of(&self.let_go),
            opened: of(&self.opened),
            kept: of(&self.kept),
            filled: of(&self.filled),
            unanswered: of(&self.unanswered),
            raised: of(&self.raised),
        }
    }
}

fn count(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

// Holding over an app ------------------------------------------------------------------------------------

/// Something held over an icon: says when the next window of the app is due. One look at a time, with the time given.
#[derive(Debug, Default)]
struct Hold {
    item: Option<String>,
    since: Option<Instant>,
    /// How many windows have come forward.
    shown: u32,
}

impl Hold {
    /// The number of the window that is due now, counted from 0. Another item begins anew.
    fn step(&mut self, item: Option<&str>, now: Instant) -> Option<u32> {
        if self.item.as_deref() != item {
            *self = Hold { item: item.map(str::to_owned), since: Some(now), shown: 0 };
            return None;
        }
        let since = self.since.filter(|_| item.is_some())?;
        let due = HOLD_FIRST + HOLD_NEXT * self.shown;
        if now.saturating_duration_since(since) < due {
            return None;
        }
        self.shown += 1;
        Some(self.shown - 1)
    }
}

/// The order in which the windows of an app come forward: the one used last first, and the one in front already, which needs no
/// help, at the end. Empty when that is the only one. `nearest_first` is the order they have on the screen.
fn turns(mut nearest_first: Vec<isize>, front: Option<isize>) -> Vec<isize> {
    if let Some(at) = front.and_then(|front| nearest_first.iter().position(|window| *window == front)) {
        let front = nearest_first.remove(at);
        if !nearest_first.is_empty() {
            nearest_first.push(front);
        }
    }
    nearest_first
}

// What becomes of it --------------------------------------------------------------------------------------

/// What is done with what is dragged at a spot of the dock.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Verdict {
    Nothing,
    App { name: String, way: Way },
    Folder(String),
    /// It stays in the dock.
    Keep,
}

/// The folder of Windows' that a dock item stands for.
fn folder_of(id: &str) -> Option<&'static str> {
    let other = if id == ID_DOWNLOADS { downloads_in_a_test() } else { None };
    other.or_else(|| commands::item_target(id).filter(|target| target.starts_with("shell:")))
}

/// Development builds only: the folder that stands for the person's Downloads, with `WOWOS_DROP_FOLDER`.
pub(crate) fn downloads_in_a_test() -> Option<&'static str> {
    #[cfg(debug_assertions)]
    return rehearsal::folder();
    #[cfg(not(debug_assertions))]
    None
}

fn verdict(shared: &Shared, id: &str, load: &Load) -> Verdict {
    if let Some(folder) = folder_of(id) {
        // Its own handler says what becomes of it, whatever it is.
        return Verdict::Folder(folder.to_owned());
    }
    if load.more || load.paths.is_empty() || dock_model::is_reserved(id) || !shared.knows_app(id) {
        return Verdict::Nothing;
    }
    let meta = shared.describe(id);
    match open_with::way(id, shared.listed(id).as_ref(), meta.exe.as_deref()).filter(|way| open_with::takes(way, &load.paths)) {
        Some(way) => Verdict::App { name: meta.name, way },
        None => Verdict::Nothing,
    }
}

/// Something that a thread finds out while the other program waits for nobody.
type Known<T> = Arc<OnceLock<T>>;

/// Has a thread find out whether `path` can be asked about without a long wait.
fn ask_place(path: &str) -> Known<bool> {
    let known = Known::default();
    // An earlier question about it that has not come back yet is an answer too.
    let Ok(place) = ASKING.take(&path.to_lowercase()) else {
        let _ = known.set(false);
        return known;
    };
    let (tell, path) = (known.clone(), path.to_owned());
    let started = thread::Builder::new().name("wowos-ask-place".into()).spawn(move || {
        let _place = place;
        let _ = tell.set(places::answers(&path));
    });
    if started.is_err() {
        let _ = known.set(false);
    }
    known
}

/// Has a thread look whether everything that is dragged is a folder that the dock can keep, and which.
fn ask_folders(load: &Load) -> Known<Vec<KeptFolder>> {
    let known = Known::default();
    if load.more || load.paths.is_empty() || load.paths.len() > folders::MOST {
        let _ = known.set(Vec::new());
        return known;
    }
    let (tell, paths) = (known.clone(), load.paths.clone());
    let started = thread::Builder::new().name("wowos-ask-folders".into()).spawn(move || {
        let _com = ComGuard::apartment();
        // The first that is no folder ends it, so a drag of files costs next to nothing.
        let found: Option<Vec<KeptFolder>> = open_with::follow_shortcuts(paths).iter().map(|path| folders::look(path)).collect();
        let _ = tell.set(commands::worth_keeping(found.unwrap_or_default()));
    });
    if let Err(error) = started {
        log::warn!("could not start a thread for looking at what is dragged: {error}");
        let _ = known.set(Vec::new());
    }
    known
}

// The drag that is on ---------------------------------------------------------------------------------------

/// The drag that is over the dock. Only the drop thread looks at it; the lock is there because the type must say so.
#[derive(Default)]
struct Drag {
    load: Load,
    /// Its shortcuts have been replaced by what they point at, which is done when an app is first asked about.
    followed: bool,
    /// What each item answered. An app in a package takes some milliseconds to ask.
    verdicts: HashMap<String, Verdict>,
    /// Whether the places of kept folders on a server answer, by their paths.
    answering: HashMap<String, Known<bool>>,
    /// The folders that are dragged, when they are nothing else.
    folders: Known<Vec<KeptFolder>>,
    /// Where the page was last told the pointer is, and when, and whether it was told that only folders are dragged.
    told: Option<((f64, f64), Instant)>,
    told_folders: bool,
    spot: Option<Spot>,
    /// What the page was told takes it.
    taking: Option<Spot>,
    hold: Hold,
    turns: Vec<isize>,
    /// What it was let go on.
    chosen: Option<Chosen>,
}

/// What is given the paths of what was let go.
enum Chosen {
    App(String, Way),
    Place(Option<String>),
}

impl Drag {
    /// Whether it is known by now that only folders are dragged.
    fn is_folders(&self) -> bool {
        self.folders.get().is_some_and(|folders| !folders.is_empty())
    }
}

/// Whether the page is to be told where the pointer is: it has moved, or the last question is still open. Not in every call.
fn is_due(told: Option<((f64, f64), Instant)>, at: (f64, f64), answered: bool, now: Instant) -> bool {
    told.is_none_or(|(last, when)| {
        let since = now.saturating_duration_since(when);
        (last != at && since >= TELL_EVERY) || (!answered && since >= ASK_AGAIN)
    })
}

struct Dock {
    shared: Arc<Shared>,
    drag: Mutex<Drag>,
}

impl Dock {
    /// The point as the page measures it.
    fn in_page(&self, x: i32, y: i32) -> (f64, f64) {
        let window = self.shared.windows.dock.get().map(surface::bounds).unwrap_or_default();
        let scale = self.shared.dock_scale();
        in_window_css(x, y, window, scale)
    }

    /// Tells the page where the pointer is and asks what is there. `phase` is `over` or `drop`; `folders` whether what is dragged
    /// can stay in the dock.
    fn ask(&self, phase: &str, at: (f64, f64), folders: bool) -> u64 {
        let ask = lock(&self.shared.drops.talk).ask();
        let what = json!({ "phase": phase, "ask": ask, "x": at.0, "y": at.1, "folders": folders });
        let _ = self.shared.app.emit_to("dock", "dock://files", what);
        ask
    }

    /// What is done with it at this spot. None while that is still being found out.
    fn judge(&self, drag: &mut Drag, spot: Option<&Spot>) -> Option<Verdict> {
        let id = match spot {
            None => return Some(Verdict::Nothing),
            Some(Spot::Place(before)) => {
                let new = drag.folders.get()?;
                let fits = !new.is_empty() && folders::with(&self.shared.folders(), new, before.as_deref()).is_some();
                return Some(if fits { Verdict::Keep } else { Verdict::Nothing });
            }
            Some(Spot::Item(id)) => id,
        };
        if let Some(known) = drag.verdicts.get(id) {
            return Some(known.clone());
        }
        let found = if let Some(KeptFolder { path, .. }) = self.shared.folder(id) {
            // To ask Windows about it can take as long as its server does, and the other program would hang as long.
            let answers = places::remote_place(&path).is_none() || *drag.answering.entry(path.clone()).or_insert_with(|| ask_place(&path)).get()?;
            if answers { Verdict::Folder(path) } else { Verdict::Nothing }
        } else {
            if !drag.followed {
                drag.followed = true;
                drag.load.paths = open_with::follow_shortcuts(std::mem::take(&mut drag.load.paths));
            }
            verdict(&self.shared, id, &drag.load)
        };
        drag.verdicts.insert(id.to_owned(), found.clone());
        Some(found)
    }

    /// The same at the end of a drag, where a moment more can be waited for what is not known yet.
    fn judge_at_last(&self, drag: &mut Drag, spot: Option<&Spot>) -> Verdict {
        let until = Instant::now() + KNOWN_BY;
        loop {
            match self.judge(drag, spot) {
                Some(verdict) => return verdict,
                None if Instant::now() >= until => return Verdict::Nothing,
                None => thread::sleep(Duration::from_millis(5)),
            }
        }
    }

    /// Brings the next window of the app forward when that is due.
    fn hold(&self, drag: &mut Drag, item: Option<&str>, now: Instant) {
        let Some(nth) = drag.hold.step(item, now) else { return };
        if nth == 0 {
            let snapshot = lock(&self.shared.snapshot);
            let app = snapshot.apps.iter().find(|app| Some(app.meta.id.as_str()) == item);
            let windows: Vec<isize> = app.map(|app| app.windows.iter().map(|w| w.id).collect()).unwrap_or_default();
            // A minimised window can be the one in front as far as Windows is concerned; nobody sees it.
            let front = snapshot.front.window.filter(|front| app.is_some_and(|a| a.windows.iter().any(|w| w.id == *front && !w.minimized)));
            drop(snapshot);
            drag.turns = turns(control::nearest_first(&windows), front);
        }
        if drag.turns.is_empty() {
            return;
        }
        let window = drag.turns[nth as usize % drag.turns.len()];
        count(&self.shared.drops.raised);
        // It takes some hundredths of a second, for which the other program is not to wait.
        let spawned = thread::Builder::new().name("wowos-raise".into()).spawn(move || {
            if !dry::would("bring a window in front of the others") && !control::raise(hwnd(window)) {
                log::debug!("a window that something is held over would not come forward");
            }
        });
        if let Err(error) = spawned {
            log::warn!("could not start a thread for bringing a window forward: {error}");
        }
    }
}

fn aim(verdict: Verdict, words: String) -> Aim {
    match verdict {
        Verdict::Nothing => Aim::Nothing,
        Verdict::Folder(folder) => Aim::Folder(folder),
        Verdict::App { name, .. } => Aim::Paths(Words { message: words, name }),
        Verdict::Keep => Aim::Paths(Words { message: words, name: String::new() }),
    }
}

/// What the page is told takes what is dragged: an item, a place between the folders, or nothing.
fn takes_payload(taking: Option<&Spot>) -> serde_json::Value {
    match taking {
        Some(Spot::Place(before)) => json!({ "id": null, "place": { "before": before } }),
        spot => json!({ "id": spot.and_then(Spot::item), "place": null }),
    }
}

impl Host for Dock {
    fn enter(&self, load: Load) {
        count(&self.shared.drops.drags);
        *lock(&self.drag) = Drag { folders: ask_folders(&load), load, ..Drag::default() };
        lock(&self.shared.drops.talk).begin();
    }

    fn over(&self, x: i32, y: i32) -> Aim {
        let now = Instant::now();
        let at = self.in_page(x, y);
        let mut drag = lock(&self.drag);
        let answer = lock(&self.shared.drops.talk).answer.clone();
        let folders = drag.is_folders();
        if is_due(drag.told, at, answer.is_some(), now) || drag.told_folders != folders {
            (drag.told, drag.told_folders) = (Some((at, now)), folders);
            self.ask("over", at, folders);
        }
        let (spot, words) = answer.map_or((None, String::new()), |answer| (answer.spot, answer.words));
        let verdict = self.judge(&mut drag, spot.as_ref()).unwrap_or(Verdict::Nothing);
        self.hold(&mut drag, spot.as_ref().and_then(Spot::item), now);
        drag.spot = spot;
        aim(verdict, words)
    }

    fn takes(&self, yes: bool) {
        let mut drag = lock(&self.drag);
        let taking = drag.spot.clone().filter(|_| yes);
        if drag.taking != taking {
            let _ = self.shared.app.emit_to("dock", "dock://files-takes", takes_payload(taking.as_ref()));
            drag.taking = taking;
        }
    }

    fn leave(&self) {
        *lock(&self.drag) = Drag::default();
        lock(&self.shared.drops.talk).end();
        let _ = self.shared.app.emit_to("dock", "dock://files", json!({ "phase": "leave" }));
    }

    fn settle(&self, x: i32, y: i32) -> Aim {
        count(&self.shared.drops.let_go);
        let folders = lock(&self.drag).is_folders();
        let ask = self.ask("drop", self.in_page(x, y), folders);
        let answer = self.shared.drops.wait_for(ask, ANSWER_BY);
        lock(&self.shared.drops.talk).end();
        let mut drag = lock(&self.drag);
        let Some(answer) = answer else {
            count(&self.shared.drops.unanswered);
            log::info!("something was dropped on the dock, but its page did not say in time on what; nothing was done");
            return Aim::Nothing;
        };
        let verdict = self.judge_at_last(&mut drag, answer.spot.as_ref());
        drag.chosen = match (&verdict, answer.spot) {
            (Verdict::App { way, .. }, Some(Spot::Item(id))) => Some(Chosen::App(id, way.clone())),
            (Verdict::Keep, Some(Spot::Place(before))) => Some(Chosen::Place(before)),
            _ => None,
        };
        aim(verdict, answer.words)
    }

    fn give(&self, load: Load) {
        let mut drag = lock(&self.drag);
        match drag.chosen.take() {
            None => {}
            Some(Chosen::App(id, way)) => {
                drop(drag);
                count(&self.shared.drops.opened);
                commands::open_files(&self.shared, &id, way, load.paths);
            }
            Some(Chosen::Place(before)) => {
                let folders = drag.folders.get().cloned().unwrap_or_default();
                drop(drag);
                count(&self.shared.drops.kept);
                let shared = self.shared.clone();
                // The dock is built anew for them, which the other program is not to wait for.
                let spawned = thread::Builder::new().name("wowos-keep-folders".into()).spawn(move || {
                    commands::keep_folders(&shared, folders, before.as_deref());
                });
                if let Err(error) = spawned {
                    log::warn!("could not start a thread for keeping a folder in the dock: {error}");
                }
            }
        }
    }

    fn may_fill(&self, _: &str) -> bool {
        if dry::would("put what was dropped into a folder") {
            return false;
        }
        count(&self.shared.drops.filled);
        true
    }
}

/// Lets things be dropped on the dock from now on. Its window must exist.
pub fn start(shared: &Arc<Shared>) {
    let Some(window) = shared.windows.dock.get() else { return };
    let dock = Arc::new(Dock { shared: shared.clone(), drag: Mutex::default() });
    #[cfg(debug_assertions)]
    rehearsal::watch(window.0 as isize, dock.clone());
    match drops::listen(window.0 as isize, dock) {
        Ok(()) => shared.drops.listening.store(true, Ordering::Relaxed),
        Err(error) => log::warn!("could not start the thread that files are dropped on: {error}"),
    }
}

/// Development builds only: `WOWOS_DRAG_FILE=<file>` names a file that describes a drag from another program, so that this can be
/// tried without the pointer and without a program to drag from. One thing a line: `file <path>` for each file that is dragged,
/// then what happens, with points in physical pixels: `over <x>,<y> <milliseconds>`, `drop <x>,<y>`, `leave`. The drag is
/// played each time the file has been written, and the log says what was answered. `WOWOS_DROP_FOLDER=<folder>` stands for the
/// person's Downloads: what is dropped there goes into that folder, and its newest files are the ones that the dock shows.
#[cfg(debug_assertions)]
mod rehearsal {
    use std::path::Path;
    use std::sync::{Arc, OnceLock};
    use std::thread;
    use std::time::Duration;

    use wowos_shell::com::OleGuard;
    use wowos_shell::drops::{self, Host, Step};

    pub fn watch(window: isize, host: Arc<dyn Host>) {
        let Some(file) = std::env::var_os("WOWOS_DRAG_FILE") else { return };
        let spawned = thread::Builder::new().name("wowos-drag-file".into()).spawn(move || {
            let Some(_ole) = OleGuard::new() else { return };
            let written = |file: &Path| std::fs::metadata(file).and_then(|found| found.modified()).ok();
            let mut last = None;
            loop {
                thread::sleep(Duration::from_millis(100));
                let now = written(file.as_ref());
                if now.is_none() || now == last {
                    continue;
                }
                last = now;
                match std::fs::read_to_string(&file).ok().as_deref().and_then(parse) {
                    Some((paths, steps)) => match drops::rehearse(window, host.clone(), &paths, &steps) {
                        Ok(answers) => log::info!("drag file: played, the answers were {answers:?}"),
                        Err(code) => log::warn!("drag file: its files could not be taken up (error {code})"),
                    },
                    None => log::warn!("drag file: not understood"),
                }
            }
        });
        if let Err(error) = spawned {
            log::warn!("drag file: no thread for it: {error}");
        }
    }

    pub fn folder() -> Option<&'static str> {
        static FOLDER: OnceLock<Option<String>> = OnceLock::new();
        FOLDER.get_or_init(|| std::env::var("WOWOS_DROP_FOLDER").ok().filter(|folder| !folder.is_empty())).as_deref()
    }

    fn point(text: &str) -> Option<(i32, i32)> {
        let (x, y) = text.split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    }

    /// The files and the steps, or none when a line is not one of those.
    pub fn parse(text: &str) -> Option<(Vec<String>, Vec<Step>)> {
        let (mut paths, mut steps) = (Vec::new(), Vec::new());
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
            match what {
                "file" if !rest.trim().is_empty() => paths.push(rest.trim().to_owned()),
                "over" => {
                    let (at, time) = rest.trim().split_once(' ')?;
                    let (x, y) = point(at)?;
                    steps.push(Step::Over(x, y, Duration::from_millis(time.trim().parse().ok()?)));
                }
                "drop" => point(rest).map(|(x, y)| steps.push(Step::Drop(x, y)))?,
                "leave" => steps.push(Step::Leave),
                _ => return None,
            }
        }
        (!paths.is_empty() && !steps.is_empty()).then_some((paths, steps))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(ask: u64, item: &str) -> Answer {
        Answer { ask, spot: Some(Spot::Item(item.into())), words: "Open with %1".into() }
    }

    #[test]
    fn an_answer_counts_only_in_the_drag_it_belongs_to() {
        let mut talk = Talk::default();
        assert!(!talk.take(answer(0, "a")), "nothing is dragged");
        talk.begin();
        let first = talk.ask();
        assert!(!talk.take(answer(first + 1, "a")), "a question that was not asked");
        assert!(talk.take(answer(first, "a")));
        let second = talk.ask();
        assert!(talk.take(answer(second, "b")));
        assert!(!talk.take(answer(first, "a")), "older than the one there is");
        assert!(talk.take(answer(second, "c")), "the icons moved under a pointer that rests");
        assert_eq!(talk.answer.as_ref().unwrap().spot, Some(Spot::Item("c".into())));
        talk.end();
        assert!(!talk.take(answer(second, "c")), "the drag is over");
        talk.begin();
        assert!(!talk.take(answer(second, "c")), "an answer that comes late, in the next drag");
        assert_eq!(talk.ask(), second + 1);
    }

    #[test]
    fn the_words_of_the_page_are_cut_and_lose_their_control_characters() {
        let drops = Drops::default();
        lock(&drops.talk).begin();
        let ask = lock(&drops.talk).ask();
        drops.answer(ask, None, &format!("a\nb\u{7}{}", "c".repeat(500)));
        let words = drops.wait_for(ask, Duration::ZERO).unwrap().words;
        assert!(words.starts_with("abc") && words.chars().count() == MOST_WORDS);
    }

    #[test]
    fn the_page_is_waited_for_and_not_for_long() {
        let drops = Arc::new(Drops::default());
        lock(&drops.talk).begin();
        let old = lock(&drops.talk).ask();
        drops.answer(old, Some(Spot::Item("old".into())), "");
        let ask = lock(&drops.talk).ask();
        // An answer to an earlier question is not one to this.
        let began = Instant::now();
        assert_eq!(drops.wait_for(ask, Duration::from_millis(30)), None);
        assert!(began.elapsed() >= Duration::from_millis(30));
        let page = drops.clone();
        let answers = thread::spawn(move || {
            thread::sleep(Duration::from_millis(20));
            page.answer(ask, Some(Spot::Place(None)), "");
        });
        let found = drops.wait_for(ask, Duration::from_secs(5)).unwrap();
        assert_eq!(found.spot, Some(Spot::Place(None)));
        answers.join().unwrap();
    }

    #[test]
    fn the_page_is_told_when_the_pointer_moves_and_asked_again_when_it_does_not_answer() {
        let now = Instant::now();
        let after = |ms: u64| now + Duration::from_millis(ms);
        assert!(is_due(None, (1.0, 1.0), false, now), "the first time");
        let told = Some(((1.0, 1.0), now));
        assert!(!is_due(told, (2.0, 1.0), true, after(5)), "too soon after the last");
        assert!(is_due(told, (2.0, 1.0), true, after(12)));
        assert!(!is_due(told, (1.0, 1.0), true, after(10_000)), "it rests and has been answered");
        assert!(!is_due(told, (1.0, 1.0), false, after(200)));
        assert!(is_due(told, (1.0, 1.0), false, after(250)), "a page that was just loading");
    }

    #[test]
    fn a_window_comes_forward_after_a_while_and_the_next_after_another() {
        let begin = Instant::now();
        let at = |ms: u64| begin + Duration::from_millis(ms);
        let mut hold = Hold::default();
        assert_eq!(hold.step(Some("a"), at(0)), None);
        assert_eq!(hold.step(Some("a"), at(699)), None);
        assert_eq!(hold.step(Some("a"), at(700)), Some(0));
        assert_eq!(hold.step(Some("a"), at(760)), None);
        assert_eq!(hold.step(Some("a"), at(1899)), None);
        assert_eq!(hold.step(Some("a"), at(1900)), Some(1));
        assert_eq!(hold.step(Some("a"), at(3100)), Some(2));
        // Another item, or none, begins anew.
        assert_eq!(hold.step(Some("b"), at(3200)), None);
        assert_eq!(hold.step(Some("b"), at(3890)), None);
        assert_eq!(hold.step(Some("b"), at(3900)), Some(0));
        assert_eq!(hold.step(None, at(4000)), None);
        assert_eq!(hold.step(None, at(9000)), None, "over no icon nothing is due");
        assert_eq!(hold.step(Some("b"), at(9000)), None);
        assert_eq!(hold.step(Some("b"), at(9100)), None, "coming back begins anew");
    }

    #[test]
    fn the_window_in_front_already_has_its_turn_last_and_alone_it_has_none() {
        assert_eq!(turns(vec![1, 2, 3], Some(1)), [2, 3, 1]);
        assert_eq!(turns(vec![1, 2, 3], Some(2)), [1, 3, 2]);
        assert_eq!(turns(vec![1, 2, 3], None), [1, 2, 3]);
        assert_eq!(turns(vec![1, 2], Some(9)), [1, 2], "another app is in front");
        assert_eq!(turns(vec![1], Some(9)), [1]);
        assert!(turns(vec![1], Some(1)).is_empty());
        assert!(turns(vec![], None).is_empty());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_drag_is_described_line_by_line() {
        use wowos_shell::drops::Step;
        let text = "file C:\\a b\\c.txt\r\nfile D:\\d.png\r\n\r\nover 10,-20 300\nleave\n over 5,6 0\ndrop 5,6\n";
        let (paths, steps) = rehearsal::parse(text).unwrap();
        assert_eq!(paths, [r"C:\a b\c.txt", r"D:\d.png"]);
        let over = |x, y, ms| Step::Over(x, y, Duration::from_millis(ms));
        assert_eq!(steps, [over(10, -20, 300), Step::Leave, over(5, 6, 0), Step::Drop(5, 6)]);
        for odd in ["", "file a", "leave", "file a\nover 1,2", "file a\nover 1 2 3", "file a\ndrop", "file a\nleave\nhold 1,1", "file \nleave"] {
            assert_eq!(rehearsal::parse(odd), None, "{odd:?}");
        }
    }

    #[test]
    fn only_downloads_and_the_recycle_bin_stand_for_a_folder() {
        assert_eq!(folder_of("downloads"), Some("shell:Downloads"));
        assert_eq!(folder_of("bin"), Some("shell:RecycleBinFolder"));
        for id in ["files", "grid", "sep-1", "", "Vendor.Notes", r"c:\tools\notes.exe"] {
            assert_eq!(folder_of(id), None, "{id}");
        }
    }

    #[test]
    fn the_name_beside_the_pointer_is_the_apps_and_the_words_are_the_pages() {
        let way = Way::Package { aumid: "Vendor.Notes_x!App".into() };
        let app = aim(Verdict::App { name: "Notes".into(), way }, "Open with %1".into());
        assert_eq!(app, Aim::Paths(Words { message: "Open with %1".into(), name: "Notes".into() }));
        assert_eq!(aim(Verdict::Folder("shell:Downloads".into()), "x".into()), Aim::Folder("shell:Downloads".into()));
        assert_eq!(aim(Verdict::Keep, "Keep in Dock".into()), Aim::Paths(Words { message: "Keep in Dock".into(), name: String::new() }));
        assert_eq!(aim(Verdict::Nothing, "x".into()), Aim::Nothing);
    }

    #[test]
    fn the_page_is_told_which_item_or_which_place_takes_it() {
        assert_eq!(takes_payload(None), json!({ "id": null, "place": null }));
        assert_eq!(takes_payload(Some(&Spot::Item("a".into()))), json!({ "id": "a", "place": null }));
        assert_eq!(takes_payload(Some(&Spot::Place(None))), json!({ "id": null, "place": { "before": null } }));
        assert_eq!(takes_payload(Some(&Spot::Place(Some("folder:1".into())))), json!({ "id": null, "place": { "before": "folder:1" } }));
    }

    fn soon<T: Clone>(known: &Known<T>) -> T {
        let until = Instant::now() + Duration::from_secs(10);
        while known.get().is_none() {
            assert!(Instant::now() < until, "it is found out");
            thread::sleep(Duration::from_millis(2));
        }
        known.get().cloned().unwrap()
    }

    #[test]
    fn only_folders_can_stay_in_the_dock_and_only_when_nothing_else_is_dragged_with_them() {
        let dir = std::env::temp_dir().join(format!("wowos-keep-{}", std::process::id()));
        let (work, plans, file) = (dir.join("Work"), dir.join("Plans"), dir.join("a.txt"));
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&plans).unwrap();
        std::fs::write(&file, "x").unwrap();
        let of = |paths: &[&std::path::Path]| {
            let paths = paths.iter().map(|path| path.to_string_lossy().into_owned()).collect();
            soon(&ask_folders(&Load { paths, more: false })).iter().map(|folder| folder.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(of(&[&work, &plans]), ["Work", "Plans"]);
        assert!(of(&[&work, &file]).is_empty());
        assert!(of(&[&file]).is_empty());
        assert!(of(&[&dir.join("gone")]).is_empty());
        // Those that are not looked at are answered at once.
        let load = |count: usize, more| Load { paths: vec![work.to_string_lossy().into_owned(); count], more };
        for load in [load(0, false), load(1, true), load(folders::MOST + 1, false)] {
            assert_eq!(ask_folders(&load).get(), Some(&Vec::new()));
        }
        // Downloads has a place of its own.
        let downloads = wowos_shell::newest::downloads().unwrap().to_string_lossy().into_owned();
        assert!(commands::worth_keeping(vec![KeptFolder { path: downloads, name: "x".into() }]).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_place_that_is_there_answers() {
        assert!(soon(&ask_place(&std::env::temp_dir().to_string_lossy())));
    }
}
