//! Previews: the windows of an app, shown above its icon in the dock while the pointer rests on it, or beside it when the
//! dock is at the side of the display.
//!
//! The dock's page says on which icon the pointer has come to rest (`show_previews`). The previews have a window and a
//! page of their own. The page is told the app's windows and how large each is; it lays them out, leaves a place free
//! for the picture of each, and answers where (`previews_ready`). The window is then put at the icon, and Windows
//! draws the pictures into those places by itself (`wowos_shell::thumbnail`): this program never gets to see them.
//!
//! The window never takes the keyboard. The pointer loop notices when the pointer is neither on the icon nor on the
//! previews any more, and then they go (`follow`).
//!
//! Everything that is done to the window is done on the main thread, so that no two things get in each other's way.
//! The pages' commands run there; other threads hand over what they want done (`on_main`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::displays::Display;
use wowos_shell::layout::{css_len, px};
use wowos_shell::model::{DockPosition, Pane, Rect};
use wowos_shell::place::{EDGE, GAP_ABOVE};
use wowos_shell::thumbnail::Thumbnail;
use wowos_shell::tracker::{Snapshot, WindowSnapshot};
use wowos_shell::util::hwnd;
use wowos_shell::{PxRect, surface};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{Emitter, Manager};
use windows::Win32::Foundation::HWND;

use crate::engine;
use crate::panels::{self, AnchorAlign, AnchorSide, Placement};
use crate::pointer;
use crate::screens::Screen;
use crate::shell;
use crate::store::{Shared, lock};

/// The name of the window, and of its page.
pub const LABEL: &str = "previews";

/// How long the pointer may be away from the icon and the previews before they go. The wait begins again as long as it
/// is getting nearer to them: on its way to a window at their end, it crosses other icons of the dock.
const LEAVE: Duration = Duration::from_millis(300);
/// The same while it is on another part of the dock. The dock's page asks for the previews of another app sooner than
/// this (`NEXT_MS` in `ui/src/lib/dock/rest.ts`), so that they change places and do not go and come.
const LEAVE_ON_DOCK: Duration = Duration::from_millis(200);
/// How far beside the previews the pointer still counts as on them, and how much nearer to them it has to be to count
/// as on its way, physical pixels.
const SLACK: i32 = 8;
const NEARER: i32 = 2;

/// The pictures come in this long after the window, when the page has been drawn around them, and take this long. When one
/// app's previews take the place of another's they are simply there: a fade at every icon along the dock would be a flicker.
const FADE_AFTER: Duration = Duration::from_millis(40);
const FADE: Duration = Duration::from_millis(100);
/// How strongly the picture of a minimised window is drawn, out of 255.
const MINIMISED: u8 = 140;

/// The most windows that are shown. The page says how many there are besides.
const MOST: usize = 24;
/// A window for the previews that could not be made so many times in a row is not tried again.
const MOST_FAILURES: u32 = 3;
/// The most a length from the page may be, in CSS pixels, either way.
const PAGE_LIMIT: f64 = 32768.0;

/// Where the page has left room for the picture of a window: CSS pixels from the corner of the page.
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Place {
    pub id: isize,
    pub rect: Rect,
}

/// What the page is told to draw.
#[derive(Serialize)]
struct Show<'a> {
    token: u64,
    app: &'a str,
    /// As the dock has them: the name, and the key of the icon.
    name: &'a str,
    icon: &'a str,
    windows: Vec<Seen<'a>>,
    /// How many windows the app has besides these.
    more: usize,
    /// The pane the previews were opened with, flat: `scheme`, `material` and `step`.
    #[serde(flatten)]
    pane: Pane,
    room: Room,
}

/// A window as the page has it. Its size is in CSS pixels, 0 by 0 when it has no picture.
#[derive(Serialize)]
struct Seen<'a> {
    id: isize,
    title: &'a str,
    minimized: bool,
    width: f64,
    height: f64,
}

/// The room there is for the previews, CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
struct Room {
    width: f64,
    height: f64,
}

/// One window of the app.
#[derive(Debug)]
struct Card {
    window: WindowSnapshot,
    /// None where Windows has no picture to give. The page has the app's icon there.
    picture: Option<Thumbnail>,
    /// Where the picture goes in the previews' window, physical pixels, once the page has said so.
    place: Option<PxRect>,
    /// How it was last drawn: where, and how strongly.
    drawn: Option<(PxRect, u8)>,
}

impl Card {
    fn draw(&mut self, strength: u8) {
        let (Some(picture), Some(place)) = (&self.picture, self.place) else { return };
        if self.drawn != Some((place, strength)) {
            picture.show(place, strength);
            self.drawn = Some((place, strength));
        }
    }
}

/// The previews that are open, or about to be.
#[derive(Debug)]
struct Open {
    /// Which opening this is.
    number: u64,
    /// The number of what the page was last sent. An opening has several when the app's windows change meanwhile.
    token: u64,
    app: String,
    name: String,
    picture: String,
    cards: Vec<Card>,
    more: usize,
    /// The icon on the screen, physical pixels, as large as it gets and no longer than its place in the dock.
    icon: PxRect,
    /// The display it is on, the edge of it that the dock is on, and the part of it the previews may use.
    display: Display,
    position: DockPosition,
    area: PxRect,
    fade: Duration,
    /// What the glass was when they were opened. A change of the theme or of the glass meanwhile does not touch it: whenever they are sent
    /// to the page again, and for every cut of the picture behind them, this is the pane.
    pane: Pane,
    /// On the screen: since when, and where without the room for the shadow.
    shown: Option<(Instant, PxRect)>,
}

impl Open {
    fn show(&self) -> Value {
        let scale = self.display.scale;
        let windows = self.cards.iter().map(|card| {
            let (width, height) = card.picture.as_ref().and_then(Thumbnail::size).unwrap_or_default();
            let WindowSnapshot { id, title, minimized } = &card.window;
            Seen { id: *id, title, minimized: *minimized, width: f64::from(width) / scale, height: f64::from(height) / scale }
        });
        let show = Show {
            token: self.token,
            app: &self.app,
            name: &self.name,
            icon: &self.picture,
            windows: windows.collect(),
            more: self.more,
            pane: self.pane,
            room: room(self.area, self.icon, self.position, scale),
        };
        serde_json::to_value(show).unwrap_or_default()
    }

    /// Has Windows draw the pictures as they should look now.
    fn draw(&mut self, now: Instant) {
        let Some((since, _)) = self.shown else { return };
        for card in &mut self.cards {
            let strength = strength(now.saturating_duration_since(since), self.fade, card.window.minimized);
            card.draw(strength);
        }
    }

    /// Whether a pointer that is here is still on the icon, while there is nothing at the icon yet to be on.
    fn is_awaited(&self, (x, y): (i32, i32)) -> bool {
        let coming = self.icon.inflate(px(GAP_ABOVE, self.display.scale));
        let nearest = match self.position {
            DockPosition::Bottom => PxRect { bottom: coming.top, ..coming },
            DockPosition::Left => PxRect { left: coming.right, ..coming },
            DockPosition::Right => PxRect { right: coming.left, ..coming },
        };
        way(nearest, self.icon, self.display.bounds, self.position).contains(x, y)
    }

    /// Whether these are the windows the app has in this snapshot.
    fn is_up_to_date(&self, snapshot: &Snapshot) -> bool {
        let windows = windows_of(snapshot, &self.app);
        self.cards.len() + self.more == windows.len() && self.cards.iter().zip(windows).all(|(card, window)| card.window == *window)
    }
}

/// The windows the app with this id has in this snapshot.
fn windows_of<'a>(snapshot: &'a Snapshot, id: &str) -> &'a [WindowSnapshot] {
    snapshot.apps.iter().find(|app| app.meta.id == id).map_or(&[], |app| &app.windows)
}

/// Tells the dock's page for which app they are on the screen, or that they are not.
fn tell_dock(shared: &Shared, app: Option<&str>) {
    let _ = shared.app.emit_to("dock", "dock://previews", json!({ "id": app }));
}

/// How strongly a picture is drawn that has been on the screen for so long.
fn strength(shown_for: Duration, fade: Duration, minimised: bool) -> u8 {
    let full = if minimised { MINIMISED } else { u8::MAX };
    let Some(since) = shown_for.checked_sub(FADE_AFTER) else { return 0 };
    if since >= fade {
        return full;
    }
    (f64::from(full) * since.as_secs_f64() / fade.as_secs_f64()).round() as u8
}

/// The room there is in `area` on the far side of the icon, CSS pixels.
fn room(area: PxRect, icon: PxRect, position: DockPosition, scale: f64) -> Room {
    let css = |pixels: i32, less: f64| (f64::from(pixels) / scale - less).max(0.0);
    let across = |pixels: i32| css(pixels, 2.0 * EDGE);
    let away = |pixels: i32| css(pixels, GAP_ABOVE + EDGE);
    match position {
        DockPosition::Bottom => Room { width: across(area.width()), height: away(icon.top - area.top) },
        DockPosition::Left => Room { width: away(area.right - icon.right), height: across(area.height()) },
        DockPosition::Right => Room { width: away(icon.left - area.left), height: across(area.height()) },
    }
}

/// A place in the page, in physical pixels of its window. Numbers from the page are held to a bound.
pub(crate) fn in_window(rect: &Rect, scale: f64) -> PxRect {
    let at = |css: f64| px(css_len(css, PAGE_LIMIT), scale);
    let (right, bottom) = (at(rect.x + rect.width), at(rect.y + rect.height));
    PxRect::new(at(rect.x), at(rect.y), right.max(at(rect.x)), bottom.max(at(rect.y)))
}

/// The part of the display that belongs to the icon: its place in the dock from the edge of the display to the previews, the
/// way from one to the other included. A pixel more at either side is for what was rounded.
fn way(previews: PxRect, icon: PxRect, display: PxRect, position: DockPosition) -> PxRect {
    let place = icon.inflate(1);
    match position {
        DockPosition::Bottom => PxRect { top: previews.bottom, bottom: display.bottom, ..place },
        DockPosition::Left => PxRect { left: display.left, right: previews.left, ..place },
        DockPosition::Right => PxRect { left: previews.right, right: display.right, ..place },
    }
}

/// Whether a pointer that is here keeps the previews open: it is on them, or on the icon.
fn stays(previews: PxRect, icon: PxRect, display: PxRect, position: DockPosition, (x, y): (i32, i32)) -> bool {
    previews.inflate(SLACK).contains(x, y) || way(previews, icon, display, position).contains(x, y)
}

/// How far a point is from a rectangle; 0 inside it.
fn distance(rect: PxRect, (x, y): (i32, i32)) -> i32 {
    let across = rect.left.saturating_sub(x).max(x.saturating_sub(rect.right));
    let down = rect.top.saturating_sub(y).max(y.saturating_sub(rect.bottom));
    across.max(down).max(0)
}

/// The cards for these windows. One that is there already keeps its picture.
fn renewed(mut old: Vec<Card>, windows: &[WindowSnapshot], picture: impl Fn(isize) -> Option<Thumbnail>) -> Vec<Card> {
    let card = |window: &WindowSnapshot| match old.iter().position(|card| card.window.id == window.id) {
        Some(at) => Card { window: window.clone(), ..old.swap_remove(at) },
        None => Card { window: window.clone(), picture: picture(window.id), place: None, drawn: None },
    };
    windows.iter().take(MOST).map(card).collect()
}

#[derive(Debug, Default)]
struct Record {
    /// The native window, 0 until it is made.
    window: isize,
    making: bool,
    failures: u32,
    /// The page has loaded and is listening.
    loaded: bool,
    open: Option<Open>,
}

#[derive(Default)]
pub struct Previews {
    record: Mutex<Record>,
    /// The last number given to an opening or to something the page was sent.
    last: AtomicU64,
    /// How often they were opened, and brought up to date while they were open. For the report.
    opened: AtomicU64,
    renewed: AtomicU64,
}

/// What the pointer loop remembers of the previews from one look to the next.
#[derive(Debug, Default)]
pub struct Following {
    number: u64,
    /// The previews take the pointer, and do not let it through.
    solid: Option<bool>,
    /// The pointer is on neither the icon nor the previews: since when, and how far from the previews it was then.
    away: Option<(Instant, i32)>,
}

impl Following {
    /// Whether they are to go, after a look at which the pointer was `on` them or the icon, or else so far from them.
    /// `patience` is how long it may be away.
    fn is_over(&mut self, on: bool, distance: i32, patience: Duration, now: Instant) -> bool {
        match self.away {
            _ if on => self.away = None,
            Some((since, before)) if distance > before - NEARER => return now.saturating_duration_since(since) >= patience,
            _ => self.away = Some((now, distance)),
        }
        false
    }
}

/// Runs `work` on the main thread: at once when this is it, and otherwise when it gets to it.
pub(crate) fn on_main(shared: &Shared, work: impl FnOnce(&Arc<Shared>) + Send + 'static) {
    let app = shared.app.clone();
    let posted = shared.app.run_on_main_thread(move || {
        if let Some(core) = crate::core(&app) {
            work(&core);
        }
    });
    if posted.is_err() {
        log::debug!("the main thread takes no more work");
    }
}

impl Previews {
    fn next(&self) -> u64 {
        self.last.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// The native window, once it is made.
    pub fn window(&self) -> Option<HWND> {
        Some(lock(&self.record).window).filter(|window| *window != 0).map(hwnd)
    }

    pub fn is_open(&self) -> bool {
        lock(&self.record).open.is_some()
    }

    /// Whether the page is listening, how often they were opened, and how often brought up to date. For the report.
    pub fn counts(&self) -> (bool, u64, u64) {
        (lock(&self.record).loaded, self.opened.load(Ordering::Relaxed), self.renewed.load(Ordering::Relaxed))
    }

    /// Sees to it that there is a window for them while they are `wanted`, and none while they are not. Waits for
    /// nothing. For the look thread.
    pub fn fit(&self, shared: &Arc<Shared>, wanted: bool) {
        let mut record = lock(&self.record);
        if !wanted {
            let was = std::mem::take(&mut *record);
            // One that is being made is given up when it is there.
            record.making = was.making;
            drop(record);
            if was.open.is_some() {
                tell_dock(shared, None);
            }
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
        if let Err(error) = thread::Builder::new().name("wowos-previews-make".into()).spawn(move || make(&maker)) {
            log::error!("cannot create {LABEL}: the thread that makes it could not be started ({error})");
            let mut record = lock(&self.record);
            (record.making, record.failures) = (false, record.failures + 1);
        }
    }

    /// The page has loaded and is listening. One that is loaded again says so again.
    pub fn loaded(&self) {
        lock(&self.record).loaded = true;
    }

    /// The page is gone and being loaded again: what is on the screen is blank, and nothing sent to it is heard.
    pub fn page_lost(&self, shared: &Shared) {
        lock(&self.record).loaded = false;
        self.close(shared);
    }

    /// The pointer has come to rest on the icon of the app with this id, which is at `icon` in the dock's page. Main thread.
    pub fn open(&self, shared: &Shared, dock: HWND, id: &str, icon: &Rect) {
        let Some(Screen { display, layout }) = shared.screen_of(dock) else { return };
        if !shared.previews_on() || shared.panels.is_open_from("dock") || shell::is_covered(display.bounds) {
            return;
        }
        let Some(app) = shared.dock_app(id) else { return };
        let windows = windows_of(&lock(&shared.snapshot), id).to_vec();
        if windows.is_empty() {
            return;
        }
        let look = shared.state().appearance;
        let show = {
            let mut record = lock(&self.record);
            if record.window == 0 || !record.loaded || record.open.as_ref().is_some_and(|open| open.app == id) {
                return;
            }
            let ours = hwnd(record.window);
            let follows = record.open.as_ref().is_some_and(|open| open.shown.is_some());
            let open = Open {
                number: self.next(),
                token: self.next(),
                app: app.id,
                name: app.name,
                picture: app.icon,
                cards: renewed(Vec::new(), &windows, |window| Thumbnail::of(hwnd(window), ours)),
                more: windows.len().saturating_sub(MOST),
                icon: panels::opener_rect(surface::bounds(dock), icon, display.scale),
                area: layout.room,
                position: layout.position,
                display: display.clone(),
                fade: if look.reduce_motion || follows { Duration::ZERO } else { FADE },
                pane: shared.pane(),
                shown: None,
            };
            let show = open.show();
            // The pictures of an app whose previews were open go with its record; its page is drawn over by the new one.
            record.open = Some(open);
            show
        };
        self.opened.fetch_add(1, Ordering::Relaxed);
        // Before the page is told: it measures what it draws.
        engine::set_scale(&shared.app, LABEL, display.scale);
        shared.engine_visible(LABEL, true);
        let _ = shared.app.emit_to(LABEL, "previews://show", show);
    }

    /// The page has drawn what it was sent and says how large it is, and where the pictures go. Main thread.
    pub fn ready(&self, shared: &Shared, token: u64, width: f64, height: f64, pad: f64, places: &[Place]) -> Placement {
        let (window, content, pad, display, app, pane) = {
            let mut record = lock(&self.record);
            let window = hwnd(record.window);
            let Some(open) = record.open.as_mut().filter(|open| open.token == token) else {
                return Placement { backdrop: None };
            };
            // The pointer may have gone on while the page drew them, and the pointer loop not have looked since.
            if open.shown.is_none() && !pointer::position().is_some_and(|at| open.is_awaited(at)) {
                let number = open.number;
                drop(record);
                self.put_away(shared, number);
                return Placement { backdrop: None };
            }
            let scale = open.display.scale;
            let size = panels::panel_size(width, height, scale, open.area);
            let content = panels::place(open.icon, AnchorSide::of_dock(open.position), AnchorAlign::Center, size, open.area, scale);
            for card in &mut open.cards {
                let place = places.iter().find(|place| place.id == card.window.id);
                card.place = place.map(|place| in_window(&place.rect, scale));
                if card.place.is_none() && card.drawn.is_some() {
                    // The page has no room for it any more.
                    (card.picture, card.drawn) = (None, None);
                }
            }
            let since = open.shown.map_or_else(Instant::now, |(since, _)| since);
            open.shown = Some((since, content));
            open.draw(Instant::now());
            (window, content, panels::shadow_room(pad, scale), open.display.bounds, open.app.clone(), open.pane)
        };
        surface::place(window, panels::grown(content, pad));
        if !surface::is_visible(window) {
            // The pointer loop makes it solid when the pointer comes to it.
            surface::set_click_through(window, true);
            surface::show(window, false);
        }
        // Above the dock, whose window reaches behind it.
        surface::raise(window);
        tell_dock(shared, Some(&app));
        Placement { backdrop: shared.glass.backdrop(LABEL, display, content, pane) }
    }

    /// Puts them away, from any thread. Does nothing to previews that are opened after this was called.
    pub fn close(&self, shared: &Shared) {
        let Some(number) = lock(&self.record).open.as_ref().map(|open| open.number) else { return };
        on_main(shared, move |core| core.previews.put_away(core, number));
    }

    /// Main thread.
    fn put_away(&self, shared: &Shared, number: u64) {
        let window = {
            let mut record = lock(&self.record);
            if record.open.as_ref().is_none_or(|open| open.number != number) {
                return;
            }
            // The pictures go with it.
            record.open = None;
            record.window
        };
        surface::hide(hwnd(window));
        let _ = shared.app.emit_to(LABEL, "previews://hide", ());
        shared.engine_visible(LABEL, false);
        tell_dock(shared, None);
    }

    /// The tracker has something new to say. If it is about the windows that are shown, they are brought up to date.
    pub fn windows_changed(&self, shared: &Shared, snapshot: &Snapshot) {
        if lock(&self.record).open.as_ref().is_some_and(|open| !open.is_up_to_date(snapshot)) {
            on_main(shared, |core| core.previews.renew(core));
        }
    }

    /// Main thread.
    fn renew(&self, shared: &Shared) {
        let snapshot = lock(&shared.snapshot).clone();
        let show = {
            let mut record = lock(&self.record);
            let ours = hwnd(record.window);
            let Some(open) = record.open.as_mut().filter(|open| !open.is_up_to_date(&snapshot)) else { return };
            let windows = windows_of(&snapshot, &open.app);
            if windows.is_empty() {
                let number = open.number;
                drop(record);
                return self.put_away(shared, number);
            }
            open.cards = renewed(std::mem::take(&mut open.cards), windows, |window| Thumbnail::of(hwnd(window), ours));
            open.more = windows.len().saturating_sub(MOST);
            open.token = self.next();
            open.show()
        };
        self.renewed.fetch_add(1, Ordering::Relaxed);
        let _ = shared.app.emit_to(LABEL, "previews://show", show);
    }

    /// One look of the pointer loop, with the pointer at `at`. `on_dock`: it is on a solid part of the dock. `held`: an
    /// icon is held, and there is something else to look at. Returns whether the previews are on the screen.
    pub fn follow(&self, shared: &Shared, at: (i32, i32), on_dock: bool, held: bool, now: Instant, memory: &mut Following) -> bool {
        let (window, number, previews, icon, display, position) = {
            let mut record = lock(&self.record);
            let window = record.window;
            let Some(open) = &mut record.open else { return false };
            let Some((_, previews)) = open.shown else {
                // The page is still drawing them. If the pointer has gone on meanwhile, nobody waits for them any more.
                let awaited = open.is_awaited(at);
                drop(record);
                if !awaited {
                    self.close(shared);
                }
                return false;
            };
            open.draw(now);
            (hwnd(window), open.number, previews, open.icon, open.display.bounds, open.position)
        };
        // No lock is held from here on: a change of a window's styles waits for the main thread.
        if memory.number != number {
            *memory = Following { number, ..Following::default() };
        }
        let over = previews.contains(at.0, at.1);
        if memory.solid != Some(over) {
            memory.solid = Some(over);
            surface::set_click_through(window, !over);
            if !over {
                // The page hears nothing of a pointer that its window lets through.
                let _ = shared.app.emit_to(LABEL, "previews://pointer-left", ());
            }
        }
        let patience = if on_dock { LEAVE_ON_DOCK } else { LEAVE };
        if held || memory.is_over(stays(previews, icon, display, position, at), distance(previews, at), patience, now) {
            self.close(shared);
        }
        true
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
    let mut record = lock(&shared.previews.record);
    record.making = false;
    match made {
        Ok(window) => {
            (record.window, record.failures) = (window, 0);
            drop(record);
            // Nothing to draw until the pointer rests on an icon.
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
    use super::*;
    use wowos_shell::model::{GlassStep, Material, Panes, Scheme, Settings};
    use wowos_shell::tracker::{AppMeta, AppSnapshot};

    const DISPLAY: PxRect = PxRect { left: 0, top: 0, right: 1920, bottom: 1200 };
    /// An icon at its largest, and previews of 300 by 200 above it.
    const ICON: PxRect = PxRect { left: 900, top: 1050, right: 1002, bottom: 1152 };
    const PREVIEWS: PxRect = PxRect { left: 801, top: 835, right: 1101, bottom: 1035 };

    fn window(id: isize, title: &str, minimized: bool) -> WindowSnapshot {
        WindowSnapshot { id, title: title.into(), minimized }
    }

    fn app(id: &str, windows: Vec<WindowSnapshot>) -> AppSnapshot {
        let meta = AppMeta { id: id.into(), name: "Notes".into(), aumid: None, exe: None, elevated: false };
        AppSnapshot { meta, attention: false, windows }
    }

    fn open(windows: &[WindowSnapshot]) -> Open {
        let display = Display { id: "D1".into(), primary: true, scale: 1.25, text: 1.0, bounds: DISPLAY, work: DISPLAY, handle: 1 };
        Open {
            number: 1,
            token: 2,
            app: "notes".into(),
            name: "Notes".into(),
            picture: "icon-of-notes".into(),
            cards: renewed(Vec::new(), windows, |_| None),
            more: windows.len().saturating_sub(MOST),
            icon: ICON,
            display,
            position: DockPosition::Bottom,
            area: PxRect { top: 35, ..DISPLAY },
            fade: FADE,
            pane: Pane::default(),
            shown: None,
        }
    }

    #[test]
    fn they_stay_while_the_pointer_is_on_them_or_on_the_icon_or_on_its_way() {
        let stays = |x, y| stays(PREVIEWS, ICON, DISPLAY, DockPosition::Bottom, (x, y));
        assert!(stays(950, 900) && stays(801, 835) && stays(1100, 1034));
        // Straight up from the icon, through the gap between the two.
        assert!(stays(950, 1100) && stays(950, 1045) && stays(950, 1036));
        // Below the icon, down to the edge of the display, it is still that icon the pointer is on.
        assert!(stays(950, 1199));
        // A hand that is not quite steady at the side of them.
        assert!(stays(PREVIEWS.left - SLACK, 900) && !stays(PREVIEWS.left - SLACK - 1, 900));
        // The icon beside it, and the gap above that one.
        assert!(!stays(1010, 1100) && !stays(860, 1100) && !stays(860, 1040 + SLACK));
        assert!(!stays(300, 300) && !stays(950, 1200));
    }

    /// An icon of a dock at the right side, at its largest, and previews of 300 by 200 beside it. And the same at the left.
    const RIGHT: (PxRect, PxRect) = (PxRect { left: 1800, top: 600, right: 1902, bottom: 675 }, PxRect { left: 1485, top: 537, right: 1785, bottom: 737 });
    const LEFT: (PxRect, PxRect) = (PxRect { left: 18, top: 600, right: 120, bottom: 675 }, PxRect { left: 135, top: 537, right: 435, bottom: 737 });

    #[test]
    fn beside_a_dock_at_the_side_the_way_to_them_is_across() {
        let (icon, previews) = RIGHT;
        let on_right = |x, y| stays(previews, icon, DISPLAY, DockPosition::Right, (x, y));
        // On them, in the gap, on the icon, and at the very edge of the display.
        assert!(on_right(1500, 700) && on_right(1790, 640) && on_right(1850, 640) && on_right(1919, 640));
        // The icon above it, and the one below.
        assert!(!on_right(1850, 598) && !on_right(1850, 677) && !on_right(1920, 640));
        let (icon, previews) = LEFT;
        let on_left = |x, y| stays(previews, icon, DISPLAY, DockPosition::Left, (x, y));
        assert!(on_left(400, 700) && on_left(130, 640) && on_left(60, 640) && on_left(0, 640));
        assert!(!on_left(60, 598) && !on_left(60, 677) && !on_left(600, 640));
        // Up to where they will be, before they are there.
        let awaited = |(icon, _): (PxRect, PxRect), position, at| Open { icon, position, ..open(&[window(1, "one", false)]) }.is_awaited(at);
        assert!(awaited(RIGHT, DockPosition::Right, (1919, 640)) && awaited(RIGHT, DockPosition::Right, (1786, 640)));
        assert!(!awaited(RIGHT, DockPosition::Right, (1784, 640)) && !awaited(RIGHT, DockPosition::Right, (1850, 700)));
        assert!(awaited(LEFT, DockPosition::Left, (0, 640)) && awaited(LEFT, DockPosition::Left, (134, 640)));
        assert!(!awaited(LEFT, DockPosition::Left, (135, 640)));
    }

    #[test]
    fn they_do_not_come_for_a_pointer_that_has_gone_on() {
        let open = open(&[window(1, "one", false)]);
        assert!(open.is_awaited((950, 1100)) && open.is_awaited((950, 1199)));
        // On the icon beside it, up to where they would have been, and far away.
        assert!(!open.is_awaited((1010, 1100)) && !open.is_awaited((950, 1000)) && !open.is_awaited((200, 300)));
    }

    #[test]
    fn they_go_once_the_pointer_has_been_away_for_a_while() {
        let mut memory = Following::default();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        assert!(!memory.is_over(true, 0, LEAVE, at(0)));
        assert!(!memory.is_over(false, 50, LEAVE, at(1000)) && !memory.is_over(false, 50, LEAVE, at(1299)));
        // Back in time: the wait begins again when it leaves the next time.
        assert!(!memory.is_over(true, 40, LEAVE, at(1299)));
        assert!(!memory.is_over(false, 50, LEAVE, at(1400)) && !memory.is_over(false, 60, LEAVE, at(1699)));
        assert!(memory.is_over(false, 90, LEAVE, at(1700)));
        // On another icon they go sooner.
        let mut memory = Following::default();
        assert!(!memory.is_over(false, 80, LEAVE_ON_DOCK, at(0)) && !memory.is_over(false, 80, LEAVE_ON_DOCK, at(199)));
        assert!(memory.is_over(false, 80, LEAVE_ON_DOCK, at(200)));
    }

    #[test]
    fn a_pointer_on_its_way_to_them_has_all_the_time_it_takes() {
        // From the icon to a window at the far end, slowly and across other icons: a little nearer at every look.
        let mut memory = Following::default();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        for step in 0..40u64 {
            assert!(!memory.is_over(false, 120 - 3 * step as i32, LEAVE_ON_DOCK, at(step * 100)), "step {step}");
        }
        // It stops. A hand that is not quite steady is not on its way.
        assert!(!memory.is_over(false, 4, LEAVE_ON_DOCK, at(4000)) && !memory.is_over(false, 3, LEAVE_ON_DOCK, at(4050)));
        assert!(memory.is_over(false, 2, LEAVE_ON_DOCK, at(4110)));
        // Along the dock it gets no nearer.
        let mut memory = Following::default();
        assert!(!memory.is_over(false, 60, LEAVE_ON_DOCK, at(0)) && !memory.is_over(false, 60, LEAVE_ON_DOCK, at(100)));
        assert!(memory.is_over(false, 61, LEAVE_ON_DOCK, at(200)));
    }

    #[test]
    fn the_distance_to_them_is_the_farther_of_across_and_down() {
        let from = |x, y| distance(PREVIEWS, (x, y));
        assert_eq!((from(950, 900), from(801, 835), from(950, 1100)), (0, 0, 65));
        assert_eq!((from(700, 900), from(1200, 1100), from(1101, 700)), (101, 99, 135));
        assert_eq!(distance(PREVIEWS, (i32::MIN, i32::MAX)), i32::MAX, "no sum overflows");
    }

    #[test]
    fn a_picture_comes_in_after_the_window_and_a_minimised_one_stays_faint() {
        let after = |ms: u64, minimised: bool| strength(Duration::from_millis(ms), FADE, minimised);
        assert_eq!((after(0, false), after(40, false)), (0, 0), "the page is being drawn");
        assert_eq!((after(90, false), after(140, false), after(9000, false)), (128, 255, 255));
        assert_eq!((after(90, true), after(140, true)), (MINIMISED / 2, MINIMISED));
        // Without a fade they are there as soon as the page is, and not before it.
        let at_once = |ms: u64, minimised: bool| strength(Duration::from_millis(ms), Duration::ZERO, minimised);
        assert_eq!((at_once(0, false), at_once(39, false)), (0, 0));
        assert_eq!((at_once(40, false), at_once(40, true)), (255, MINIMISED));
    }

    #[test]
    fn the_room_is_what_is_between_the_menu_bar_and_the_icon() {
        // 1920 by 1015 physical pixels at 125 percent, less the gap above the icon and what is left free at the edges.
        assert_eq!(room(PxRect { top: 35, ..DISPLAY }, ICON, DockPosition::Bottom, 1.25), Room { width: 1536.0 - 12.0, height: 812.0 - 18.0 });
        let none = room(PxRect { top: 1049, ..DISPLAY }, ICON, DockPosition::Bottom, 1.25);
        assert_eq!(none.height, 0.0, "never less than nothing");
        // At the side: 1800 by 1165 physical pixels.
        let beside = Room { width: 1440.0 - 18.0, height: 932.0 - 12.0 };
        assert_eq!(room(PxRect { top: 35, ..DISPLAY }, LEFT.0, DockPosition::Left, 1.25), beside);
        assert_eq!(room(PxRect { top: 35, ..DISPLAY }, RIGHT.0, DockPosition::Right, 1.25), beside);
    }

    #[test]
    fn a_place_from_the_page_is_held_to_whole_pixels_and_to_a_bound() {
        let rect = |x: f64, y: f64, width: f64, height: f64| Rect { x, y, width, height };
        assert_eq!(in_window(&rect(36.0, 62.0, 200.0, 125.0), 1.25), PxRect::new(45, 78, 295, 234));
        let odd = in_window(&rect(f64::NAN, -5.0, f64::INFINITY, -20.0), 1.25);
        assert!(odd.width() >= 0 && odd.height() >= 0, "{odd:?}");
        let far = in_window(&rect(1e300, 1e300, 1e300, 1e300), 2.0);
        assert!(far.left <= 65536 && far.right <= 65536, "{far:?}");
    }

    #[test]
    fn a_change_that_is_not_about_these_windows_is_none() {
        let windows = [window(1, "one", false), window(2, "two", true)];
        let open = open(&windows);
        let seen = |windows: Vec<WindowSnapshot>| Snapshot { apps: vec![app("other", vec![window(9, "x", false)]), app("notes", windows)], ..Snapshot::default() };
        assert!(open.is_up_to_date(&seen(windows.to_vec())));
        assert!(!open.is_up_to_date(&seen(vec![windows[0].clone()])), "one was closed");
        assert!(!open.is_up_to_date(&seen(vec![windows[1].clone(), windows[0].clone()])));
        assert!(!open.is_up_to_date(&seen(vec![windows[0].clone(), window(2, "two", false)])), "one came back from the taskbar");
        assert!(!open.is_up_to_date(&seen(vec![window(1, "one *", false), windows[1].clone()])), "another title");
        assert!(!open.is_up_to_date(&Snapshot::default()), "the app has gone");
    }

    #[test]
    fn a_window_that_is_still_there_keeps_its_card() {
        let place = PxRect::new(1, 2, 3, 4);
        let mut cards = renewed(Vec::new(), &[window(1, "one", false), window(2, "two", false)], |_| None);
        cards[1].place = Some(place);
        let cards = renewed(cards, &[window(3, "three", false), window(2, "two!", true)], |_| None);
        let seen: Vec<_> = cards.iter().map(|card| (card.window.id, card.window.title.as_str(), card.place)).collect();
        assert_eq!(seen, [(3, "three", None), (2, "two!", Some(place))]);
        assert!(cards[1].window.minimized);
    }

    #[test]
    fn an_app_with_very_many_windows_shows_the_first_and_says_how_many_more() {
        let windows: Vec<_> = (1..=30).map(|id| window(id, "w", false)).collect();
        let open = open(&windows);
        assert_eq!((open.cards.len(), open.more), (MOST, 6));
        assert!(open.is_up_to_date(&Snapshot { apps: vec![app("notes", windows)], ..Snapshot::default() }));
    }

    #[test]
    fn the_page_is_told_the_windows_and_the_room() {
        let open = open(&[window(7, "Letter", false), window(8, "", true)]);
        let show = open.show();
        assert_eq!((&show["token"], &show["app"], &show["more"]), (&json!(2), &json!("notes"), &json!(0)));
        assert_eq!((&show["name"], &show["icon"]), (&json!("Notes"), &json!("icon-of-notes")));
        assert_eq!(show["windows"], json!([
            { "id": 7, "title": "Letter", "minimized": false, "width": 0.0, "height": 0.0 },
            { "id": 8, "title": "", "minimized": true, "width": 0.0, "height": 0.0 },
        ]));
        assert_eq!(show["room"], json!({ "width": 1524.0, "height": 794.0 }));
        // With the defaults it says what it said before, and the kind of glass and its strength beside it.
        assert_eq!((&show["scheme"], &show["material"], &show["step"]), (&json!("dark"), &json!("liquid"), &json!("standard")));
    }

    #[test]
    fn they_keep_the_pane_they_were_opened_with_whenever_they_are_sent_again() {
        let mut settings = Settings::default();
        let opened_with = Panes::of(&settings, Scheme::Dark, true).rest();
        let mut open = Open { pane: opened_with, ..open(&[window(7, "Letter", false)]) };
        // Windows goes light and the person chooses frosted glass of another strength: what opens from now on has another pane.
        settings.appearance.material = Material::Frosted;
        settings.appearance.glass = GlassStep::Dense;
        let now = Panes::of(&settings, Scheme::Light, true).rest();
        assert_ne!(now, opened_with);
        // The windows change and they are sent again, with a new token: still for the pane they were opened with.
        open.token += 1;
        let renewed = open.show();
        assert_eq!((&renewed["scheme"], &renewed["material"], &renewed["step"]), (&json!("dark"), &json!("liquid"), &json!("standard")));
        assert_eq!(open.pane, opened_with);
        let reopened = Open { pane: now, ..open }.show();
        assert_eq!((&reopened["scheme"], &reopened["material"], &reopened["step"]), (&json!("light"), &json!("frosted"), &json!("dense")));
    }
}
