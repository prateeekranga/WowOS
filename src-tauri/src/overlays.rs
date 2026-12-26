//! The surfaces that open over the desktop on request: Search, the App Grid and the view of all windows
//! (`overview.rs`), each in its own see-through window, and Settings in an ordinary window.
//!
//! A see-through one opens in three steps so that it never appears half-drawn: the core places
//! its hidden window and tells the page to draw (`surface://show`); the page answers when it has
//! (`surface_ready`); only then is the window shown.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::PxRect;
use wowos_shell::displays::Display;
use wowos_shell::glass_steps::Surface;
use wowos_shell::layout::search_box;
use wowos_shell::model::{AppGridSettings, GlassStep, GridBackground, GridFrame, Material, Pane, Rect, Scheme, SearchSettings};
use wowos_shell::{control, surface, util};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::overview::Leave;
use crate::previews::on_main;
use crate::screens::Screens;
use crate::store::{Shared, lock};
use crate::welcome::Entrance;
use crate::{engine, goodbye, overview, welcome};

/// The names of the overlays, and of their pages.
pub const NAMES: [&str; 3] = ["search", "grid", overview::LABEL];

/// Settings' usual size in CSS pixels, which holds five cards in a row, and the smallest it can be made: the same share of the usual
/// size that the smallest was before the pages had cards.
const SETTINGS_SIZE: (f64, f64) = (880.0, 620.0);
const SETTINGS_MIN: (f64, f64) = (515.0, 385.0);
/// The longest word that Settings is opened at: more than any page id or name of a setting.
const SECTION_LENGTH: usize = 64;
/// Room left around Settings on a display too small for its usual size, CSS pixels.
const SETTINGS_MARGIN: f64 = 40.0;
/// How long a closed overlay keeps its window before giving it up. Opening one again within
/// this time is instant; after it, about a quarter of a second, and the memory is free meanwhile.
const KEEP_HIDDEN: Duration = Duration::from_secs(180);

/// [`KEEP_HIDDEN`], which development builds can shorten to watch it happen.
fn keep_hidden() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(seconds) = std::env::var("WOWOS_KEEP_HIDDEN_SECS").ok().and_then(|s| s.parse().ok()) {
        return Duration::from_secs(seconds);
    }
    KEEP_HIDDEN
}

#[derive(Default)]
struct Overlay {
    /// The native window, once created.
    window: isize,
    /// The window is being made on another thread.
    creating: bool,
    /// The page has loaded and is listening.
    loaded: bool,
    /// Someone asked for it and has not dismissed it since.
    wanted: bool,
    /// The display it was asked for on, by its id. None is the main one.
    on: Option<String>,
    shown: bool,
    /// Put away, and its window still there for the moment in which its page fades (`goodbye.rs`).
    going: bool,
    /// The window that had the keyboard before, to hand it back.
    previous: isize,
    /// When it was last put away.
    hidden_at: Option<Instant>,
    /// Which asking or putting away the record is at: every opening and every putting away takes a new
    /// number for it (`Overlays::next_generation`), so that no two are alike. What a putting away still
    /// has to do later (tell the page and the engine, hand the keyboard back) is done only if the record
    /// is still at the number it was made for: anything newer has made it out of date.
    generation: u64,
}

/// What a dismissal found in an overlay's record.
#[derive(Debug, PartialEq, Eq)]
struct Dismissed {
    /// The window was on screen as far as the record goes: it is hidden and the keyboard handed back.
    was_shown: bool,
    /// It was asked for, and its page may have been told to draw, but it had not appeared yet.
    was_wanted: bool,
    window: isize,
    previous: isize,
    /// The record's generation once the dismissal was recorded: the dismissal's own if it found anything
    /// to put away, otherwise whatever the last opening or putting away left there.
    generation: u64,
}

/// How an overlay goes from the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Going {
    AtOnce,
    /// Its page fades first, unless there are to be fewer animations.
    Fading,
}

/// What `ready` does once it has shown the window, given the record as it is by then.
#[derive(Debug, PartialEq, Eq)]
enum Late {
    /// Still meant to be on screen.
    Stay,
    /// Dismissed while it was being shown, and asked for again since: the window goes back, the new
    /// opening looks after the engine.
    HideWindow,
    /// Dismissed while it was being shown: the window and the engine both go back.
    HideWindowAndEngine,
}

impl Overlay {
    /// Records that someone asked for it: it is wanted from now on, and the record is at `generation`.
    fn open(&mut self, generation: u64) {
        self.wanted = true;
        self.going = false;
        self.generation = generation;
    }

    /// Takes back an opening that has not appeared yet. False when there is none to take back.
    fn take_back(&mut self, now: Instant, generation: u64) -> bool {
        if self.shown || !self.wanted {
            return false;
        }
        self.wanted = false;
        self.hidden_at = Some(now);
        self.generation = generation;
        true
    }

    /// Records a dismissal and says what it found. Only a dismissal that found something is a putting
    /// away and takes `generation`: one that found nothing must not make out of date what an earlier
    /// putting away still has to do.
    fn dismiss(&mut self, now: Instant, generation: u64) -> Dismissed {
        let (was_wanted, was_shown) = (self.wanted, self.shown);
        self.wanted = false;
        self.shown = false;
        if was_wanted || was_shown {
            self.hidden_at = Some(now);
            self.generation = generation;
        }
        Dismissed {
            was_shown,
            was_wanted,
            window: self.window,
            previous: if was_shown { std::mem::take(&mut self.previous) } else { 0 },
            generation: self.generation,
        }
    }

    /// The time for its goodbye is over: whether its window is to be hidden now, which it is when nothing has asked for it since the putting away at
    /// `generation`.
    fn end_goodbye(&mut self, generation: u64) -> bool {
        let ends = self.going && self.is_put_away_at(generation);
        if ends {
            self.going = false;
        }
        ends
    }

    /// The window could not be made: it is not asked for any more.
    fn abandon(&mut self, generation: u64) {
        self.creating = false;
        if self.wanted {
            self.wanted = false;
            self.generation = generation;
        }
    }

    /// Whether the record is still the dismissed one that a putting away at `generation` left, so that
    /// what that putting away has still to do is still right: nothing has asked for it, shown it or put it
    /// away since.
    fn is_put_away_at(&self, generation: u64) -> bool {
        self.generation == generation && !self.wanted && !self.shown
    }
}

/// The window the keyboard goes back to when an overlay is put away, after a dismissal found that the
/// overlay was shown again while it hid the window. The dismissal took the real previous window out of the
/// record (`found`); the opening that came in meanwhile recorded the overlay itself as the one that had the
/// keyboard, because nothing else was in front at that moment (`overlay` is the overlay's own window). So the
/// real one goes back, unless the record holds a better one.
pub(crate) fn previous_to_keep(recorded: isize, overlay: isize, found: isize) -> isize {
    if found != 0 && (recorded == 0 || recorded == overlay) { found } else { recorded }
}

/// What `ready` does after showing the window: a dismissal can come in between its decision to show
/// and the showing, and then the window must not stay up.
fn late(shown: bool, wanted: bool) -> Late {
    match (shown, wanted) {
        (true, _) => Late::Stay,
        (false, true) => Late::HideWindow,
        (false, false) => Late::HideWindowAndEngine,
    }
}

/// What the end of a dismissal does once the window has been hidden, from the record as it is by then:
/// the hiding made from any thread but the main one waits on the main thread, and the overlay can be
/// asked for again, there, in the meantime. The panels end a close by the same rule.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Tail {
    /// Still dismissed: the page and the engine are told (see `tell_to_hide`), and the keyboard is
    /// handed back.
    Finish,
    /// Asked for again and already drawn and shown: the window that was just hidden is that
    /// opening's, and goes back with what `ready` gives an opening (see `reshow`).
    Reshow,
    /// Asked for again and not drawn yet: that opening shows the window when its page is ready, and
    /// tells the page and the engine itself; nothing here may undo it.
    Leave,
}

pub(crate) fn after_hide(shown: bool, wanted: bool) -> Tail {
    match (shown, wanted) {
        (true, _) => Tail::Reshow,
        (false, true) => Tail::Leave,
        (false, false) => Tail::Finish,
    }
}

/// Whether a dismissal that did not find the overlay on screen, as far as its record goes, has something to put away all the same: it was being opened
/// (`found`), or its window is a stray one. One that is still fading (`going`) is neither: the end of that puts it away.
fn is_left_over(found: &Dismissed, going: bool, visible: impl FnOnce(HWND) -> bool) -> bool {
    found.was_wanted || (!going && is_stray(found.window, visible))
}

/// Whether the window of an overlay whose record says it is put away is on screen all the same: a show
/// that raced with a dismissal. `visible` is asked only when there is a window.
fn is_stray(window: isize, visible: impl FnOnce(HWND) -> bool) -> bool {
    window != 0 && visible(util::hwnd(window))
}

/// How often each repair below was needed. For the report: a test that presses the Search key twice
/// in quick succession, many times, sees these move and the windows end hidden.
#[derive(Default)]
struct Repairs {
    take_backs: AtomicU64,
    late_hides: AtomicU64,
    stray_hides: AtomicU64,
    begin_hides: AtomicU64,
}

#[derive(Default)]
pub struct Overlays {
    all: Mutex<HashMap<String, Overlay>>,
    repairs: Repairs,
    /// The last number given out by `next_generation`.
    clock: AtomicU64,
}

pub fn is_overlay(name: &str) -> bool {
    NAMES.contains(&name)
}

/// Whether the dock stays in view, in front of this overlay, so that it can be used. All windows always keeps it; the App Grid does as long
/// as the person has not asked for the whole display (`appGrid.dock`, passed as `grid_keeps_it`); Search never does.
pub fn keeps_dock(name: &str, grid_keeps_it: bool) -> bool {
    match name {
        "grid" => grid_keeps_it,
        overview::LABEL => true,
        _ => false,
    }
}

/// Whether an overlay or a panel takes the keyboard when it is shown. It always does, but for a test of a development build that sets
/// `WOWOS_NO_KEYBOARD`, because someone may be typing in another program meanwhile.
pub(crate) fn takes_keyboard() -> bool {
    !(cfg!(debug_assertions) && std::env::var_os("WOWOS_NO_KEYBOARD").is_some())
}

/// The size Settings opens at on a display whose usable area is `work_width` by `work_height`
/// physical pixels: the usual size, or less where that would not fit (with a margin), never less
/// than the smallest. A scale that is not a positive number counts as 1.
fn settings_size(work_width: i32, work_height: i32, scale: f64) -> (f64, f64) {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let fit = |usual: f64, work: i32, least: f64| (f64::from(work.max(0)) / scale - SETTINGS_MARGIN).min(usual).max(least);
    (fit(SETTINGS_SIZE.0, work_width, SETTINGS_MIN.0), fit(SETTINGS_SIZE.1, work_height, SETTINGS_MIN.1))
}

/// Where an overlay's window goes on a display, physical pixels. Search's depends on what the person asked of its size, place and rows
/// (`search`) and on where the menu bar on that display ends (`bar_bottom`, None for a display without one); the others fill the display.
pub(crate) fn rect_for(name: &str, display: &Display, search: &SearchSettings, bar_bottom: Option<i32>) -> PxRect {
    let bounds = display.bounds;
    if name == "search" {
        search_box(bounds, display.scale, bar_bottom, search).window
    } else {
        // One pixel short of the whole display on every side. A window that covers a display
        // exactly is taken for a full-screen app, and Windows then silences notifications.
        bounds.inflate(-1)
    }
}

/// The pane that overlay `name` opens with, given the pane of everything that opens (`rest`). The App Grid over the whole display and the view
/// of all windows stay exactly as they were whatever kind and strength of glass is chosen: dark, frosted and `standard`, which is not held under
/// a limit and is drawn on the blurred copy of the wallpaper, as it always was. Only `solid` reaches them: when the glass is solid there is no
/// picture. Search has the pane of the rest, and so has the sheet of the App Grid that stands in a window in the middle (`appGrid.frame`), which
/// is a panel like the others, but always dark, because the names on it are white.
fn pane_of(name: &str, rest: Pane, grid: &AppGridSettings) -> Pane {
    match name {
        "grid" if grid.frame == GridFrame::Window && rest.step != GlassStep::Solid => Pane { scheme: Scheme::Dark, ..rest },
        "grid" | overview::LABEL => Pane {
            scheme: Scheme::Dark,
            material: Material::Frosted,
            step: if rest.step == GlassStep::Solid { GlassStep::Solid } else { GlassStep::Standard },
        },
        _ => rest,
    }
}

/// What the picture behind an overlay is held as, or None where none is cut: the App Grid on a plain background has no picture, and the one on
/// the wallpaper is held by the darkness the person chose, or as a panel is where it is a sheet in a window. Everything else is held as a panel is.
fn held_as(name: &str, grid: &AppGridSettings) -> Option<Surface> {
    match name {
        "grid" if grid.background == GridBackground::Plain => None,
        "grid" if grid.frame == GridFrame::Window => Some(Surface::Panel),
        "grid" => Some(Surface::Grid(grid.darkness)),
        _ => Some(Surface::Panel),
    }
}

/// The message that shows an overlay: the pane, flat (`scheme`, `material` and `step`), and the address of the picture behind it.
fn show_of(pane: Pane, backdrop: Option<String>) -> Value {
    #[derive(Serialize)]
    struct Show {
        #[serde(flatten)]
        pane: Pane,
        backdrop: Option<String>,
    }
    serde_json::to_value(Show { pane, backdrop }).unwrap_or_default()
}

/// The strip along its edge that the dock takes on this display, for the page whose window is at `window`: CSS pixels from the corner of
/// that. None when the dock is on another display.
fn dock_strip(screens: &Screens, display: &Display, window: PxRect) -> Option<Rect> {
    let strip = screens.with_dock().filter(|screen| screen.display.id == display.id)?.layout.dock_reserved;
    let css = |length: i32| f64::from(length) / display.scale;
    Some(Rect { x: css(strip.left - window.left), y: css(strip.top - window.top), width: css(strip.width()), height: css(strip.height()) })
}

/// Whether a surface is told where the dock is, because it ends above it: the App Grid leaves its strip free, and the list of Search shows only the
/// rows that fit between its field and the dock.
fn above_the_dock(name: &str) -> bool {
    matches!(name, "grid" | "search")
}

impl Overlays {
    /// Opens a surface, or dismisses it if it is already open. `on` is the display it is asked for on, by its id; the main
    /// one when there is none, or it is not there.
    pub fn toggle(&self, shared: &Arc<Shared>, name: &str, on: Option<String>) -> Result<(), String> {
        if name == "settings" {
            open_settings(shared, "general", on.as_deref());
            return Ok(());
        }
        if !is_overlay(name) {
            return Err(format!("unknown surface: {name}"));
        }
        {
            let mut all = lock(&self.all);
            if let Some(overlay) = all.get_mut(name) {
                if overlay.shown {
                    drop(all);
                    self.leave(shared, name, Leave::Back);
                    return Ok(());
                }
                // Asked for twice before it could appear: the second asking takes it back. The page
                // may already have been told to draw and the engine to show it, so both are undone
                // (with no lock held: the tail takes the record's lock itself).
                let generation = self.next_generation();
                if overlay.take_back(Instant::now(), generation) {
                    drop(all);
                    self.repairs.take_backs.fetch_add(1, Ordering::Relaxed);
                    log::debug!("{name}: taken back before it appeared");
                    self.tell_to_hide(shared, name, generation);
                    return Ok(());
                }
            }
        }
        // One thing at a time: whatever else is open gives way.
        shared.panels.close(shared, None, None);
        shared.previews.close(shared);
        for other in NAMES.into_iter().filter(|o| *o != name) {
            self.close(shared, other);
        }

        let (create, loaded) = {
            let mut all = lock(&self.all);
            let generation = self.next_generation();
            let overlay = all.entry(name.to_owned()).or_default();
            overlay.open(generation);
            overlay.on = on;
            let create = overlay.window == 0 && !overlay.creating;
            overlay.creating |= create;
            (create, overlay.loaded)
        };
        if loaded {
            self.begin(shared, name);
        } else if create {
            // Creating a window waits on the main thread, which may be the thread we are on.
            let made_by = shared.clone();
            let label = name.to_owned();
            let spawned = thread::Builder::new().name("wowos-overlay-make".into()).spawn(move || {
                let (shared, name) = (made_by, label);
                crate::wait_until_gone(&shared.app, &name);
                let made = crate::create_surface(&shared.app, &name, true);
                let mut all = lock(&shared.overlays.all);
                let generation = shared.overlays.next_generation();
                let overlay = all.entry(name.clone()).or_default();
                overlay.creating = false;
                match made {
                    Ok(window) => {
                        overlay.window = window;
                        // If it is never shown, it is still given up in time.
                        overlay.hidden_at.get_or_insert_with(Instant::now);
                    }
                    Err(error) => {
                        overlay.abandon(generation);
                        log::error!("cannot create {name}: {error}");
                    }
                }
            });
            if let Err(error) = spawned {
                // Out of threads. The window cannot be made here instead: that waits on the main thread,
                // which may be this one. So it is not opened this time, and the next asking tries again.
                log::error!("cannot create {name}: the thread that makes it could not be started ({error})");
                let mut all = lock(&self.all);
                let generation = self.next_generation();
                if let Some(overlay) = all.get_mut(name) {
                    overlay.abandon(generation);
                }
            }
        }
        Ok(())
    }

    /// Whether an overlay is on screen, or about to be.
    pub fn is_shown(&self, name: &str) -> bool {
        lock(&self.all).get(name).is_some_and(|overlay| overlay.wanted)
    }

    /// Does `work`, which must be short, if the overlay is on screen or about to be. It cannot be dismissed in the middle of that, so
    /// what its end does always comes after what is done here.
    pub fn while_shown(&self, name: &str, work: impl FnOnce()) {
        let all = lock(&self.all);
        if all.get(name).is_some_and(|overlay| overlay.wanted) {
            work();
        }
    }

    /// Whether an overlay is on screen, or about to be, on the display with this id.
    pub fn is_shown_on(&self, shared: &Shared, name: &str, display: &str) -> bool {
        let on = lock(&self.all).get(name).filter(|overlay| overlay.wanted).map(|overlay| overlay.on.clone());
        on.is_some_and(|on| shared.screen_named(on.as_deref()).is_some_and(|screen| screen.display.id == display))
    }

    /// The native window of an overlay, if it has been made.
    pub fn window(&self, name: &str) -> Option<HWND> {
        lock(&self.all).get(name).map(|o| o.window).filter(|w| *w != 0).map(util::hwnd)
    }

    /// The page has loaded. If it was asked for meanwhile, it opens now.
    pub fn loaded(&self, shared: &Arc<Shared>, name: &str) {
        if name == "settings" {
            return;
        }
        let wanted = {
            let mut all = lock(&self.all);
            let overlay = all.entry(name.to_owned()).or_default();
            overlay.loaded = true;
            overlay.wanted
        };
        if wanted {
            self.begin(shared, name);
        }
    }

    /// Places the hidden window and asks the page to draw.
    fn begin(&self, shared: &Arc<Shared>, name: &str) {
        // The page can load before the thread that made the window has noted it down.
        let (window, on) = lock(&self.all).get(name).map_or((0, None), |o| (o.window, o.on.clone()));
        let Some(display) = shared.screen_named(on.as_deref()).map(|screen| screen.display) else { return };
        let window = if window != 0 {
            util::hwnd(window)
        } else {
            let Some(found) = shared.app.get_webview_window(name).and_then(|w| w.hwnd().ok()) else { return };
            found
        };
        let settings = shared.settings();
        let bar_bottom = lock(&shared.screens).bar_bottom(&display.id);
        let rect = rect_for(name, &display, &settings.search, bar_bottom);
        surface::place(window, rect);
        engine::set_scale(&shared.app, name, display.scale);
        // What is shown keeps the pane it was opened with: it is worked out once, and the picture is cut for it.
        let pane = pane_of(name, shared.pane(), &settings.app_grid);
        let backdrop = held_as(name, &settings.app_grid).and_then(|held| shared.glass.backdrop_on(name, display.bounds, rect, pane, held));
        let mut show = show_of(pane, backdrop);
        if name == overview::LABEL {
            show["overview"] = shared.overview.begin(shared, window, rect, &display);
        }
        if above_the_dock(name) {
            show["dock"] = json!(dock_strip(&lock(&shared.screens), &display, rect));
        }
        if name == "grid" {
            show["at"] = json!(lock(&shared.grid_at).clone());
        }
        if name == "search" {
            show["used"] = json!(shared.used.shown(settings.search.learn));
        }
        shared.engine_visible(name, true);
        let _ = shared.app.emit_to(name, "surface://show", show);
        // Taken back (or dismissed) between the check that sent us here and the lines above: the
        // page has been told to draw and the engine to show it, so they are told the opposite.
        let (wanted, generation) = lock(&self.all).get(name).map_or((false, 0), |o| (o.wanted, o.generation));
        if !wanted {
            self.repairs.begin_hides.fetch_add(1, Ordering::Relaxed);
            log::debug!("{name}: taken back while it was being placed; put away again");
            self.tell_to_hide(shared, name, generation);
        }
    }

    /// Tells the page to stop drawing and the engine to stop showing it, and hides a window that is on
    /// screen all the same. For an overlay that was told to appear and then did not: nothing else would,
    /// until its window is given up minutes later. Harmless for one that has no window yet. No lock may be
    /// held.
    ///
    /// `generation` is the record's number at the putting away this is the tail of. All of it is one step
    /// on the main thread, which first looks at the record again and does nothing if it has changed since:
    /// everything that opens an overlay runs on that thread, so nothing can come in between. From any
    /// other thread the calls to the page and the engine alone are only posted to the main thread's queue
    /// (they do not wait), and would be applied after whatever the main thread does at once in the
    /// meantime, such as showing a new opening, and so undo it; and a window looked at and hidden from there
    /// could by then be the new opening's. Run on the main thread, the step runs at once. If the queue is
    /// gone, because the program is closing, nothing is done and nothing is waited for.
    fn tell_to_hide(&self, shared: &Arc<Shared>, name: &str, generation: u64) {
        let (core, label) = (shared.clone(), name.to_owned());
        let posted = shared.app.run_on_main_thread(move || {
            if !core.overlays.still_put_away(&label, generation) {
                log::debug!("{label}: asked for again before it was told to hide; left alone");
                return;
            }
            let window = core.overlays.window(&label).map_or(0, util::hwnd_id);
            if is_stray(window, surface::is_visible) {
                core.overlays.repairs.stray_hides.fetch_add(1, Ordering::Relaxed);
                log::debug!("{label}: on screen without being shown; put away");
                surface::hide(util::hwnd(window));
            }
            if label == overview::LABEL {
                core.overview.end();
            }
            let _ = core.app.emit_to(label.as_str(), "surface://hide", ());
            core.engine_visible(&label, false);
        });
        if posted.is_err() {
            log::debug!("{name}: the main thread takes no more work; not told to hide");
        }
    }

    /// A number for an opening or a putting away that no other has had, and that is larger than every
    /// earlier one.
    fn next_generation(&self) -> u64 {
        self.clock.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
    }

    /// Whether the overlay is still dismissed from the putting away at `generation` (see `tell_to_hide`).
    fn still_put_away(&self, name: &str, generation: u64) -> bool {
        lock(&self.all).get(name).is_some_and(|overlay| overlay.is_put_away_at(generation))
    }

    /// How often each repair of a race was needed: taken back before it appeared, shown and then
    /// found dismissed, found on screen without being shown, put away at the end of `begin`.
    pub fn repair_counts(&self) -> (u64, u64, u64, u64) {
        let r = &self.repairs;
        (
            r.take_backs.load(Ordering::Relaxed),
            r.late_hides.load(Ordering::Relaxed),
            r.stray_hides.load(Ordering::Relaxed),
            r.begin_hides.load(Ordering::Relaxed),
        )
    }

    /// The page has drawn itself: show the window and give it the keyboard.
    pub fn ready(&self, shared: &Arc<Shared>, name: &str) {
        if name == "settings" {
            if let Some(window) = shared.app.get_webview_window("settings") {
                match welcome::entrance(shared) {
                    Entrance::Asked => {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                    // Not by way of the toolkit. Its `show` takes the keyboard where Windows lets it, which on some computers is always; its
                    // `set_focus` takes it even where Windows does not, by pressing and letting go of the Alt key first, and that key would
                    // reach whatever the person is typing in.
                    Entrance::Quiet => {
                        if let Ok(native) = window.hwnd() {
                            surface::show_quietly(native);
                        }
                    }
                    Entrance::NotNow => {
                        let _ = window.close();
                    }
                }
            }
            return;
        }
        let window = {
            let mut all = lock(&self.all);
            let Some(overlay) = all.get_mut(name).filter(|o| o.wanted) else {
                return;
            };
            if overlay.window == 0 {
                let Some(found) = shared.app.get_webview_window(name).and_then(|w| w.hwnd().ok()) else { return };
                overlay.window = util::hwnd_id(found);
            }
            if !overlay.shown {
                // SAFETY: plain query.
                let front = util::hwnd_id(unsafe { GetForegroundWindow() });
                // It can be this one, from the last time, while it still fades: then there is nothing to hand back.
                overlay.previous = if front == overlay.window { 0 } else { front };
                overlay.shown = true;
            }
            util::hwnd(overlay.window)
        };
        // It may still be fading from the last time, with clicks going through it.
        surface::set_click_through(window, false);
        surface::show(window, takes_keyboard());
        // A dismissal can come in between deciding to show and showing (the Search key pressed
        // twice, a click on the dock), and would have found nothing to hide. The lock is not held
        // across the show: its focus messages come back through `lost_focus` and `dismiss`.
        let (shown, wanted) = lock(&self.all).get(name).map_or((false, false), |o| (o.shown, o.wanted));
        match late(shown, wanted) {
            Late::Stay => {}
            kept => {
                self.repairs.late_hides.fetch_add(1, Ordering::Relaxed);
                log::debug!("{name}: dismissed while it was being shown; put away again");
                surface::hide(window);
                if kept == Late::HideWindowAndEngine {
                    shared.engine_visible(name, false);
                }
                return;
            }
        }
        if name == overview::LABEL {
            shared.overview.shown(shared);
        }
        self.finish_show(shared, name, window);
    }

    /// What an opening ends with, once its window is shown: the keyboard, if the window does not have
    /// it yet, and the dock back in front of an overlay that leaves it in view. The show itself is done by the
    /// caller, because `ready` looks at the record between the show and this.
    fn finish_show(&self, shared: &Arc<Shared>, name: &str, window: HWND) {
        if takes_keyboard() && !surface::is_foreground(window) && !control::activate(window) {
            // Windows refused every way of giving it the keyboard. The overlay stays up without it; the log
            // is where to find out why no key reaches it.
            log::debug!("{name}: could not take the keyboard");
        }
        if keeps_dock(name, shared.app_grid().dock)
            && let Some(dock) = shared.windows.dock.get()
        {
            surface::raise(dock);
        }
    }

    /// Dismisses an overlay because the person leaves it. Each takes a moment for that: the windows in the view of all windows glide
    /// back first, and the others fade.
    pub fn leave(&self, shared: &Arc<Shared>, name: &str, how: Leave) {
        if name != overview::LABEL {
            self.dismiss(shared, name, how == Leave::Back, Going::Fading);
        } else if !shared.overview.leave(shared, how) {
            self.dismiss(shared, name, how == Leave::Back, Going::AtOnce);
        }
    }

    /// The same for whichever are open, because the person has turned to something else: the keyboard is left for that.
    pub fn leave_all(&self, shared: &Arc<Shared>) {
        for name in NAMES {
            self.leave(shared, name, Leave::Elsewhere);
        }
    }

    /// Dismisses an overlay at once and hands the keyboard back to whoever had it.
    pub fn close(&self, shared: &Arc<Shared>, name: &str) {
        self.dismiss(shared, name, true, Going::AtOnce);
    }

    pub(crate) fn dismiss(&self, shared: &Arc<Shared>, name: &str, hand_back: bool, going: Going) {
        let fades = going == Going::Fading && goodbye::wanted(shared);
        let (found, was_going) = {
            let mut all = lock(&self.all);
            let Some(overlay) = all.get_mut(name) else { return };
            let was_going = overlay.going;
            // The number is taken under the lock, with the change to the record that it stands for.
            let found = overlay.dismiss(Instant::now(), self.next_generation());
            if found.was_shown {
                overlay.going = fades;
            }
            (found, was_going)
        };
        // What it shows of a file goes with it, and the words of the pictures that Search asked for.
        shared.quick.close_listed(shared, name);
        if name == "search" {
            shared.pictures.forget();
        }
        // Everything below runs with no lock held: hiding waits on the main thread (unless this is it),
        // whose focus messages come back here.
        if !found.was_shown {
            // Never on screen as far as the record goes. If it was being opened, its page was told to
            // draw and the engine to show it: undo both. And a window that is on screen all the same
            // (a show that raced with a dismissal) has nothing else that would put it away. It is only
            // looked at here: the step on the main thread looks again, and is the one that hides it.
            if is_left_over(&found, was_going, surface::is_visible) {
                self.tell_to_hide(shared, name, found.generation);
            }
            return;
        }
        let window = util::hwnd(found.window);
        let had_keyboard = surface::is_foreground(window);
        if fades {
            self.fade(shared, name, found.generation);
            // Not if it has been asked for again since, as below.
            if hand_back && had_keyboard && found.previous != 0 && self.still_put_away(name, found.generation) {
                control::activate(util::hwnd(found.previous));
            }
            return;
        }
        surface::hide(window);
        // Hiding waited on the main thread: look at the record again before undoing anything more.
        let (shown, wanted) = lock(&self.all).get(name).map_or((false, false), |o| (o.shown, o.wanted));
        match after_hide(shown, wanted) {
            Tail::Finish => {}
            Tail::Reshow => {
                log::debug!("{name}: opened again while it was being put away; shown again");
                self.reshow(shared, name, window, &found);
                return;
            }
            Tail::Leave => {
                log::debug!("{name}: opened again while it was being put away; left to the new opening");
                return;
            }
        }
        self.tell_to_hide(shared, name, found.generation);
        // The keyboard goes back only if nothing has asked for the overlay since: a new opening has the
        // keyboard now, and this would take it away.
        if hand_back && had_keyboard && found.previous != 0 && self.still_put_away(name, found.generation) {
            control::activate(util::hwnd(found.previous));
        }
    }

    /// Has the page fade an overlay that was put away at `generation`, and hides its window when it has (`goodbye.rs`). Both are steps on the main
    /// thread, where overlays are opened, and do nothing if it has been asked for again by then.
    fn fade(&self, shared: &Arc<Shared>, name: &str, generation: u64) {
        let label = name.to_owned();
        on_main(shared, move |core| {
            if let Some(window) = core.overlays.window(&label).filter(|_| core.overlays.still_put_away(&label, generation)) {
                surface::set_click_through(window, true);
                let _ = core.app.emit_to(label.as_str(), "surface://leave", ());
            }
        });
        let label = name.to_owned();
        goodbye::after(shared, move |core| {
            // The lock goes before the window does: hiding it has messages come back that ask for the record.
            let ends = lock(&core.overlays.all).get_mut(&label).is_some_and(|overlay| overlay.end_goodbye(generation));
            if let Some(window) = core.overlays.window(&label).filter(|_| ends) {
                surface::hide(window);
                surface::set_click_through(window, false);
                let _ = core.app.emit_to(label.as_str(), "surface://hide", ());
                core.engine_visible(&label, false);
            }
        });
    }

    /// A dismissal hid the window and then found that the overlay had been asked for again and shown
    /// meanwhile: the window it hid is that opening's, and goes back as `ready` would have left it,
    /// with the keyboard, the window to hand the keyboard back to, and the dock above the grid.
    fn reshow(&self, shared: &Arc<Shared>, name: &str, window: HWND, found: &Dismissed) {
        surface::show(window, takes_keyboard());
        if let Some(overlay) = lock(&self.all).get_mut(name) {
            overlay.previous = previous_to_keep(overlay.previous, found.window, found.previous);
        }
        self.finish_show(shared, name, window);
    }

    /// An overlay stopped being the active window: the person went elsewhere.
    pub fn lost_focus(&self, shared: &Arc<Shared>, name: &str) {
        // Said only for an overlay that was on screen: hiding one takes the keyboard from it too.
        if lock(&self.all).get(name).is_some_and(|overlay| overlay.shown) {
            log::debug!("{name}: another window took the keyboard; closing");
        }
        // Whatever took the keyboard keeps it.
        self.leave(shared, name, Leave::Elsewhere);
    }

    /// Gives up the windows of overlays that have been closed for a while. Called now and then.
    pub fn retire(&self, shared: &Arc<Shared>) {
        let keep = keep_hidden();
        let idle: Vec<String> = {
            let mut all = lock(&self.all);
            let idle: Vec<String> = all
                .iter()
                .filter(|(_, o)| o.window != 0 && !o.shown && !o.wanted && o.hidden_at.is_some_and(|at| at.elapsed() >= keep))
                .map(|(name, _)| name.clone())
                .collect();
            for name in &idle {
                // Forgotten here first, so that asking for it again makes a new window.
                all.remove(name);
            }
            idle
        };
        for name in idle {
            if let Some(window) = shared.app.get_webview_window(&name) {
                log::debug!("{name}: closed for a while, giving up its window");
                let _ = window.destroy();
            }
        }
    }

    /// Dismisses whichever overlays are open at once, and leaves the keyboard where it is.
    pub fn close_all(&self, shared: &Arc<Shared>) {
        for name in NAMES {
            self.dismiss(shared, name, false, Going::AtOnce);
        }
    }
}

/// The place in Settings that a word asks for, as it goes into the address of the page and into the event: a page id or the name of a
/// setting, which hold letters, digits and dots, and no more than that of anything else.
fn section_word(section: &str) -> String {
    section.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.').take(SECTION_LENGTH).collect()
}

/// Settings is an ordinary window, made when first asked for and thrown away when closed.
/// `section` is the page, or the name of the setting, to open it at; the interface opens General for a word it does not know. `on` is the display it is asked for
/// on, by its id. One that is open already stays where the person has put it.
pub fn open_settings(shared: &Arc<Shared>, section: &str, on: Option<&str>) {
    welcome::asked_for();
    shared.overlays.leave_all(shared);
    shared.panels.close(shared, None, None);
    shared.previews.close(shared);
    let section = section_word(section);
    if let Some(window) = shared.app.get_webview_window("settings") {
        let _ = window.emit_to("settings", "settings://section", &section);
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let app = shared.app.clone();
    // Where it will open: the usual size, or less on a small display.
    let display = shared.screen_named(on).map(|screen| screen.display);
    let (width, height) = display.as_ref().map_or(SETTINGS_SIZE, |d| settings_size(d.work.width(), d.work.height(), d.scale));
    // The toolkit counts in pixels that know nothing of the Text size set in Windows, which its page is enlarged by.
    let text = display.as_ref().map_or(1.0, |d| d.text);
    let spawned = thread::Builder::new().name("wowos-settings-make".into()).spawn(move || {
        let page = format!("index.html?surface=settings&section={section}");
        // The one window of the program that is an ordinary one: the person can make it larger,
        // maximise it, and zoom its page with the keys (Ctrl and plus, minus, 0, or the wheel). Nothing
        // else gets the zoom keys: the other surfaces are sized in physical pixels (see `create_surface`).
        let made = engine::given(WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App(page.into())))
            .title("WowOS Settings")
            .inner_size(width * text, height * text)
            .min_inner_size(SETTINGS_MIN.0 * text, SETTINGS_MIN.1 * text)
            .resizable(true)
            .maximizable(true)
            .zoom_hotkeys_enabled(true)
            .center()
            // Shown by `ready`, once the page has drawn, so there is no white flash.
            .visible(false)
            // As for the other surfaces (see `create_surface`): nothing can be dropped here.
            .disable_drag_drop_handler()
            .drag_and_drop(false)
            .build();
        match made {
            Ok(window) => {
                // Settings is a web view like the others: a failure of the engine is noticed here too.
                engine::watch(&window);
                // The toolkit has centred it on the main display.
                if let Some(display) = display.filter(|display| !display.primary)
                    && let Ok(native) = window.hwnd()
                {
                    surface::centre(native, display.work);
                }
            }
            Err(error) => log::error!("cannot create settings: {error}"),
        }
    });
    if let Err(error) = spawned {
        // Out of threads. The window cannot be made here instead: that waits on the main thread, which
        // may be this one. Nothing else is waiting for it, and the next asking tries again.
        log::error!("cannot create settings: the thread that makes it could not be started ({error})");
    }
}

#[cfg(test)]
mod tests {
    use wowos_shell::model::{DockPosition, Settings};

    use super::*;
    use crate::screens::pretend;

    fn display(scale: f64) -> Display {
        Display {
            id: "test".into(),
            primary: true,
            scale,
            text: 1.0,
            bounds: PxRect::new(0, 0, 1920, 1200),
            work: PxRect::new(0, 0, 1920, 1140),
            handle: 0,
        }
    }

    #[test]
    fn search_is_centred_and_a_fifth_of_the_way_down() {
        let rect = rect_for("search", &display(1.25), &SearchSettings::default(), Some(35));
        assert_eq!(rect.width(), 920);
        assert_eq!(rect.height(), 720);
        assert_eq!(rect.left, (1920 - 920) / 2);
        // The box itself, inside the room left for its shadow, starts 19 percent down.
        assert_eq!(rect.top + 35, 228);
    }

    #[test]
    fn search_is_as_big_and_as_high_as_the_person_asked() {
        use wowos_shell::model::{SearchLook, SearchPlace, SearchSize};
        let usual = rect_for("search", &display(1.25), &SearchSettings::default(), Some(35));
        let ask = |edit: &dyn Fn(&mut SearchSettings), bar_bottom| {
            let mut search = SearchSettings::default();
            edit(&mut search);
            rect_for("search", &display(1.25), &search, bar_bottom)
        };
        // Larger, with the preview beside the list and more rows: wider and taller, in the middle of the same line.
        let large = ask(&|s| s.size = SearchSize::Large, Some(35));
        assert!(large.width() > usual.width() && large.height() > usual.height());
        assert!((large.left + large.right - usual.left - usual.right).abs() <= 1, "still centred, to a pixel");
        assert!(ask(&|s| s.look = SearchLook::Preview, Some(35)).width() > usual.width());
        assert!(ask(&|s| s.rows = 12, Some(35)).height() > usual.height() && ask(&|s| s.rows = 6, Some(35)).height() < usual.height());
        // Under the bar, a fifth of the way down, or in the middle; and under no bar where the display has none.
        let [bar, high, middle] = [SearchPlace::Bar, SearchPlace::High, SearchPlace::Middle].map(|place| ask(&|s| s.place = place, Some(35)));
        assert!(bar.top < high.top && high.top < middle.top, "{} {} {}", bar.top, high.top, middle.top);
        assert!(ask(&|s| s.place = SearchPlace::Bar, None).top <= bar.top);
        assert_eq!(high, usual, "a fifth of the way down is what it always was");
    }

    #[test]
    fn the_app_grid_is_cut_for_its_darkness_and_not_at_all_on_a_plain_background() {
        use wowos_shell::model::GridDarkness;
        let mut grid = AppGridSettings::default();
        assert_eq!(held_as("grid", &grid), Some(Surface::Grid(GridDarkness::Usual)));
        grid.darkness = GridDarkness::Less;
        assert_eq!(held_as("grid", &grid), Some(Surface::Grid(GridDarkness::Less)));
        grid.background = GridBackground::Plain;
        assert_eq!(held_as("grid", &grid), None, "no picture is cut for a plain one");
        // What is not the App Grid is held as it was, whatever the App Grid is set to.
        for name in ["search", overview::LABEL] {
            assert_eq!(held_as(name, &grid), Some(Surface::Panel), "{name}");
        }
    }

    #[test]
    fn the_app_grid_leaves_the_dock_in_view_when_it_is_asked_to_and_all_windows_always_does() {
        assert!(keeps_dock("grid", true) && !keeps_dock("grid", false));
        assert!(keeps_dock(overview::LABEL, true) && keeps_dock(overview::LABEL, false));
        assert!(!keeps_dock("search", true) && !keeps_dock("search", false));
    }

    #[test]
    fn search_stays_on_its_display() {
        // Beside the main one, and small for its scale.
        let mut small = display(2.0);
        small.bounds = PxRect::new(1920, 0, 3286, 768);
        assert_eq!(rect_for("search", &small, &SearchSettings::default(), Some(small.bounds.top + 28)), PxRect::new(1920, 146 - 56, 3286, 768));
        // Upright: there is room above and below it, and none at the sides.
        small.bounds = PxRect::new(-1080, -300, 0, 1620);
        let rect = rect_for("search", &small, &SearchSettings::default(), Some(small.bounds.top + 28));
        assert_eq!((rect.left, rect.right, rect.top, rect.height()), (-1080, 0, -300 + 365 - 56, 1152));
    }

    #[test]
    fn the_grid_and_the_view_of_all_windows_stop_a_pixel_short_of_the_display_edges() {
        for name in ["grid", overview::LABEL] {
            assert_eq!(rect_for(name, &display(1.0), &SearchSettings::default(), Some(28)), PxRect::new(1, 1, 1919, 1199));
            assert!(is_overlay(name) && keeps_dock(name, true));
        }
        assert!(is_overlay("search") && !keeps_dock("search", true) && !keeps_dock("search", false) && !is_overlay("settings"));
    }

    #[test]
    fn the_grid_is_told_where_the_dock_is_on_its_display() {
        // The dock is on the first of two, on top of a taskbar of 60 pixels.
        let mut settings = Settings::default();
        let sizes = [(1920, 1200, 1.25), (2560, 1440, 1.0)];
        let screens = |settings: &Settings| Screens::new(pretend(&sizes), settings, None, |on| PxRect { bottom: on.bounds.bottom - 60, ..on.bounds });
        let strip = |settings: &Settings, index: usize| {
            let screens = screens(settings);
            let display = &screens.all()[index].display;
            // In the display's own pixels again.
            let window = rect_for("grid", display, &SearchSettings::default(), None);
            dock_strip(&screens, display, window).map(|r| [r.x, r.y, r.width, r.height].map(|v| (v * display.scale).round() as i32))
        };
        // The window begins a pixel inside the display.
        assert_eq!(strip(&settings, 0), Some([-1, 1140 - 94 - 1, 1920, 94]));
        assert_eq!(strip(&settings, 1), None);
        settings.dock.position = DockPosition::Right;
        assert_eq!(strip(&settings, 0), Some([1920 - 94 - 1, 35 - 1, 94, 1140 - 35]));
    }

    #[test]
    fn search_is_told_where_the_dock_is_too_so_that_its_list_ends_above_it() {
        let screens = Screens::new(pretend(&[(1280, 800, 1.0)]), &Settings::default(), None, |on| on.bounds);
        let display = &screens.all()[0].display;
        let large = SearchSettings { size: wowos_shell::model::SearchSize::Large, place: wowos_shell::model::SearchPlace::Middle, ..SearchSettings::default() };
        let window = rect_for("search", display, &large, Some(28));
        // In the page's own pixels: the strip is as wide as the display, so it begins left of the window, and its top is inside the window.
        let strip = dock_strip(&screens, display, window).unwrap();
        assert!(strip.x < 0.0 && strip.width > f64::from(window.width()), "{strip:?}");
        assert!(strip.y > 0.0 && strip.y < f64::from(window.height()), "{strip:?} in {window:?}");
        for (name, told) in [("search", true), ("grid", true), (overview::LABEL, false)] {
            assert_eq!(above_the_dock(name), told, "{name}");
        }
    }

    #[test]
    fn the_end_of_a_dismissal_leaves_alone_an_opening_that_came_in_meanwhile() {
        // Nothing asked for it since: the dismissal is finished as it was meant to be.
        assert_eq!(after_hide(false, false), Tail::Finish);
        // Asked for again, page not drawn yet: that opening does the rest, and the page and the engine
        // are not told to stop by the old dismissal.
        assert_eq!(after_hide(false, true), Tail::Leave);
        // Asked for again and shown already: the window the old dismissal hid is the new one's.
        assert_eq!(after_hide(true, true), Tail::Reshow);
        assert_eq!(after_hide(true, false), Tail::Reshow, "a record that says shown is believed");
    }

    fn opening() -> Overlay {
        Overlay { window: 7, loaded: true, wanted: true, ..Default::default() }
    }

    #[test]
    fn a_second_asking_takes_back_an_opening_that_has_not_appeared() {
        let now = Instant::now();
        let mut overlay = opening();
        assert!(overlay.take_back(now, 2));
        assert!(!overlay.wanted && !overlay.shown);
        // The window is given up in time like any other that was put away.
        assert_eq!(overlay.hidden_at, Some(now));
        // Nothing left to take back the second time.
        assert!(!overlay.take_back(now, 3));
    }

    #[test]
    fn nothing_is_taken_back_that_is_on_screen_or_was_never_asked_for() {
        let mut shown = Overlay { wanted: true, shown: true, ..opening() };
        assert!(!shown.take_back(Instant::now(), 2));
        assert!(shown.wanted && shown.shown, "a shown overlay is closed by `close`, not taken back");
        let mut idle = Overlay::default();
        assert!(!idle.take_back(Instant::now(), 2));
        assert_eq!(idle.hidden_at, None);
        assert_eq!((shown.generation, idle.generation), (0, 0), "nothing was put away, so the record is where it was");
    }

    #[test]
    fn a_dismissal_says_what_it_found() {
        let now = Instant::now();
        let mut on_screen = Overlay { shown: true, previous: 42, generation: 1, ..opening() };
        assert_eq!(on_screen.dismiss(now, 5), Dismissed { was_shown: true, was_wanted: true, window: 7, previous: 42, generation: 5 });
        assert!(!on_screen.wanted && !on_screen.shown);
        assert_eq!((on_screen.previous, on_screen.hidden_at), (0, Some(now)));

        // Asked for, not yet shown: the page was told to draw, so the dismissal has something to undo.
        let mut coming = opening();
        assert_eq!(coming.dismiss(now, 6), Dismissed { was_shown: false, was_wanted: true, window: 7, previous: 0, generation: 6 });
        assert_eq!(coming.hidden_at, Some(now));

        // Already away: nothing found, and the time it was put away is not pushed forward.
        let earlier = now - Duration::from_secs(5);
        let mut away = Overlay { window: 7, hidden_at: Some(earlier), generation: 3, ..Default::default() };
        assert_eq!(away.dismiss(now, 7), Dismissed { was_shown: false, was_wanted: false, window: 7, previous: 0, generation: 3 });
        assert_eq!(away.hidden_at, Some(earlier));
    }

    #[test]
    fn a_keyboard_to_hand_back_is_only_given_by_an_overlay_that_was_shown() {
        let mut coming = Overlay { previous: 99, ..opening() };
        assert_eq!(coming.dismiss(Instant::now(), 2).previous, 0);
        assert_eq!(coming.previous, 99, "not taken: it was never given");
    }

    // The generation: a putting away that is finished later does nothing if something newer came in ------

    #[test]
    fn every_opening_and_every_putting_away_takes_a_new_number() {
        let now = Instant::now();
        let mut overlay = Overlay::default();
        overlay.open(1);
        assert_eq!(overlay.generation, 1);
        // An opening taken back is a putting away.
        assert!(overlay.take_back(now, 2));
        assert_eq!(overlay.generation, 2);
        overlay.open(3);
        // So is a dismissal of one that is wanted, and one that is shown.
        assert_eq!(overlay.dismiss(now, 4).generation, 4);
        overlay.open(5);
        overlay.shown = true;
        assert_eq!(overlay.dismiss(now, 6).generation, 6);
        // One that finds nothing to put away is none, and leaves the number alone.
        assert_eq!(overlay.dismiss(now, 7).generation, 6);
        assert_eq!(overlay.generation, 6);
    }

    #[test]
    fn a_putting_away_is_still_current_until_something_asks_for_the_overlay_again() {
        let now = Instant::now();
        let mut overlay = opening();
        let found = overlay.dismiss(now, 4);
        assert!(overlay.is_put_away_at(found.generation));
        assert!(!overlay.is_put_away_at(3), "a tail made for an older putting away");
        assert!(!overlay.is_put_away_at(5), "or one that has not happened");
        overlay.open(5);
        assert!(!overlay.is_put_away_at(found.generation), "asked for again: the old tail is out of date");
        // Shown without the number having moved (which `ready` does) is not a putting away either.
        let mut shown = Overlay { generation: 4, shown: true, ..Default::default() };
        assert!(!shown.is_put_away_at(4));
        shown.shown = false;
        assert!(shown.is_put_away_at(4));
    }

    #[test]
    fn a_dismissal_that_finds_nothing_does_not_make_the_tail_of_an_earlier_one_out_of_date() {
        let now = Instant::now();
        let mut overlay = opening();
        let first = overlay.dismiss(now, 4);
        // The person's click elsewhere and a menu command both dismiss again, a moment later.
        let second = overlay.dismiss(now, 5);
        assert!(!second.was_wanted && !second.was_shown);
        assert_eq!(second.generation, first.generation, "the stray window case tells the page for the same putting away");
        assert!(overlay.is_put_away_at(first.generation), "the first putting away's tail still applies");
    }

    #[test]
    fn a_goodbye_ends_with_the_window_hidden_unless_the_overlay_was_asked_for_again() {
        let now = Instant::now();
        let mut overlay = Overlay { shown: true, ..opening() };
        let first = overlay.dismiss(now, 4);
        overlay.going = true;
        assert!(!overlay.end_goodbye(3), "the end of an older one");
        // The person's click elsewhere dismisses it a second time: it is on its way, and its window is no stray one.
        let second = overlay.dismiss(now, 5);
        assert!(!is_left_over(&second, overlay.going, |_| panic!("its window is not even looked at")));
        assert!(overlay.end_goodbye(first.generation), "the first putting away is still the one that counts");
        assert!(!overlay.end_goodbye(first.generation), "and it ends once");
        // Without a goodbye going on, a window that is on screen all the same is put away.
        assert!(is_left_over(&second, overlay.going, |_| true) && !is_left_over(&second, overlay.going, |_| false));

        // Asked for again while it fades: the window is the new opening's, whether it has been shown yet or not.
        overlay.open(6);
        overlay.shown = true;
        let found = overlay.dismiss(now, 7);
        overlay.going = true;
        overlay.open(8);
        assert!(!overlay.going && !overlay.end_goodbye(found.generation));
        // And taken back before it appeared: that has a window to hide, which was fading, and a page to tell.
        assert!(is_left_over(&overlay.dismiss(now, 9), overlay.going, |_| false));
    }

    #[test]
    fn a_window_that_could_not_be_made_is_no_longer_asked_for() {
        let mut overlay = Overlay { creating: true, ..opening() };
        overlay.abandon(8);
        assert!(!overlay.creating && !overlay.wanted);
        assert_eq!(overlay.generation, 8);
        // Not asked for any more: nothing was put away, so the number stays.
        let mut idle = Overlay { creating: true, generation: 3, ..Default::default() };
        idle.abandon(9);
        assert!(!idle.creating);
        assert_eq!(idle.generation, 3);
    }

    #[test]
    fn numbers_are_never_given_twice() {
        let overlays = Overlays::default();
        let numbers: Vec<u64> = (0..5).map(|_| overlays.next_generation()).collect();
        assert_eq!(numbers, [1, 2, 3, 4, 5]);
    }

    /// The bad order of two threads: a worker dismisses an overlay that was asked for and whose page was
    /// told to draw, and before the worker's tail (tell the page and the engine to hide) is run on the main
    /// thread, the main thread asks for the overlay again. The tail, which does nothing for the new
    /// opening, is what is tested.
    #[test]
    fn a_putting_away_tail_that_runs_after_a_newer_opening_does_nothing() {
        let overlays = Overlays::default();
        let now = Instant::now();
        let opened = overlays.next_generation();
        lock(&overlays.all).entry("search".into()).or_default().open(opened);

        let away = overlays.next_generation();
        let found = lock(&overlays.all).get_mut("search").map(|o| o.dismiss(now, away)).unwrap();
        assert!(found.was_wanted);
        // The tail made for that putting away is current while nothing else has happened.
        assert!(overlays.still_put_away("search", found.generation));

        // The main thread opens it again, before the tail has been run.
        let reopened = overlays.next_generation();
        lock(&overlays.all).get_mut("search").map(|o| o.open(reopened)).unwrap();
        assert!(!overlays.still_put_away("search", found.generation), "the page is not told to hide the new opening");

        // And the other way round: put away again, the new tail is the current one.
        let again = overlays.next_generation();
        let found_again = lock(&overlays.all).get_mut("search").map(|o| o.dismiss(now, again)).unwrap();
        assert!(overlays.still_put_away("search", found_again.generation));
        assert!(!overlays.still_put_away("search", found.generation), "and the first one stays out of date");
    }

    #[test]
    fn an_overlay_without_a_record_is_not_put_away() {
        let overlays = Overlays::default();
        assert!(!overlays.still_put_away("grid", 0));
        assert!(!overlays.still_put_away("grid", 1));
    }

    #[test]
    fn the_keyboard_goes_back_to_the_window_that_had_it_before_the_overlay() {
        // The opening that came in meanwhile recorded the overlay itself (or nothing): the real one goes back.
        assert_eq!(previous_to_keep(0, 7, 42), 42);
        assert_eq!(previous_to_keep(7, 7, 42), 42);
        // A window that the record holds already is a better answer than the old one.
        assert_eq!(previous_to_keep(55, 7, 42), 55);
        // Nothing to put back: the record stays as it is.
        assert_eq!(previous_to_keep(7, 7, 0), 7);
        assert_eq!(previous_to_keep(0, 7, 0), 0);
    }

    #[test]
    fn a_window_shown_after_a_dismissal_is_put_away() {
        assert_eq!(late(true, true), Late::Stay);
        assert_eq!(late(true, false), Late::Stay, "a dismissal that came after the check is its own business");
        assert_eq!(late(false, false), Late::HideWindowAndEngine);
        // Asked for again since: the new opening has the engine.
        assert_eq!(late(false, true), Late::HideWindow);
    }

    #[test]
    fn a_stray_window_is_one_on_screen_that_the_record_says_is_not() {
        assert!(is_stray(7, |window| {
            assert_eq!(util::hwnd_id(window), 7);
            true
        }));
        assert!(!is_stray(7, |_| false));
        // An overlay that has no window yet: there is nothing to hide, and nothing is asked.
        assert!(!is_stray(0, |_| unreachable!("asked about no window")));
    }

    #[test]
    fn settings_is_880_by_620_and_its_least_is_the_share_of_it_that_480_by_360_was_of_820_by_580() {
        assert_eq!(SETTINGS_SIZE, (880.0, 620.0));
        assert!((SETTINGS_MIN.0 / SETTINGS_SIZE.0 - 480.0 / 820.0).abs() < 0.002);
        assert!((SETTINGS_MIN.1 / SETTINGS_SIZE.1 - 360.0 / 580.0).abs() < 0.002);
    }

    #[test]
    fn what_opens_with_the_defaults_says_what_it_said_before_and_the_kind_and_the_strength_beside_it() {
        let backdrop = Some("http://glass.localhost/search?rev=4".to_owned());
        let shown = show_of(pane_of("search", Pane::default(), &AppGridSettings::default()), backdrop.clone());
        assert_eq!(shown, json!({ "scheme": "dark", "material": "liquid", "step": "standard", "backdrop": "http://glass.localhost/search?rev=4" }));
        assert_eq!(show_of(Pane::default(), None)["backdrop"], Value::Null, "the key is there, and null is solid");
        let rest = Pane { scheme: Scheme::Light, material: Material::Liquid, step: GlassStep::Dense };
        assert_eq!(pane_of("search", rest, &AppGridSettings::default()), rest, "Search has the pane of everything that opens");
    }

    #[test]
    fn the_app_grid_and_the_view_of_all_windows_stay_dark_frosted_and_standard_whatever_the_pane_says() {
        let kept = Pane { scheme: Scheme::Dark, material: Material::Frosted, step: GlassStep::Standard };
        for material in [Material::Liquid, Material::Frosted] {
            for scheme in [Scheme::Light, Scheme::Dark] {
                // Clear and thin would hold them under a limit that they never had: they do not reach them. Nor does any other strength.
                for step in [GlassStep::Clear, GlassStep::Thin, GlassStep::Standard, GlassStep::Dense] {
                    let rest = Pane { scheme, material, step };
                    let grid = AppGridSettings::default();
                    assert_eq!((pane_of("grid", rest, &grid), pane_of(overview::LABEL, rest, &grid)), (kept, kept), "{rest:?}");
                }
                // They are solid when the glass is.
                let solid = Pane { scheme, material, step: GlassStep::Solid };
                let flat = Pane { step: GlassStep::Solid, ..kept };
                let grid = AppGridSettings::default();
                assert_eq!((pane_of("grid", solid, &grid), pane_of(overview::LABEL, solid, &grid)), (flat, flat));
            }
        }
    }

    #[test]
    fn the_app_grid_in_a_window_has_the_glass_of_a_panel_but_always_dark_and_solid_when_the_glass_is() {
        let window = AppGridSettings { frame: GridFrame::Window, ..AppGridSettings::default() };
        for material in [Material::Liquid, Material::Frosted] {
            for step in [GlassStep::Clear, GlassStep::Thin, GlassStep::Standard, GlassStep::Dense] {
                let rest = Pane { scheme: Scheme::Light, material, step };
                assert_eq!(pane_of("grid", rest, &window), Pane { scheme: Scheme::Dark, ..rest }, "{rest:?}");
            }
            let solid = Pane { scheme: Scheme::Light, material, step: GlassStep::Solid };
            assert_eq!(pane_of("grid", solid, &window), Pane { scheme: Scheme::Dark, material: Material::Frosted, step: GlassStep::Solid });
            // The view of all windows is not a sheet in a window, whatever the App Grid is.
            let rest = Pane { scheme: Scheme::Dark, material, step: GlassStep::Thin };
            assert_eq!(pane_of(overview::LABEL, rest, &window), Pane { scheme: Scheme::Dark, material: Material::Frosted, step: GlassStep::Standard });
        }
        assert_eq!(held_as("grid", &window), Some(Surface::Panel), "its picture is held as a panel's is");
        let plain = AppGridSettings { background: GridBackground::Plain, ..window };
        assert_eq!(held_as("grid", &plain), None, "a plain background has no picture, in a window as well");
    }

    #[test]
    fn a_place_in_settings_keeps_letters_digits_and_dots_and_no_more() {
        assert_eq!(section_word("wallpaper"), "wallpaper");
        assert_eq!(section_word("dock.magnifyScale"), "dock.magnifyScale");
        assert_eq!(section_word("hub.look2"), "hub.look2");
        // Nothing that could carry more into an address, an event or a path.
        assert_eq!(section_word("general&surface=bar#x"), "generalsurfacebarx");
        assert_eq!(section_word("../../a b/c\\d%20"), "....abcd20");
        assert_eq!(section_word(""), "");
        assert_eq!(section_word("ü-_ é"), "");
        assert_eq!(section_word(&"a".repeat(500)).len(), SECTION_LENGTH);
    }

    #[test]
    fn settings_opens_at_its_usual_size_where_it_fits() {
        assert_eq!(settings_size(1920, 1140, 1.0), SETTINGS_SIZE);
        assert_eq!(settings_size(1920, 1140, 1.25), SETTINGS_SIZE);
    }

    #[test]
    fn settings_shrinks_on_a_small_display_but_not_below_its_least() {
        // 1366 by 728 at 150 percent is 911 by 485 CSS pixels, less the margin.
        let (w, h) = settings_size(1366, 728, 1.5);
        assert!((w - (1366.0 / 1.5 - SETTINGS_MARGIN)).abs() < 1e-9 && (h - (728.0 / 1.5 - SETTINGS_MARGIN)).abs() < 1e-9);
        // At 175 percent the height would be 376, which is less than the least, and is the least.
        assert_eq!(settings_size(1366, 728, 1.75).1, SETTINGS_MIN.1);
        assert_eq!(settings_size(400, 300, 2.0), SETTINGS_MIN);
    }

    #[test]
    fn settings_size_survives_numbers_that_are_not_sensible() {
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(settings_size(1920, 1140, scale), SETTINGS_SIZE, "scale {scale}");
        }
        assert_eq!(settings_size(-5, i32::MIN, 1.0), SETTINGS_MIN);
        assert_eq!(settings_size(i32::MAX, i32::MAX, 1.0), SETTINGS_SIZE);
    }
}
