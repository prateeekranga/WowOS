//! Letting the pointer through the empty parts of the dock's window.
//!
//! The dock's window is much larger than the dock, to leave room for magnified icons and labels.
//! The interface reports which parts of it are really there; a small loop watches the pointer and
//! makes the window solid only while the pointer is over one of those parts.
//!
//! The same loop decides when a dock that hides itself slides away and comes back, and tells the
//! dock's page when a held icon was let go away from the window, where the page may not hear it.
//!
//! The page reports its whole window as the one solid part while an icon is held, and at no other
//! time. That is how the loop knows an icon is held: nothing else is asked of the page.
//!
//! With several displays, and the dock set to go where it is called, this loop also hears the call: see `call`. It sends
//! the dock on its way, there or to another edge (`dock_follow.rs`), and it says when the previews of an app's windows go:
//! see `previews.rs`. And it notices the pointer pushed into a corner of a display that does something (`mind_corners`).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::corners::Watcher;
use wowos_shell::dock_follow::{self, Follower, Goal};
use wowos_shell::dock_hide::{Hider, Moment};
use wowos_shell::layout::{Layout, css_len, px};
use wowos_shell::model::{CornerAction, DockAutoHide, DockPosition, Rect};
use wowos_shell::{PxRect, surface, util};
use serde_json::json;
use tauri::Emitter;

use crate::previews::Following;
use crate::screens::{Screen, Screens};
use crate::store::{Shared, lock};
use crate::{desk, overlays, shell};

/// How often the pointer is looked at while it is near the dock, and while it is not.
const NEAR: Duration = Duration::from_millis(16);
const FAR: Duration = Duration::from_millis(120);
/// How close to the dock's edge of the screen the pointer must be pushed to call back a dock
/// that has hidden itself, in physical pixels.
const EDGE_BAND: i32 = 6;
/// The most solid parts the page may report. The page reports one, or two for a moment.
const MAX_REGIONS: usize = 32;
/// The most a length from the page may be, in CSS pixels, either way. A window is never wider.
const REGION_LIMIT: f64 = 32768.0;
/// How long a dock that hides itself is in view for something it has to say. The page shows the
/// words for as long (`NOTICE_MS` in Dock.svelte).
const SAYING: Duration = Duration::from_secs(5);
/// How far a whole-window region may fall short of the window's edges and still count as "the whole
/// window", in physical pixels: the page's width and height are whole CSS pixels, and each is
/// rounded again on the way back.
const WHOLE_WINDOW_SLACK: i32 = 2;

/// Whether the pointer is pushed against the edge the dock lives on: that of its part of the display, or that of the
/// display itself. The two differ while the taskbar is shown between them. Nothing stops a pointer at the top of the taskbar,
/// so someone who pushes it down to call the dock ends up at the very bottom.
///
/// A dock at the side is not called from above or below its own place: in that corner of the display is the menu bar's first
/// menu, which people go to all the time.
pub(crate) fn at_edge(display: PxRect, layout: &Layout, x: i32, y: i32) -> bool {
    let dock = layout.dock;
    // The edge at the end of something, which the last pixel is before, and the one at its beginning.
    let at_end = |at: i32, edge: i32| (edge - EDGE_BAND..=edge).contains(&at);
    let at_start = |at: i32, edge: i32| (edge - 1..edge + EDGE_BAND).contains(&at);
    let beside = (dock.top..dock.bottom).contains(&y);
    display.contains(x, y)
        && match layout.position {
            DockPosition::Bottom => at_end(y, dock.bottom) || at_end(y, display.bottom),
            DockPosition::Left => beside && (at_start(x, dock.left) || at_start(x, display.left)),
            DockPosition::Right => beside && (at_end(x, dock.right) || at_end(x, display.right)),
        }
}

/// A file holding a pretend pointer position, as `x,y` in physical pixels, optionally followed by
/// `,1` or `,0` for the primary button down or up (up when left out). Development builds read it when
/// `WOWOS_POINTER_FILE` names one, so the dock's reactions can be tested without moving the real
/// pointer.
fn pretend_file() -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var_os("WOWOS_POINTER_FILE").map(PathBuf::from)
}

/// Reads `x,y`. Anything else is no position at all.
fn parse_position(text: &str) -> Option<(i32, i32)> {
    let (x, y) = text.trim().split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Reads `x,y` or `x,y,b`, where `b` is 1 for the primary button down and 0 for up.
fn parse_pretend(text: &str) -> Option<((i32, i32), bool)> {
    let mut parts = text.trim().splitn(3, ',');
    let (x, y) = (parts.next()?, parts.next()?);
    let at = parse_position(&format!("{x},{y}"))?;
    let down = match parts.next().map(str::trim) {
        None => false,
        Some("1") => true,
        Some("0") => false,
        Some(_) => return None,
    };
    Some((at, down))
}

/// What the pointer is doing: where it is, and, when something other than the real mouse says,
/// whether the primary button is down.
struct Reading {
    at: (i32, i32),
    pretend_down: Option<bool>,
}

/// Where the pointer is. `None` while it cannot be known: the screen is locked, or a prompt
/// that needs an administrator has the display to itself.
fn read(pretend: Option<&PathBuf>) -> Option<Reading> {
    match pretend {
        Some(file) => {
            let (at, down) = parse_pretend(&std::fs::read_to_string(file).ok()?)?;
            Some(Reading { at, pretend_down: Some(down) })
        }
        None => Some(Reading { at: surface::cursor()?, pretend_down: None }),
    }
}

/// Where the pointer is now, for those who cannot wait for the loop's next look. `None` while it cannot be known.
pub(crate) fn position() -> Option<(i32, i32)> {
    read(pretend_file().as_ref()).map(|reading| reading.at)
}

/// Whether a window lies over the place where the dock rests: the one in front, or with `several` displays the one that is
/// nearest on the dock's.
fn covered(shared: &Shared, dock: &Screen, several: bool) -> bool {
    let window = {
        let snapshot = lock(&shared.snapshot);
        if several { snapshot.nearest_on(dock.display.bounds) } else { snapshot.front.window }
    };
    // A minimised window reports a rectangle far off screen, so it never counts.
    window.is_some_and(|window| surface::bounds(util::hwnd(window)).intersects(&dock.layout.dock_reserved))
}

/// The display that calls for the dock, by its id: one that does not have it, and against whose edge the pointer is pushed. Not
/// one that an app has to itself (`taken`), where the dock would not be shown.
fn call(screens: &Screens, (x, y): (i32, i32), taken: impl Fn(PxRect) -> bool) -> Option<&str> {
    let others = screens.all().iter().enumerate().filter(|(seat, _)| *seat != screens.dock_seat()).map(|(_, screen)| screen);
    others.filter(|screen| at_edge(screen.display.bounds, &screen.layout, x, y)).find(|screen| !taken(screen.display.bounds)).map(|screen| screen.display.id.as_str())
}

/// Has the dock put somewhere else, now that it is out of view. The look thread puts it there. The desk's thread moves the
/// room that is kept for it: to another display when it is told, and to another edge by itself when the setting changes.
fn send(shared: &Shared, to: Goal) {
    match to {
        Goal::Display(id) => {
            log::info!("dock: called to another display");
            *lock(&shared.dock_home) = Some(id);
            shared.nudge.poke();
            shared.desk.surfaces_move();
        }
        Goal::Edge(edge) => {
            log::info!("dock: goes to another edge ({edge:?})");
            *lock(&shared.dock_edge) = edge;
            shared.nudge.poke();
            shared.pointer.show_itself();
        }
    }
}

/// What a corner does, by the name of the action (`commands::act`).
fn action_of(corner: CornerAction) -> Option<&'static str> {
    Some(match corner {
        CornerAction::None => return None,
        CornerAction::AllWindows => "open-overview",
        CornerAction::AppWindows => "open-app-overview",
        CornerAction::Desktop => "show-desktop",
        CornerAction::Apps => "open-grid",
        CornerAction::Search => "open-search",
        CornerAction::Lock => "lock",
    })
}

/// Has a corner of a display do what it is set to do when the pointer has been pushed into it. Not one of a display that an
/// app has to itself. `busy`: the pointer is there for something else (a button is down, a menu is open).
fn mind_corners(shared: &Arc<Shared>, watcher: &mut Watcher, screens: &Screens, now_ms: u64, at: (i32, i32), busy: bool) {
    let settings = shared.corners();
    if !settings.any() {
        // Someone who sets one while the pointer is in it has not asked for it yet.
        watcher.lost();
        return;
    }
    let Some((number, corner)) = watcher.step(now_ms, &screens.bounds(), at, busy) else { return };
    let display = &screens.all()[number].display;
    let Some(id) = action_of(corner.action(&settings)).filter(|_| !shell::stands_aside(display.bounds, screens.several())) else { return };
    shared.pointer.corners.fetch_add(1, Ordering::Relaxed);
    log::debug!("corner: {corner:?} asks for {id}");
    desk::act_from_anywhere(shared, false, id, Some(display.id.clone()));
}

#[derive(Default)]
pub struct Pointer {
    /// The solid parts of the dock's window, CSS pixels from its corner.
    regions: Mutex<Vec<Rect>>,
    stop: AtomicBool,
    /// Whether the last look found an icon held (the page reporting its whole window).
    held: AtomicBool,
    /// How many times the page was told that a held icon was let go away from its window, and how
    /// many looks kept an auto-hiding dock in view only because an icon was held. For the report.
    releases: AtomicU64,
    kept_by_held: AtomicU64,
    /// How many times a corner was asked for. For the report.
    corners: AtomicU64,
    /// Until when the dock has something to say, and until when it is in view because it has been moved.
    saying: Mutex<Option<Instant>>,
    showing: Mutex<Option<Instant>>,
}

/// One region as it lies on screen, in physical pixels, given where the window is and the display
/// scale. Lengths are first made safe, then the result is held to the window with a pixel to spare
/// on every side, so a number from the page cannot put a corner anywhere that matters. All sums
/// saturate.
pub(crate) fn region_on_screen(region: &Rect, window: PxRect, scale: f64) -> PxRect {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let origin = |css: f64| (css_len(css, REGION_LIMIT) * scale).floor() as i32;
    let length = |css: f64| px(css_len(css, REGION_LIMIT).max(0.0), scale);
    let left = window.left.saturating_add(origin(region.x));
    let top = window.top.saturating_add(origin(region.y));
    // A pixel of slack on the far edges, so rounding never leaves a dead line.
    let right = left.saturating_add(length(region.width)).saturating_add(1);
    let bottom = top.saturating_add(length(region.height)).saturating_add(1);
    // The window itself and a pixel more, with sums that cannot overflow whatever the window is.
    let (near_left, near_top) = (window.left.saturating_sub(1), window.top.saturating_sub(1));
    let (far_right, far_bottom) = (window.right.saturating_add(1), window.bottom.saturating_add(1));
    PxRect::new(left, top, right, bottom).common(&PxRect::new(near_left, near_top, far_right, far_bottom))
}

/// The regions on screen, in physical pixels, given where the window is and the display scale.
pub(crate) fn on_screen(regions: &[Rect], window: PxRect, scale: f64) -> Vec<PxRect> {
    regions.iter().map(|r| region_on_screen(r, window, scale)).collect()
}

/// Whether the page reports its whole window as solid. It does that only while an icon is held
/// (`report()` in Dock.svelte), and then the dock must stay in view wherever the pointer goes.
pub(crate) fn holding(shown: &[PxRect], window: PxRect) -> bool {
    shown.iter().any(|r| r.covers(&window, WHOLE_WINDOW_SLACK))
}

/// What a page may report: at most [`MAX_REGIONS`], each with numbers that are lengths. The page
/// is not trusted, and what is kept here is read by a loop that runs for the life of the program.
pub(crate) fn sanitize_regions(mut regions: Vec<Rect>) -> Vec<Rect> {
    regions.truncate(MAX_REGIONS);
    for region in &mut regions {
        region.x = css_len(region.x, REGION_LIMIT);
        region.y = css_len(region.y, REGION_LIMIT);
        region.width = css_len(region.width, REGION_LIMIT).max(0.0);
        region.height = css_len(region.height, REGION_LIMIT).max(0.0);
    }
    regions
}

/// A point on the screen as the dock's page measures it: CSS pixels from the window's corner.
pub(crate) fn in_window_css(x: i32, y: i32, window: PxRect, scale: f64) -> (f64, f64) {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    (f64::from(x.saturating_sub(window.left)) / scale, f64::from(y.saturating_sub(window.top)) / scale)
}

/// Notices the primary button coming up away from the dock's window while an icon is held: the one
/// time the page may not have heard it itself, because a pointer far outside the window does not
/// always still deliver events to it. One look at a time, with no clock.
#[derive(Debug, Default)]
pub(crate) struct Release {
    /// The button has been seen down since the icon was picked up.
    armed: bool,
}

impl Release {
    /// One look. `held`: the page has an icon held. `outside`: the pointer is outside the dock's window.
    /// `down`: the primary button is down. True once for each time the button comes up while an icon is
    /// held and the pointer is outside the window: the page is told then. A button seen coming up inside
    /// the window was heard by the page, which lands the icon itself, and says nothing.
    pub(crate) fn step(&mut self, held: bool, outside: bool, down: bool) -> bool {
        if !held {
            self.armed = false;
            return false;
        }
        if down {
            self.armed = true;
            return false;
        }
        std::mem::take(&mut self.armed) && outside
    }
}

impl Pointer {
    pub fn set_regions(&self, regions: Vec<Rect>) {
        *lock(&self.regions) = sanitize_regions(regions);
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// The dock is about to say something (that an app could not be opened). One that hides itself
    /// comes out for it, or stays: words on a dock that is out of view would be seen by nobody.
    pub fn begin_saying(&self) {
        *lock(&self.saying) = Some(Instant::now() + SAYING);
    }

    fn is_saying(&self, now: Instant) -> bool {
        lock(&self.saying).is_some_and(|until| now < until)
    }

    /// The dock has been put at another edge. One that hides itself is in view there for as long as if it had something to
    /// say, so that the person sees where it is now. Another display may call it away from there at any time.
    fn show_itself(&self) {
        *lock(&self.showing) = Some(Instant::now() + SAYING);
    }

    fn is_showing(&self, now: Instant) -> bool {
        lock(&self.showing).is_some_and(|until| now < until)
    }

    /// What the loop has noticed: an icon is held now; the page was told of that many releases;
    /// that many looks kept the dock in view because of a held icon; that many corners were asked for.
    pub fn counts(&self) -> (bool, u64, u64, u64) {
        let count = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        (self.held.load(Ordering::Relaxed), count(&self.releases), count(&self.kept_by_held), count(&self.corners))
    }

    /// Runs the watching loop on its own thread until [`Pointer::stop`].
    pub fn watch(shared: Arc<Shared>) {
        let _ = thread::Builder::new().name("wowos-pointer".into()).spawn(move || {
            let mut inside = false;
            let mut hider = Hider::default();
            let mut follower = Follower::default();
            // Whether the page has been told that the dock is out of view.
            let mut told_away = false;
            let mut release = Release::default();
            let mut following = Following::default();
            let mut corners = Watcher::default();
            let started = Instant::now();
            let pretend = pretend_file();
            while !shared.pointer.stop.load(Ordering::Relaxed) {
                let Some(dock) = shared.windows.dock.get() else {
                    thread::sleep(FAR);
                    continue;
                };
                let window = surface::bounds(dock);
                let Some(Reading { at: (x, y), pretend_down }) = read(pretend.as_ref()) else {
                    corners.lost();
                    thread::sleep(FAR);
                    continue;
                };
                let near = window.inflate(24).contains(x, y);
                let screens = lock(&shared.screens).clone();
                let scale = screens.with_dock().map_or(1.0, |screen| screen.display.scale);
                // One lock, one scaled copy of the regions, for both questions: is the pointer on a
                // solid part, and is the whole window reported solid (an icon held).
                let (now_inside, held) = {
                    let regions = lock(&shared.pointer.regions);
                    let shown = on_screen(&regions, window, scale);
                    (near && shown.iter().any(|r| r.contains(x, y)), holding(&shown, window))
                };
                shared.pointer.held.store(held, Ordering::Relaxed);
                if now_inside != inside {
                    inside = now_inside;
                    surface::set_click_through(dock, !inside);
                    if !inside {
                        let _ = shared.app.emit_to("dock", "dock://pointer-left", ());
                    }
                } else if !inside && !surface::is_click_through(dock) {
                    // Something reset the window's styles; put the pass-through back.
                    surface::set_click_through(dock, true);
                }

                // An icon held and let go away from the window: say so, once.
                let down = pretend_down.unwrap_or_else(surface::primary_button_down);
                if release.step(held, !window.contains(x, y), down) {
                    let (px_x, px_y) = in_window_css(x, y, window, scale);
                    shared.pointer.releases.fetch_add(1, Ordering::Relaxed);
                    log::debug!("dock: an icon was let go outside its window; telling the page");
                    let _ = shared.app.emit_to("dock", "dock://drag-released", json!({ "x": px_x, "y": px_y }));
                }

                // The previews of an app's windows, above its icon: they stay while the pointer is on them or on the icon.
                let previews = shared.previews.follow(&shared, (x, y), inside, held, Instant::now(), &mut following);

                let now = started.elapsed().as_millis() as u64;
                mind_corners(&shared, &mut corners, &screens, now, (x, y), held || down || shared.panels.is_open());

                // Something of the dock's own is open where the dock is, or it has something to say.
                let dock_display = screens.with_dock().map_or("", |screen| screen.display.id.as_str());
                let grid_keeps_dock = shared.app_grid().dock;
                let busy = previews
                    || shared.panels.is_open_from("dock")
                    || overlays::NAMES
                        .iter()
                        .any(|name| overlays::keeps_dock(name, grid_keeps_dock) && shared.overlays.is_shown_on(&shared, name, dock_display))
                    || shared.pointer.is_saying(Instant::now());

                // A dock set to hide itself: decide whether it is in view.
                let (mode, pace) = shared.dock_hiding();
                let was_hidden = hider.is_hidden();
                if let Some(screen) = screens.with_dock().filter(|_| mode != DockAutoHide::Never) {
                    let moment = Moment {
                        // Only the dock itself holds it in view, not the whole strip of screen
                        // it sits in: resting the pointer beside it lets it go. An icon that is
                        // held keeps it in view wherever the pointer has gone with it.
                        on_dock: on_dock(was_hidden, inside, held),
                        at_edge: at_edge(screen.display.bounds, &screen.layout, x, y),
                        covered: mode == DockAutoHide::Covered && covered(&shared, screen, screens.several()),
                        busy: busy || shared.pointer.is_showing(Instant::now()),
                    };
                    if held && !was_hidden && !inside {
                        // Without the held icon this look would have counted as the pointer being away.
                        shared.pointer.kept_by_held.fetch_add(1, Ordering::Relaxed);
                    }
                    hider.step(mode, pace, now, moment);
                } else {
                    hider = Hider::default();
                }

                // Decide whether it goes somewhere else: where it is called to, if it is set to, or to another edge.
                let on = lock(&shared.dock_at).clone();
                let (chosen, at) = shared.dock_edges();
                let follows = screens.several() && shared.dock_follows();
                let moment = dock_follow::Moment {
                    called_to: if follows { call(&screens, (x, y), shell::is_covered) } else { None },
                    chosen,
                    busy,
                    held: held || down,
                    hidden: hider.is_hidden(),
                    on: on.as_deref(),
                    at,
                };
                if let Some(to) = follower.step(now, moment) {
                    send(&shared, to);
                }

                let away = hider.is_hidden() || follower.is_away();
                if away != told_away {
                    told_away = away;
                    shared.update(|state| state.dock_hidden = away);
                }
                // While the button is down, look often. The release of a held icon is then told within a frame; and something
                // dragged here from another program finds the dock solid however fast it comes, and does not fall through
                // it onto what is behind. The button up is not worth it, not even with an icon held (a page that went away).
                let often = looks_often(near, down, previews, Waits {
                    follower: follower.is_under_way(),
                    corners: corners.is_waiting(),
                    hider: hider.is_waiting(),
                });
                thread::sleep(if often { NEAR } else { FAR });
            }
        });
    }
}

/// The waits that are running, each of which has to be ended on time.
#[derive(Clone, Copy, Default)]
struct Waits {
    /// The dock is on its way to another edge or display.
    follower: bool,
    /// A corner is waiting for the pointer to rest in it.
    corners: bool,
    /// The dock is about to leave, or about to come out: the delay the person has asked for may be as short as a tenth of a second, so it
    /// is looked at often for as long as it runs.
    hider: bool,
}

/// Whether the loop looks at the pointer every frame and not at its rest: the pointer is near the dock, a button is down, a preview is
/// open, or a wait is running.
fn looks_often(near: bool, down: bool, previews: bool, waits: Waits) -> bool {
    near || down || previews || waits.follower || waits.corners || waits.hider
}

/// Whether the hider is to treat the pointer as on the dock: it is over a solid part and the dock is
/// in view, or an icon is held (the dock, which is in view then, stays so wherever the pointer goes).
pub(crate) fn on_dock(was_hidden: bool, inside: bool, held: bool) -> bool {
    !was_hidden && (inside || held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wowos_shell::dock_hide::Pace;
    use wowos_shell::model::Settings;

    /// What the dock's two waits are at first: out at once, away after 700 milliseconds.
    const USUAL: Pace = Pace { show_ms: 0, hide_ms: 700 };
    const LINGER_MS: u64 = USUAL.hide_ms;

    #[test]
    fn a_wait_that_is_running_is_looked_at_often_and_a_rest_is_not() {
        assert!(!looks_often(false, false, false, Waits::default()));
        assert!(looks_often(true, false, false, Waits::default()));
        assert!(looks_often(false, true, false, Waits::default()));
        assert!(looks_often(false, false, true, Waits::default()));
        for waits in [Waits { follower: true, ..Waits::default() }, Waits { corners: true, ..Waits::default() }, Waits { hider: true, ..Waits::default() }] {
            assert!(looks_often(false, false, false, waits));
        }
        // The hider's own waits, both of them, are such waits: the dock about to leave, and the dock pressed for at the edge.
        let (mut leaving, mut coming) = (Hider::default(), Hider::default());
        let pace = Pace { show_ms: 1500, hide_ms: 5000 };
        let away = Moment::default();
        assert!(!leaving.is_waiting());
        leaving.step(DockAutoHide::Always, pace, 0, away);
        assert!(leaving.is_waiting() && !leaving.is_hidden(), "the delay to hide is running");
        coming.step(DockAutoHide::Always, pace, 0, away);
        coming.step(DockAutoHide::Always, pace, 5000, away);
        assert!(coming.is_hidden() && !coming.is_waiting());
        coming.step(DockAutoHide::Always, pace, 5100, Moment { at_edge: true, ..away });
        assert!(coming.is_waiting() && coming.is_hidden(), "the delay to show is running");
        coming.step(DockAutoHide::Always, pace, 6600, Moment { at_edge: true, ..away });
        assert!(!coming.is_hidden() && !coming.is_waiting());
    }

    #[test]
    fn the_edge_is_the_bottom_of_the_docks_part_of_the_screen_and_of_the_screen() {
        let bounds = PxRect::new(0, 0, 1920, 1200);
        // Beside the taskbar the dock's floor is the top of the taskbar.
        let beside = wowos_shell::layout::layout(bounds, PxRect { bottom: 1140, ..bounds }, true, 1.25, &Default::default());
        assert!(at_edge(bounds, &beside, 900, 1138) && at_edge(bounds, &beside, 900, 1140));
        // On the taskbar itself nobody calls for the dock, but a pointer pushed all the way down does.
        assert!(!at_edge(bounds, &beside, 900, 1100) && !at_edge(bounds, &beside, 900, 1160));
        assert!(at_edge(bounds, &beside, 900, 1199));
        // In its place the floor is the bottom of the display, which the pointer cannot pass.
        let full = wowos_shell::layout::layout(bounds, bounds, true, 1.25, &Default::default());
        assert!(at_edge(bounds, &full, 0, 1199) && at_edge(bounds, &full, 1919, 1199));
        assert!(!at_edge(bounds, &full, 900, 1190) && !at_edge(bounds, &full, 1920, 1199));
        // The first line of a display below is not this one's edge.
        assert!(!at_edge(bounds, &full, 900, 1200));
    }

    #[test]
    fn the_edge_of_a_dock_at_the_side_is_that_side_from_the_menu_bar_to_the_taskbar() {
        let bounds = PxRect::new(1920, 0, 3840, 1200);
        let above_the_taskbar = PxRect { bottom: 1140, ..bounds };
        let mut settings = Settings::default();
        settings.dock.position = DockPosition::Left;
        let left = wowos_shell::layout::layout(bounds, above_the_taskbar, true, 1.25, &settings);
        assert!(at_edge(bounds, &left, 1920, 600) && at_edge(bounds, &left, 1925, 600));
        assert!(!at_edge(bounds, &left, 1926, 600) && !at_edge(bounds, &left, 1919, 600), "not the display beside it");
        assert!(at_edge(bounds, &left, 1920, 35) && at_edge(bounds, &left, 1920, 1139));
        assert!(!at_edge(bounds, &left, 1920, 34), "the corner with the first menu");
        assert!(!at_edge(bounds, &left, 1920, 1160), "the taskbar's own corner");
        assert!(!at_edge(bounds, &left, 2900, 1199), "the bottom is no edge of a dock that is elsewhere");
        settings.dock.position = DockPosition::Right;
        let right = wowos_shell::layout::layout(bounds, bounds, true, 1.25, &settings);
        assert!(at_edge(bounds, &right, 3839, 600) && at_edge(bounds, &right, 3834, 600) && !at_edge(bounds, &right, 3833, 600));
        assert!(!at_edge(bounds, &right, 1920, 600));
        // Another program's bar is between the dock and the edge: at either of the two.
        let beside = wowos_shell::layout::layout(bounds, PxRect { right: 3780, ..bounds }, true, 1.25, &settings);
        assert!(at_edge(bounds, &beside, 3777, 600) && at_edge(bounds, &beside, 3839, 600) && !at_edge(bounds, &beside, 3800, 600));
    }

    #[test]
    fn the_edge_of_a_display_without_the_dock_calls_for_it() {
        // One display beside the other, the second one larger, with a taskbar of 48 along its bottom.
        let above = |display: &wowos_shell::displays::Display| PxRect { bottom: display.bounds.bottom - if display.primary { 0 } else { 48 }, ..display.bounds };
        let sizes = [(1920, 1200, 1.25), (2560, 1440, 1.0)];
        let screens = Screens::new(crate::screens::pretend(&sizes), &Default::default(), None, above);
        let free = |_: PxRect| false;
        assert_eq!(call(&screens, (3000, 1390), free), Some("D2"), "on top of the taskbar, where the dock would stand");
        assert_eq!(call(&screens, (3000, 1439), free), Some("D2"), "all the way down, below the taskbar");
        assert_eq!(call(&screens, (3000, 1410), free), None, "on the taskbar, which is there to be used");
        assert_eq!(call(&screens, (3000, 1300), free), None);
        assert_eq!(call(&screens, (900, 1199), free), None, "the dock is there already");
        assert_eq!(call(&screens, (3000, 1390), |display| display.left == 1920), None, "a film has that display to itself");
        assert_eq!(call(&Screens::default(), (0, 0), free), None);
    }

    #[test]
    fn a_pretend_position_is_two_whole_numbers() {
        assert_eq!(parse_position("900,1139"), Some((900, 1139)));
        assert_eq!(parse_position(" -20 , 5\r\n"), Some((-20, 5)));
        assert_eq!(parse_position("900"), None);
        assert_eq!(parse_position("a,b"), None);
        assert_eq!(parse_position(""), None);
    }

    #[test]
    fn a_pretend_pointer_may_say_whether_the_button_is_down() {
        assert_eq!(parse_pretend("900,1139"), Some(((900, 1139), false)));
        assert_eq!(parse_pretend("900,1139,1"), Some(((900, 1139), true)));
        assert_eq!(parse_pretend(" -20 , 5 , 0 \r\n"), Some(((-20, 5), false)));
        assert_eq!(parse_pretend("900,1139,2"), None);
        assert_eq!(parse_pretend("900,1139,1,1"), None);
        assert_eq!(parse_pretend("900"), None);
        assert_eq!(parse_pretend(""), None);
    }

    #[test]
    fn regions_are_scaled_and_moved_to_the_window() {
        let window = PxRect::from_size(0, 1024, 1920, 176);
        let regions = [Rect { x: 500.0, y: 72.0, width: 400.0, height: 69.0 }];
        let screen = on_screen(&regions, window, 1.25);
        assert_eq!((screen[0].left, screen[0].top), (625, 1114));
        // One pixel of slack on the far edges, so rounding never leaves a dead line.
        assert_eq!((screen[0].right, screen[0].bottom), (625 + 500 + 1, 1114 + 86 + 1));
        assert!(screen[0].contains(700, 1150) && !screen[0].contains(600, 1150));
    }

    // Numbers from the page ---------------------------------------------------------------------------

    fn region(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect { x, y, width, height }
    }

    #[test]
    fn at_most_thirty_two_regions_are_kept() {
        let many: Vec<Rect> = (0..1000).map(|i| region(f64::from(i), 0.0, 1.0, 1.0)).collect();
        let kept = sanitize_regions(many);
        assert_eq!(kept.len(), MAX_REGIONS);
        // The first ones, in the order they came.
        assert_eq!((kept[0].x, kept[31].x), (0.0, 31.0));
        assert_eq!(sanitize_regions(Vec::new()), Vec::new());
    }

    #[test]
    fn region_lengths_are_made_safe_before_they_are_kept() {
        let kept = sanitize_regions(vec![
            region(f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::NAN),
            region(1e300, -1e300, 1e300, 1e300),
            region(5.5, 6.5, -3.0, -1e300),
        ]);
        assert_eq!(kept[0], region(0.0, 0.0, 0.0, 0.0));
        assert_eq!(kept[1], region(REGION_LIMIT, -REGION_LIMIT, REGION_LIMIT, REGION_LIMIT));
        assert_eq!(kept[2], region(5.5, 6.5, 0.0, 0.0), "a negative size is no size");
    }

    #[test]
    fn a_region_with_extreme_numbers_stays_within_a_pixel_of_the_window() {
        let window = PxRect::from_size(-1920, 1024, 1920, 176);
        let extremes = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, -1e300, f64::MAX, f64::MIN, f64::MIN_POSITIVE, 0.0, -0.0];
        for scale in [1.0, 1.25, 4.0, 0.0, -2.0, f64::NAN, f64::INFINITY, 1e300] {
            for x in extremes {
                for w in extremes {
                    let on = region_on_screen(&region(x, x, w, w), window, scale);
                    let bounds = window.inflate(1);
                    assert!(
                        on.left >= bounds.left && on.top >= bounds.top && on.right <= bounds.right && on.bottom <= bounds.bottom,
                        "x {x} w {w} scale {scale}: {on:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_window_at_the_edge_of_the_number_range_does_not_overflow() {
        for window in [PxRect::new(i32::MAX - 10, i32::MAX - 10, i32::MAX, i32::MAX), PxRect::new(i32::MIN, i32::MIN, i32::MIN + 10, i32::MIN + 10)] {
            for page in [region(1e300, 1e300, 1e300, 1e300), region(-1e300, -1e300, 1e300, 1e300), region(0.0, 0.0, 1e300, 1e300)] {
                let on = region_on_screen(&page, window, 1.5);
                assert!(on.left >= window.left.saturating_sub(1) && on.right <= window.right.saturating_add(1), "{on:?}");
                assert!(on.top >= window.top.saturating_sub(1) && on.bottom <= window.bottom.saturating_add(1), "{on:?}");
            }
        }
    }

    // The hider holds the dock while an icon is held --------------------------------------------------

    #[test]
    fn the_whole_window_reported_solid_is_an_icon_held() {
        // 1536 by 140.8 CSS pixels at 125 percent on a 1920 by 176 window: what the page reports when it lifts an icon.
        let window = PxRect::from_size(0, 1024, 1920, 176);
        let held = on_screen(&[region(0.0, 0.0, 1536.0, 140.8)], window, 1.25);
        assert!(holding(&held, window));
        // The page measures whole CSS pixels (`innerHeight` is rounded), so a pixel either way still counts.
        for height in [140.0, 141.0] {
            assert!(holding(&on_screen(&[region(0.0, 0.0, 1536.0, height)], window, 1.25), window), "{height}");
        }
        // A window moved by the display's origin is the same thing.
        let second = PxRect::from_size(-1920, 1024, 1920, 176);
        assert!(holding(&on_screen(&[region(0.0, 0.0, 1536.0, 140.8)], second, 1.25), second));
    }

    #[test]
    fn a_resting_or_engaged_dock_is_not_an_icon_held() {
        let window = PxRect::from_size(0, 1024, 1920, 176);
        // The resting dock: a rectangle below the window's top.
        assert!(!holding(&on_screen(&[region(500.0, 72.0, 400.0, 69.0)], window, 1.25), window));
        // The engaged dock starts about 40 pixels down and is as wide as the dock.
        assert!(!holding(&on_screen(&[region(300.0, 40.0, 900.0, 100.0)], window, 1.25), window));
        // Wide but short, or tall but narrow, is not the whole window.
        assert!(!holding(&on_screen(&[region(0.0, 0.0, 1536.0, 70.0)], window, 1.25), window));
        assert!(!holding(&on_screen(&[region(0.0, 0.0, 700.0, 140.8)], window, 1.25), window));
        // A region that starts below the top does not hold even if it reaches the far edges.
        assert!(!holding(&on_screen(&[region(0.0, 20.0, 1536.0, 140.8)], window, 1.25), window));
        assert!(!holding(&[], window));
    }

    #[test]
    fn one_region_among_others_is_enough() {
        let window = PxRect::from_size(0, 1024, 1920, 176);
        let shown = on_screen(&[region(500.0, 72.0, 400.0, 69.0), region(0.0, 0.0, 1536.0, 140.8)], window, 1.25);
        assert!(holding(&shown, window));
    }

    #[test]
    fn a_held_icon_keeps_the_dock_in_view_where_the_pointer_has_gone() {
        // The pointer is off the solid parts (a drag that strayed above the window) and the dock is in view.
        assert!(on_dock(false, false, true));
        // Not held: the same pointer lets it go, as before.
        assert!(!on_dock(false, false, false));
        // On the dock, held or not.
        assert!(on_dock(false, true, false) && on_dock(false, true, true));
        // A dock that is away stays away: only the edge calls it back.
        assert!(!on_dock(true, true, true) && !on_dock(true, false, true));
    }

    /// Drives the hider the way the loop does: a pointer that has left the dock at time 0, looked at
    /// every 16 ms for `seconds`; whether the dock is away at the end.
    fn away_after(seconds: u64, held: bool) -> bool {
        let mut hider = Hider::default();
        let mut now = 0;
        while now <= seconds * 1000 {
            let moment = Moment { on_dock: on_dock(hider.is_hidden(), false, held), ..Moment::default() };
            hider.step(DockAutoHide::Always, USUAL, now, moment);
            now += 16;
        }
        hider.is_hidden()
    }

    #[test]
    fn an_auto_hiding_dock_does_not_slide_away_under_a_held_icon() {
        // Without an icon held it goes after the linger, as before.
        assert!(!away_after(0, false));
        assert!(away_after(LINGER_MS / 1000 + 1, false));
        // With one held it never does, however long the drag wanders.
        assert!(!away_after(0, true));
        assert!(!away_after(60, true));
    }

    #[test]
    fn letting_go_starts_the_usual_linger_from_that_moment() {
        let mut hider = Hider::default();
        // Held for ten seconds, wandering outside.
        for now in (0..10_000).step_by(16) {
            hider.step(DockAutoHide::Always, USUAL, now, Moment { on_dock: on_dock(false, false, true), ..Moment::default() });
        }
        assert!(!hider.is_hidden());
        // Let go at 10 s, pointer still away: it stays for the linger and then goes.
        hider.step(DockAutoHide::Always, USUAL, 10_000, Moment::default());
        hider.step(DockAutoHide::Always, USUAL, 10_000 + LINGER_MS - 1, Moment::default());
        assert!(!hider.is_hidden());
        hider.step(DockAutoHide::Always, USUAL, 10_000 + LINGER_MS, Moment::default());
        assert!(hider.is_hidden());
    }

    // Something to say --------------------------------------------------------------------------------

    #[test]
    fn a_dock_has_something_to_say_for_as_long_as_the_page_shows_it() {
        let pointer = Pointer::default();
        let before = Instant::now();
        assert!(!pointer.is_saying(before));
        pointer.begin_saying();
        assert!(pointer.is_saying(before) && pointer.is_saying(before + SAYING - Duration::from_millis(1)));
        assert!(!pointer.is_saying(Instant::now() + SAYING));

        // Being shown at another edge is not that: another display may call for it.
        let pointer = Pointer::default();
        pointer.show_itself();
        assert!(pointer.is_showing(before + SAYING - Duration::from_millis(1)) && !pointer.is_saying(before));
        assert!(!pointer.is_showing(Instant::now() + SAYING));
        // The page keeps its own time: the two numbers have to be the same.
        let page = include_str!("../../ui/src/surfaces/dock/Dock.svelte");
        assert!(page.contains(&format!("const NOTICE_MS = {};", SAYING.as_millis())));
    }

    #[test]
    fn an_absent_dock_comes_out_for_it_and_goes_when_it_is_said() {
        let mut hider = Hider::default();
        hider.step(DockAutoHide::Always, USUAL, 0, Moment::default());
        assert!(hider.step(DockAutoHide::Always, USUAL, LINGER_MS, Moment::default()));
        let saying = Moment { busy: true, ..Moment::default() };
        assert!(!hider.step(DockAutoHide::Always, USUAL, 10_000, saying));
        assert!(!hider.step(DockAutoHide::Always, USUAL, 14_999, saying));
        assert!(!hider.step(DockAutoHide::Always, USUAL, 15_000, Moment::default()));
        assert!(hider.step(DockAutoHide::Always, USUAL, 15_000 + LINGER_MS, Moment::default()));
    }

    // A held icon let go away from the window ---------------------------------------------------------

    /// Runs `looks` of (held, outside, down) through a fresh `Release` and says at which of them it fired.
    fn fired(looks: &[(bool, bool, bool)]) -> Vec<usize> {
        let mut release = Release::default();
        looks.iter().enumerate().filter_map(|(i, &(held, outside, down))| release.step(held, outside, down).then_some(i)).collect()
    }

    #[test]
    fn the_button_coming_up_outside_while_an_icon_is_held_is_told_once() {
        // Held, button down inside, down outside, up outside, then it stays up for a while.
        let looks = [(true, false, true), (true, true, true), (true, true, true), (true, true, false), (true, true, false), (true, true, false)];
        assert_eq!(fired(&looks), vec![3]);
    }

    #[test]
    fn a_release_inside_the_window_is_the_pages_own_and_is_not_told() {
        let looks = [(true, false, true), (true, false, true), (true, false, false), (true, true, false)];
        assert_eq!(fired(&looks), Vec::<usize>::new(), "the pointer going outside after the button is up is not a release");
    }

    #[test]
    fn nothing_is_told_when_no_icon_is_held() {
        let looks = [(false, true, true), (false, true, false), (false, true, true), (false, true, false)];
        assert_eq!(fired(&looks), Vec::<usize>::new());
    }

    #[test]
    fn a_button_that_was_never_seen_down_while_held_is_not_a_release() {
        // The icon is held (the page reported it) but the button is already up at the first look and nothing was seen.
        assert_eq!(fired(&[(true, true, false), (true, true, false)]), Vec::<usize>::new());
    }

    #[test]
    fn each_press_is_told_separately_and_an_icon_put_down_forgets_the_press() {
        let looks = [
            (true, true, true),
            (true, true, false), // told
            (true, true, false),
            (true, true, true), // pressed again with the icon still held (landing, say)
            (true, true, false), // told again
            (true, true, true),
            (false, true, true), // the icon is put down while the button is down
            (true, true, false), // held again with the button up: no press was seen since
        ];
        assert_eq!(fired(&looks), vec![1, 4]);
    }

    #[test]
    fn the_press_is_remembered_whether_or_not_the_pointer_was_outside_when_it_began() {
        let looks = [(true, false, true), (true, true, false)];
        assert_eq!(fired(&looks), vec![1]);
    }

    #[test]
    fn the_point_told_to_the_page_is_in_css_pixels_from_the_windows_corner() {
        let window = PxRect::from_size(0, 1024, 1920, 176);
        assert_eq!(in_window_css(600, 1000, window, 1.25), (480.0, -19.2));
        assert_eq!(in_window_css(0, 1024, window, 1.0), (0.0, 0.0));
        let second = PxRect::from_size(-1920, 1024, 1920, 176);
        assert_eq!(in_window_css(-960, 1124, second, 1.0), (960.0, 100.0));
        // A scale that is not sensible counts as 1, and the subtraction cannot overflow.
        assert_eq!(in_window_css(10, 1034, window, 0.0), (10.0, 10.0));
        assert_eq!(in_window_css(10, 1034, window, f64::NAN), (10.0, 10.0));
        let far = PxRect::from_size(i32::MIN, i32::MIN, 10, 10);
        let (a, b) = in_window_css(i32::MAX, i32::MAX, far, 1.0);
        assert!(a.is_finite() && b.is_finite());
    }
}
