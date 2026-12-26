//! Menus and drop-down panels. One window draws all of them; this decides where it goes, shows
//! and hides it, and tells whoever opened a panel how it ended.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use wowos_shell::PxRect;
use wowos_shell::displays::Display;
use wowos_shell::layout::{css_len, px};
use wowos_shell::model::{DockPosition, Pane, Rect};
use wowos_shell::place::{Align, Box2, EDGE, GAP_ABOVE, GAP_BELOW, Side, place_panel};
use wowos_shell::status::Command;
use wowos_shell::{control, surface, util};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::Emitter;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::commands;
use crate::engine;
use crate::goodbye;
use crate::overlays::{Tail, after_hide, previous_to_keep, takes_keyboard};
use crate::previews::on_main;
use crate::quick;
use crate::screens::seat_of;
use crate::store::{Shared, lock};

/// Where a panel should appear, relative to the thing that opened it.
#[derive(Clone, Debug, Deserialize)]
pub struct Anchor {
    /// The opener's rectangle inside its own window, CSS pixels.
    pub rect: Rect,
    pub side: AnchorSide,
    pub align: AnchorAlign,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AnchorSide {
    Below,
    Above,
    Left,
    Right,
}

impl AnchorSide {
    /// The side of an icon of the dock where what belongs to it opens: away from the edge that the dock is on.
    pub fn of_dock(position: DockPosition) -> AnchorSide {
        match position {
            DockPosition::Bottom => AnchorSide::Above,
            DockPosition::Left => AnchorSide::Right,
            DockPosition::Right => AnchorSide::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AnchorAlign {
    Start,
    Center,
    End,
}

#[derive(Clone, Serialize)]
struct Show<'a> {
    token: u32,
    request: &'a Value,
    /// The pane the panel was opened with, flat: `scheme`, `material` and `step`.
    #[serde(flatten)]
    pane: Pane,
    side: AnchorSide,
    align: AnchorAlign,
    /// How high the part of the display is that a menu may use, CSS pixels. Not known before the first look.
    room: Option<f64>,
    /// How high a panel can be without covering what opened it, CSS pixels.
    clear: Option<f64>,
}

/// The kind of the Control Hub among the panels.
pub const HUB: &str = "hub";

/// What a panel is asked to be, from what was asked for. Empty when that says nothing about it.
pub fn kind_of(request: &Value) -> &str {
    request.get("kind").and_then(Value::as_str).unwrap_or_default()
}

/// The two pages of the Control Hub that have a tab each while the person has the day in it (`hub.today`): the controls and the day. The words are
/// the pages' own (`PanelPage` in `types.ts`).
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Page {
    Main,
    Today,
}

/// What `panel_ready` answers.
#[derive(Serialize)]
pub struct Placement {
    pub backdrop: Option<String>,
}

struct Open {
    token: u32,
    /// Label of the window that asked for the panel.
    from: String,
    /// The menu bar that stands in front of the panel's window ([`bar_in_front`]).
    bar: Option<isize>,
    /// The opener on screen, physical pixels.
    opener: PxRect,
    /// The display the opener is on, and the panel with it.
    display: Option<Display>,
    /// The part of that display the panel may use.
    area: PxRect,
    side: AnchorSide,
    align: AnchorAlign,
    /// What the panel was asked to draw. Kept so that the show can be sent again to a page that
    /// was not listening when it was first asked for.
    request: Value,
    /// What the glass is as it was when the panel was asked for. A change of the theme or of the glass while it is open does not touch it:
    /// every show of it, also one that is sent again, and every cut of the picture behind it are for this pane.
    pane: Pane,
    shown: bool,
    /// The window that had the keyboard before the panel took it, to hand it back.
    previous: isize,
}

impl Open {
    /// What the panel page is told to draw, with the pane it was opened with.
    fn show(&self) -> Value {
        let room = self.display.as_ref().map(|display| f64::from(display.work.height()) / display.scale);
        let clear = self.display.as_ref().map(|display| clear_height(self.opener, self.side, self.area, display.scale));
        let (request, side, align) = (&self.request, self.side, self.align);
        serde_json::to_value(Show { token: self.token, request, pane: self.pane, side, align, room, clear }).unwrap_or_default()
    }
}

/// The open panel, and whether the panel's page is listening for it, kept together under one lock.
/// A show sent before the page has registered its listeners is lost (the toolkit sends an event
/// only to listeners that already exist), so the show is sent when both are true, and whichever of
/// the two comes second is the one that sends it. With the flag outside the lock, each side could
/// read the other's old value and neither send.
#[derive(Default)]
struct Slot {
    open: Option<Open>,
    listening: bool,
}

impl Slot {
    /// Makes `open` the open panel. Gives back the one it replaced, and whether the page is to be told
    /// now: it is, if it listens. If not, `listen` sends it when the page does. A panel that was
    /// already on screen stays the window's and keeps the keyboard it was to hand back.
    fn put(&mut self, mut open: Open) -> (Option<Open>, bool) {
        let old = self.open.take();
        if let Some(old) = &old {
            open.previous = old.previous;
            open.shown = old.shown;
        }
        self.open = Some(open);
        (old, self.listening)
    }

    /// The page says it is listening. Gives back the panel it has not been told about, if any: one
    /// that is already on screen was drawn by a page that is still there, so it is not sent again.
    fn listen(&mut self) -> Option<&Open> {
        self.listening = true;
        self.open.as_ref().filter(|open| !open.shown)
    }

    /// The page has drawn the panel with this token and measured `width` by `height` CSS pixels: where it goes, and the pane its picture is
    /// cut for, which is the one it was opened with. None when it is not the open panel, or has no display. `foreground` is asked, once, for the
    /// window that has the keyboard, which the panel is to hand back; it is left alone when the panel is already up. 0 is no window: what the
    /// close of the panel before it has noted stays (see `Slot::hand_back`).
    fn measure(&mut self, token: u32, (width, height): (f64, f64), foreground: impl FnOnce() -> isize) -> Option<Measured> {
        let open = self.open.as_mut().filter(|open| open.token == token)?;
        let display = open.display.clone()?;
        // The page measured these.
        let size = panel_size(width, height, display.scale, open.area);
        let content = place(open.opener, open.side, open.align, size, open.area, display.scale);
        let first_time = !open.shown;
        if first_time {
            match foreground() {
                0 => {}
                front => open.previous = front,
            }
            open.shown = true;
        }
        Some(Measured { display, content, first_time, pane: open.pane, bar: open.bar })
    }

    /// The window that asked for the panel with this token. None when it is not the open panel.
    fn opener_of(&self, token: u32) -> Option<&str> {
        self.open.as_ref().filter(|open| open.token == token).map(|open| open.from.as_str())
    }

    /// A panel that had the keyboard has been closed, and `previous` had it before: the window to give it to now. None when another panel has been
    /// asked for since. That one has the keyboard, or is about to, and notes whom to hand it back to (`ours` is the window of all panels).
    fn hand_back(&mut self, ours: isize, previous: isize) -> Option<isize> {
        match &mut self.open {
            Some(now) => {
                now.previous = previous_to_keep(now.previous, ours, previous);
                None
            }
            None => Some(previous).filter(|window| *window != 0),
        }
    }

    /// The page is gone (its engine failed and it is being reloaded): what is sent to it now is lost.
    fn page_lost(&mut self) {
        self.listening = false;
    }

    /// What the end of a close does once the window has been hidden, from what is open by then.
    fn after_hide(&self) -> Tail {
        after_hide(self.open.as_ref().is_some_and(|open| open.shown), self.open.is_some())
    }
}

/// Where an open panel goes, from what its page measured.
struct Measured {
    display: Display,
    /// The panel without the room for its shadow, physical pixels.
    content: PxRect,
    first_time: bool,
    /// The pane the panel was opened with.
    pane: Pane,
    /// The menu bar that stands in front of its window.
    bar: Option<isize>,
}

#[derive(Default)]
pub struct Panels {
    slot: Mutex<Slot>,
    last_token: AtomicU32,
    /// How often a show was kept back because the page was not listening, and how often one was
    /// sent when the page said it was. For the report.
    held_back: AtomicU64,
    resent: AtomicU64,
}

/// The most a length from a page may be, in CSS pixels, either way. No display is wider.
const PAGE_LIMIT: f64 = 32768.0;
/// The most room for a shadow a page may ask for, CSS pixels.
const PAD_LIMIT: f64 = 128.0;

/// A rectangle from a left and top corner and a size, with sums that cannot overflow.
fn sized(left: i32, top: i32, width: i32, height: i32) -> PxRect {
    PxRect::new(left, top, left.saturating_add(width), top.saturating_add(height))
}

/// `rect` grown by `by` on every side, with sums that cannot overflow.
pub(crate) fn grown(rect: PxRect, by: i32) -> PxRect {
    PxRect::new(rect.left.saturating_sub(by), rect.top.saturating_sub(by), rect.right.saturating_add(by), rect.bottom.saturating_add(by))
}

/// The opener's rectangle on screen, physical pixels, from the one the page measured inside its own
/// window (`rect`, CSS pixels) and where that window is. The page is not trusted: numbers that are
/// not numbers are 0, the rest are held to a bound, and a size is never negative.
pub(crate) fn opener_rect(origin: PxRect, rect: &Rect, scale: f64) -> PxRect {
    let place = |css: f64| px(css_len(css, PAGE_LIMIT), scale);
    let length = |css: f64| px(css_len(css, PAGE_LIMIT).max(0.0), scale);
    sized(
        origin.left.saturating_add(place(rect.x)),
        origin.top.saturating_add(place(rect.y)),
        length(rect.width),
        length(rect.height),
    )
}

/// The size the page measured for the panel, in physical pixels, held to the part of the display the panel
/// may use (a taller menu scrolls, which `Menu.svelte` does for itself) and to at least one pixel.
pub(crate) fn panel_size(width: f64, height: f64, scale: f64, area: PxRect) -> (i32, i32) {
    let fit = |css: f64, room: i32| px(css_len(css, PAGE_LIMIT), scale).clamp(1, room.max(1));
    (fit(width, area.width()), fit(height, area.height()))
}

/// How high a panel can be, CSS pixels, before it covers what opened it or does not fit into `area` any more.
fn clear_height(opener: PxRect, side: AnchorSide, area: PxRect, scale: f64) -> f64 {
    let css = |pixels: i32| f64::from(pixels) / scale;
    let height = match side {
        AnchorSide::Above => css(opener.top.saturating_sub(area.top)) - GAP_ABOVE - EDGE,
        AnchorSide::Below => css(area.bottom.saturating_sub(opener.bottom)) - GAP_BELOW - EDGE,
        AnchorSide::Left | AnchorSide::Right => css(area.height()) - 2.0 * EDGE,
    };
    height.max(0.0)
}

/// The room around the panel for its shadow, physical pixels: what the page asked for, but not
/// negative and not more than a shadow needs.
pub(crate) fn shadow_room(pad: f64, scale: f64) -> i32 {
    px(css_len(pad, PAD_LIMIT).max(0.0), scale)
}

impl Panels {
    /// Whether a panel is open, whoever asked for it.
    pub fn is_open(&self) -> bool {
        lock(&self.slot).open.is_some()
    }

    /// Whether a panel asked for by the surface with this label is open.
    pub fn is_open_from(&self, label: &str) -> bool {
        lock(&self.slot).open.as_ref().is_some_and(|open| open.from == label)
    }

    /// Does `work`, which must be short, if the open panel is of this kind. The panel cannot be closed in the middle of it, so
    /// what its end does ([`closed`]) always comes after what is done here.
    pub fn while_open(&self, kind: &str, work: impl FnOnce()) {
        let slot = lock(&self.slot);
        if slot.open.as_ref().is_some_and(|open| kind_of(&open.request) == kind) {
            work();
        }
    }

    /// The panel's page is listening: it has registered both its listeners. Sends the show it may
    /// have missed. A page that is reloaded says this again.
    pub fn loaded(&self, shared: &Shared) {
        let pending = lock(&self.slot).listen().map(Open::show);
        // Sent after the lock is let go: an emit may call back into the program.
        if let Some(show) = pending {
            self.resent.fetch_add(1, Ordering::Relaxed);
            log::debug!("panel: its page is listening; sending it the panel it missed");
            let _ = shared.app.emit_to("panel", "panel://show", show);
        }
    }

    /// The panel's page is gone, being reloaded: nothing sent to it until it says it is back is heard.
    pub fn page_lost(&self) {
        lock(&self.slot).page_lost();
    }

    /// Whether the page is listening, how often a show was kept back for want of that, and how often
    /// a kept show was sent. For the report.
    pub fn counts(&self) -> (bool, u64, u64) {
        (lock(&self.slot).listening, self.held_back.load(Ordering::Relaxed), self.resent.load(Ordering::Relaxed))
    }
}

/// The window that is to stand in front of the panel's: the menu bar that asked for the panel, on whichever display, when the panel hangs under it.
/// The panel's window is larger than the panel, by the room for its shadow, so it lies over most of that bar; and a window takes the pointer where it
/// draws nothing as well. In front of the bar it would keep from it a press on the title whose menu is open, which closes the menu, and the pointer on
/// the title beside it, which opens that one. Nothing else that asks for a panel is put in front of it: Settings would cover the panel that lies on it.
fn bar_in_front(from: &str, asker: isize, side: AnchorSide) -> Option<isize> {
    (side == AnchorSide::Below && seat_of(from).is_some()).then_some(asker)
}

/// Showing the panel's window and giving it the keyboard brings it in front of all others, so the bar comes in front of it again after that. It does not
/// become the active window by it: the panel keeps the keyboard, and does not take this for a click somewhere else. Nothing moves the panel's window to
/// the front after this while it is up. It is the active one, which a click in it leaves where it is, and it is placed anew behind the bar.
fn bar_to_front(bar: Option<isize>) {
    if let Some(bar) = bar {
        surface::raise(util::hwnd(bar));
    }
}

/// Gives the panel's window the keyboard, if it does not have it yet.
fn take_keyboard(panel: HWND) {
    if takes_keyboard() && !surface::is_foreground(panel) && !control::activate(panel) {
        // Windows refused every way of giving it the keyboard. The panel stays up without it; the log is
        // where to find out why no key reaches it.
        log::debug!("panel: could not take the keyboard");
    }
}

/// Tells the panel's page to stop drawing and the engine to stop showing it, as one step on the main
/// thread that does nothing if a panel is open again by then. Panels are opened on that thread and closed on
/// any: from another one both calls would only be posted, and a panel opened in the meantime would
/// be told to draw first and to stop after it, and never appear. No lock may be held.
fn tell_to_hide(shared: &Shared) {
    let app = shared.app.clone();
    let posted = shared.app.run_on_main_thread(move || {
        let Some(core) = crate::core(&app) else { return };
        if lock(&core.panels.slot).open.is_some() {
            log::debug!("panel: another one was asked for before its page was told to hide; left alone");
            return;
        }
        let _ = core.app.emit_to("panel", "panel://hide", ());
        core.engine_visible("panel", false);
    });
    if posted.is_err() {
        log::debug!("panel: the main thread takes no more work; its page was not told to hide");
    }
}

fn closed(shared: &Shared, open: &Open, value: Option<&str>) {
    // The list of files that a panel shows goes with it.
    if let Some(set) = open.request.get("set").and_then(Value::as_u64) {
        shared.newest.forget(set);
    }
    // So do the reading of the apps that have sound and that of the processor and the memory, which only the hub shows.
    if kind_of(&open.request) == HUB {
        commands::status(shared, Command::WatchSound(false));
        commands::status(shared, Command::WatchLoad(false));
    }
    let _ = shared.app.emit_to(open.from.as_str(), "panel://closed", json!({ "token": open.token, "value": value }));
}

/// Where the panel's contents go on screen, inside `area`: physical pixels.
pub(crate) fn place(opener: PxRect, side: AnchorSide, align: AnchorAlign, size: (i32, i32), area: PxRect, scale: f64) -> PxRect {
    let as_box = |r: PxRect| Box2 { x: r.left.into(), y: r.top.into(), width: r.width().into(), height: r.height().into() };
    let placed = place_panel(
        as_box(opener),
        match side {
            AnchorSide::Below => Side::Below,
            AnchorSide::Above => Side::Above,
            AnchorSide::Left => Side::Left,
            AnchorSide::Right => Side::Right,
        },
        match align {
            AnchorAlign::Start => Align::Start,
            AnchorAlign::Center => Align::Center,
            AnchorAlign::End => Align::End,
        },
        size.0.into(),
        size.1.into(),
        as_box(area),
        scale,
    );
    sized(placed.x as i32, placed.y as i32, size.0, size.1)
}

impl Panels {
    /// Starts showing a panel: the panel window is asked to draw it, and answers with its size. If the
    /// panel's page is not listening yet, the show is kept and sent when it is (see [`Panels::loaded`]).
    pub fn open(&self, shared: &Shared, from: &str, from_window: HWND, request: Value, anchor: Anchor) -> u32 {
        let screen = shared.screen_of(from_window);
        // What hangs under the menu bar has all of the display, and what opens from the dock has the part that is the dock's.
        let area = screen.as_ref().map(|screen| if anchor.side == AnchorSide::Below { screen.display.bounds } else { screen.layout.room });
        let display = screen.map(|screen| screen.display);
        let scale = display.as_ref().map_or(1.0, |display| display.scale);
        let opener = opener_rect(surface::bounds(from_window), &anchor.rect, scale);
        let token = self.last_token.fetch_add(1, Ordering::Relaxed) + 1;

        let bar = bar_in_front(from, util::hwnd_id(from_window), anchor.side);
        let (from, side, align) = (from.to_owned(), anchor.side, anchor.align);
        let area = area.unwrap_or_default();
        let open = Open { token, from, bar, opener, display, area, side, align, request, pane: shared.pane(), shown: false, previous: 0 };
        let show = open.show();
        // The request is stored and the page's listening read in one step: either the page is
        // listening and is told below, or it is not and is told when it says it is.
        let (old, send) = lock(&self.slot).put(open);
        if let Some(old) = old {
            shared.quick.close_listed(shared, quick::PANEL);
            // The window stays up and is reused, so the keyboard does not bounce between apps.
            closed(shared, &old, None);
        }

        // Before the page is told: it measures what it draws.
        engine::set_scale(&shared.app, "panel", scale);
        shared.engine_visible("panel", true);
        if send {
            let _ = shared.app.emit_to("panel", "panel://show", show);
        } else {
            self.held_back.fetch_add(1, Ordering::Relaxed);
            log::debug!("panel: its page is not listening yet; the panel is kept for when it is");
        }
        token
    }

    /// The panel has drawn itself and measured `width` by `height` CSS pixels. Places and shows
    /// the window, which is larger than the panel by `pad` on every side to leave room for its shadow.
    pub fn ready(&self, shared: &Shared, token: u32, width: f64, height: f64, pad: f64) -> Placement {
        let Some(panel) = shared.windows.panel.get() else {
            return Placement { backdrop: None };
        };
        let foreground = || {
            // SAFETY: plain query.
            let front = util::hwnd_id(unsafe { GetForegroundWindow() });
            // It can be this one, while the panel before fades.
            if front == util::hwnd_id(panel) { 0 } else { front }
        };
        let Some(Measured { display, content, first_time, pane, bar }) = lock(&self.slot).measure(token, (width, height), foreground) else {
            return Placement { backdrop: None };
        };
        let window = grown(content, shadow_room(pad, display.scale));
        match bar {
            // In front of all go the bar and, right behind it, the panel: one that is up already does not come before the bar when its window
            // becomes larger, or when a menu takes the place of another.
            Some(bar) => {
                surface::raise(util::hwnd(bar));
                surface::place_behind(panel, window, util::hwnd(bar));
            }
            None => surface::place(panel, window),
        }
        if first_time || !surface::is_visible(panel) {
            // The panel before may still be fading, with clicks going through it.
            surface::set_click_through(panel, false);
            surface::show(panel, takes_keyboard());
        }
        // A close can come in between deciding to show and showing, and would have found a window
        // that was not up yet to hide. The lock is not held across the show: its focus messages come
        // back through `lost_focus`. (A panel asked for since has its own `ready` to come.)
        if !lock(&self.slot).open.as_ref().is_some_and(|o| o.token == token) {
            log::debug!("panel: closed while it was being shown; put away again");
            surface::hide(panel);
            return Placement { backdrop: None };
        }
        take_keyboard(panel);
        bar_to_front(bar);
        Placement { backdrop: shared.glass.backdrop("panel", display.bounds, content, pane) }
    }

    /// The Control Hub shows its other page, turned by a tab in it. Whoever opened it is told, as the menu bar lights the button of the page that
    /// shows. A panel that is not the open one any more has nobody to tell.
    pub fn turned(&self, shared: &Shared, token: u32, page: Page) {
        let from = lock(&self.slot).opener_of(token).map(str::to_owned);
        // Sent after the lock is let go: an emit may call back into the program.
        if let Some(from) = from {
            let _ = shared.app.emit_to(from.as_str(), "panel://page", json!({ "token": token, "page": page }));
        }
    }

    /// Ends the open panel. With `token`, only if that is the one open. `value` is what was picked.
    pub fn close(&self, shared: &Shared, token: Option<u32>, value: Option<&str>) {
        let Some(open) = ({
            let mut slot = lock(&self.slot);
            match (&slot.open, token) {
                (Some(o), Some(t)) if o.token != t => None,
                _ => slot.open.take(),
            }
        }) else {
            return;
        };
        // What it shows of a file goes with it.
        shared.quick.close_listed(shared, quick::PANEL);
        if let Some(panel) = shared.windows.panel.get() {
            if open.shown && goodbye::wanted(shared) {
                self.fade(shared, panel, &open);
            } else {
                self.put_away(shared, panel, &open);
            }
        }
        closed(shared, &open, value);
    }

    /// Hides the window of a panel that has just been closed.
    fn put_away(&self, shared: &Shared, panel: HWND, open: &Open) {
        let had_keyboard = surface::is_foreground(panel);
        surface::hide(panel);
        // Unless this is the main thread, the hiding waited for it, and another panel can have been
        // asked for there in the meantime: the window is that one's now.
        let tail = lock(&self.slot).after_hide();
        match tail {
            Tail::Finish => {
                tell_to_hide(shared);
                // The keyboard goes back only if nothing has been opened since: it has it now.
                if had_keyboard && open.previous != 0 && lock(&self.slot).open.is_none() {
                    control::activate(util::hwnd(open.previous));
                }
            }
            Tail::Reshow => {
                log::debug!("panel: another one was shown while it was being put away; shown again");
                surface::show(panel, takes_keyboard());
                if let Some(now) = lock(&self.slot).open.as_mut() {
                    now.previous = previous_to_keep(now.previous, util::hwnd_id(panel), open.previous);
                }
                take_keyboard(panel);
                let bar = lock(&self.slot).open.as_ref().and_then(|open| open.bar);
                bar_to_front(bar);
            }
            Tail::Leave => log::debug!("panel: another one was asked for while it was being put away; left to it"),
        }
    }

    /// Has the page fade a panel that has just been closed, and hides the window when it has (`goodbye.rs`). Both are steps on the main thread, where
    /// panels are opened, and do nothing if another one has been asked for by then: the window is that one's.
    fn fade(&self, shared: &Shared, panel: HWND, open: &Open) {
        let had_keyboard = surface::is_foreground(panel);
        let token = open.token;
        on_main(shared, move |core| {
            if let Some(panel) = core.windows.panel.get().filter(|_| core.panels.is_last(token)) {
                surface::set_click_through(panel, true);
                let _ = core.app.emit_to("panel", "panel://leave", token);
            }
        });
        if had_keyboard {
            let to = lock(&self.slot).hand_back(util::hwnd_id(panel), open.previous);
            if let Some(window) = to {
                control::activate(util::hwnd(window));
            }
        }
        goodbye::after(shared, move |core| {
            if let Some(panel) = core.windows.panel.get().filter(|_| core.panels.is_last(token)) {
                surface::hide(panel);
                surface::set_click_through(panel, false);
                let _ = core.app.emit_to("panel", "panel://hide", ());
                core.engine_visible("panel", false);
            }
        });
    }

    /// Whether no other panel has been asked for since the one with this token.
    fn is_last(&self, token: u32) -> bool {
        self.last_token.load(Ordering::Relaxed) == token
    }

    /// The panel window stopped being the active window: the person clicked somewhere else.
    pub fn lost_focus(&self, shared: &Shared) {
        let showing = lock(&self.slot).open.as_ref().is_some_and(|o| o.shown);
        if showing {
            log::debug!("panel: another window took the keyboard; closing");
            // Whatever took the keyboard keeps it.
            if let Some(open) = lock(&self.slot).open.as_mut() {
                open.previous = 0;
            }
            self.close(shared, None, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use wowos_shell::model::{GlassStep, Material, Panes, Scheme, Settings, TextColour};

    use super::*;

    const DISPLAY: PxRect = PxRect { left: 0, top: 0, right: 1920, bottom: 1200 };

    #[test]
    fn a_menu_hangs_under_its_title_at_display_scale() {
        // A title 60 by 35 physical pixels in the bar, at 125 percent.
        let title = PxRect::from_size(100, 0, 60, 35);
        let menu = place(title, AnchorSide::Below, AnchorAlign::Start, (250, 300), DISPLAY, 1.25);
        // Five CSS pixels below the bar is 6.25 physical ones.
        assert_eq!((menu.left, menu.top, menu.width(), menu.height()), (100, 41, 250, 300));
    }

    #[test]
    fn a_dock_menu_sits_above_its_icon_and_stays_on_screen() {
        let icon = PxRect::from_size(1890, 1100, 60, 60);
        let menu = place(icon, AnchorSide::Above, AnchorAlign::Center, (250, 300), DISPLAY, 1.25);
        assert_eq!(menu.bottom, 1100 - 15);
        assert!(menu.right <= 1920 - 7);
    }

    #[test]
    fn a_menu_of_a_dock_at_the_side_opens_beside_it_and_not_over_the_menu_bar() {
        // The first icon of a long dock, 48 CSS pixels large, and the part of the display between the menu bar and the taskbar.
        let area = PxRect { top: 35, bottom: 1140, ..DISPLAY };
        let side = AnchorSide::of_dock(DockPosition::Left);
        let menu = place(PxRect::from_size(15, 60, 60, 60), side, AnchorAlign::Center, (250, 300), area, 1.25);
        assert_eq!((menu.left, menu.top), (75 + 15, 35 + 8));
        let side = AnchorSide::of_dock(DockPosition::Right);
        let menu = place(PxRect::from_size(1845, 1060, 60, 60), side, AnchorAlign::Center, (250, 300), area, 1.25);
        assert_eq!((menu.right, menu.bottom), (1845 - 15, 1140 - 7));
        assert_eq!(AnchorSide::of_dock(DockPosition::Bottom), AnchorSide::Above);
    }

    #[test]
    fn a_panel_is_told_how_high_it_can_be_without_covering_its_icon() {
        let area = PxRect { top: 35, bottom: 1140, ..DISPLAY };
        // An icon 1000 pixels down, at 125 percent: 965 pixels under the menu bar, less the space to the icon and to the bar.
        let icon = PxRect::from_size(900, 1000, 60, 60);
        assert_eq!(clear_height(icon, AnchorSide::Above, area, 1.25), 965.0 / 1.25 - 12.0 - 6.0);
        let panel = place(icon, AnchorSide::Above, AnchorAlign::Center, (500, 942), area, 1.25);
        assert_eq!((panel.top, panel.bottom), (43, 985), "a panel of that height fits exactly");
        // Beside its icon it has the whole height, and under a title what is below that.
        assert_eq!(clear_height(icon, AnchorSide::Right, area, 1.25), 1105.0 / 1.25 - 12.0);
        assert_eq!(clear_height(PxRect::from_size(100, 0, 60, 35), AnchorSide::Below, DISPLAY, 1.0), 1165.0 - 5.0 - 6.0);
        // An icon that is higher up than the part for panels leaves nothing, and not less than that.
        assert_eq!(clear_height(PxRect::from_size(0, 0, 10, 10), AnchorSide::Above, area, 1.0), 0.0);
    }

    // The show and the page that listens ----------------------------------------------------------------

    fn open_for(token: u32) -> Open {
        Open {
            token,
            from: "bar".into(),
            bar: Some(1),
            opener: PxRect::from_size(100, 0, 60, 35),
            display: crate::screens::pretend(&[(1920, 1200, 1.25)]).pop(),
            area: DISPLAY,
            side: AnchorSide::Below,
            align: AnchorAlign::Start,
            request: json!({ "kind": "menu", "n": token }),
            pane: Pane::default(),
            shown: false,
            previous: 0,
        }
    }

    #[test]
    fn a_panel_asked_for_while_the_page_listens_is_sent_at_once() {
        let mut slot = Slot::default();
        assert!(slot.listen().is_none(), "nothing open yet");
        let (old, send) = slot.put(open_for(1));
        assert!(old.is_none() && send);
        // The page reports in again before it has drawn the panel (it was reloaded): it is sent the panel
        // again, and a page that already has that token ignores the second one.
        assert_eq!(slot.listen().map(|o| o.token), Some(1));
    }

    #[test]
    fn a_panel_asked_for_before_the_page_listens_is_kept_and_sent_when_it_does() {
        let mut slot = Slot::default();
        let (_, send) = slot.put(open_for(1));
        assert!(!send, "the page is not listening: not sent now");
        let pending = slot.listen().expect("kept for the page");
        assert_eq!(pending.token, 1);
        // From now on the page listens, and a later panel is sent at once.
        let (old, send) = slot.put(open_for(2));
        assert_eq!(old.map(|o| o.token), Some(1));
        assert!(send);
    }

    #[test]
    fn whichever_comes_second_sends_so_the_show_is_never_lost() {
        // Open first, then the page listens: `put` does not send, `listen` does. One send.
        let mut a = Slot::default();
        let from_put = a.put(open_for(1)).1;
        let from_listen = a.listen().is_some();
        assert_eq!((from_put, from_listen), (false, true));
        // The page listens first, then the open: `listen` has nothing to send, `put` does. One send.
        let mut b = Slot::default();
        let from_listen = b.listen().is_some();
        let from_put = b.put(open_for(1)).1;
        assert_eq!((from_listen, from_put), (false, true));
    }

    #[test]
    fn a_panel_already_on_screen_is_not_sent_again_to_a_page_that_reports_in() {
        let mut slot = Slot::default();
        slot.listen();
        slot.put(open_for(1));
        slot.open.as_mut().unwrap().shown = true;
        assert!(slot.listen().is_none());
    }

    #[test]
    fn a_page_that_is_lost_must_say_it_is_back_before_it_is_sent_anything() {
        let mut slot = Slot::default();
        slot.listen();
        slot.page_lost();
        let (_, send) = slot.put(open_for(5));
        assert!(!send, "its listeners went with the page");
        assert_eq!(slot.listen().map(|o| o.token), Some(5), "the reloaded page is sent the panel that was asked for meanwhile");
        assert!(slot.put(open_for(6)).1);
    }

    #[test]
    fn a_replaced_panel_keeps_the_window_and_the_keyboard_to_hand_back() {
        let mut slot = Slot::default();
        slot.listen();
        let mut first = open_for(1);
        first.shown = true;
        first.previous = 77;
        slot.put(first);
        let (old, _) = slot.put(open_for(2));
        assert_eq!(old.map(|o| (o.token, o.shown, o.previous)), Some((1, true, 77)));
        let now = slot.open.as_ref().unwrap();
        assert_eq!((now.token, now.shown, now.previous), (2, true, 77));
        assert!(slot.listen().is_none(), "the window is already up; the page redraws on the show it was sent");
    }

    #[test]
    fn a_close_leaves_the_window_to_a_panel_that_was_asked_for_while_it_hid_it() {
        let mut slot = Slot::default();
        slot.listen();
        let mut first = open_for(1);
        first.shown = true;
        slot.put(first);
        // A worker takes the panel out and hides the window. Nothing else was asked for: the page is told.
        assert_eq!(slot.open.take().map(|o| o.token), Some(1));
        assert_eq!(slot.after_hide(), Tail::Finish);
        // Another was asked for meanwhile, and has not been drawn: its own `ready` shows the window.
        slot.put(open_for(2));
        assert_eq!(slot.after_hide(), Tail::Leave);
        // Or it is up already, in the window that was just hidden: the window goes back.
        slot.open.as_mut().unwrap().shown = true;
        assert_eq!(slot.after_hide(), Tail::Reshow);
    }

    #[test]
    fn the_keyboard_goes_back_where_it_was_or_the_next_panel_notes_where() {
        const OURS: isize = 9;
        let mut slot = Slot::default();
        slot.listen();
        // Closed, and nothing asked for since: the window that had the keyboard before gets it.
        assert_eq!(slot.hand_back(OURS, 77), Some(77));
        assert_eq!(slot.hand_back(OURS, 0), None, "none had it");
        // Another panel is asked for before the keyboard has gone back, and drawn while the first one fades: the window in front is the
        // panels' own then, which `ready` passes on as none.
        slot.put(open_for(2));
        assert_eq!(slot.hand_back(OURS, 77), None, "the new panel is about to take the keyboard");
        assert!(slot.measure(2, (250.0, 300.0), || 0).unwrap().first_time);
        assert_eq!(slot.open.as_ref().unwrap().previous, 77, "it hands back to the window that the first one took it from");
        // The other order: drawn first, and then the end of the close comes.
        slot.open = Some(open_for(3));
        assert!(slot.measure(3, (250.0, 300.0), || OURS).unwrap().first_time);
        assert_eq!(slot.hand_back(OURS, 77), None);
        assert_eq!(slot.open.as_ref().unwrap().previous, 77);
        // One that found another program in front hands back to that.
        slot.open = Some(open_for(4));
        slot.measure(4, (250.0, 300.0), || 55).unwrap();
        slot.hand_back(OURS, 77);
        assert_eq!(slot.open.as_ref().unwrap().previous, 55);
    }

    #[test]
    fn a_panel_that_fades_is_left_alone_when_another_one_was_asked_for() {
        let panels = Panels::default();
        panels.last_token.store(4, Ordering::Relaxed);
        assert!(panels.is_last(4));
        panels.last_token.store(5, Ordering::Relaxed);
        assert!(!panels.is_last(4), "the window is that one's");
    }

    #[test]
    fn the_show_carries_what_was_asked_and_the_pane_it_was_opened_with() {
        let open = open_for(9);
        let shown = open.show();
        assert_eq!(shown["token"], 9);
        assert_eq!(shown["request"], json!({ "kind": "menu", "n": 9 }));
        // With the defaults it says what it said before, and the kind of glass and its strength beside it.
        assert_eq!(
            (&shown["scheme"], &shown["material"], &shown["step"], &shown["side"], &shown["align"]),
            (&json!("dark"), &json!("liquid"), &json!("standard"), &json!("below"), &json!("start"))
        );
        let light = Pane { scheme: Scheme::Light, material: Material::Frosted, step: GlassStep::Dense };
        let other = Open { pane: light, ..open_for(9) }.show();
        assert_eq!((&other["scheme"], &other["material"], &other["step"]), (&json!("light"), &json!("frosted"), &json!("dense")));
        // How high a menu can be there, in the page's own pixels.
        assert_eq!(shown["room"], 960.0);
        assert_eq!(Open { display: None, ..open }.show()["room"], Value::Null);
    }

    #[test]
    fn a_panel_keeps_its_pane_when_the_theme_or_the_text_changes_while_it_is_open() {
        let mut settings = Settings::default();
        let mut slot = Slot::default();
        slot.listen();
        let opened_with = Panes::of(&settings, Scheme::Dark, true).rest();
        slot.put(Open { pane: opened_with, ..open_for(1) });
        // Windows goes light, and the person asks for dark text on liquid that is thin: the pane of what opens now is another.
        settings.appearance.text = TextColour::Dark;
        settings.appearance.glass = GlassStep::Thin;
        let now = Panes::of(&settings, Scheme::Light, true).rest();
        assert_ne!(now, opened_with);
        // The page is sent the panel again (it was reloaded) and measures it: for the pane that it was opened with, each time.
        slot.page_lost();
        let resent = slot.listen().map(Open::show).expect("not on screen yet");
        assert_eq!((&resent["scheme"], &resent["step"]), (&json!("dark"), &json!("standard")));
        let measured = slot.measure(1, (250.0, 300.0), || 5).expect("it is the open panel");
        assert_eq!(measured.pane, opened_with);
        assert!(measured.first_time);
        let again = slot.measure(1, (250.0, 300.0), || unreachable!("it has the keyboard to hand back already")).unwrap();
        assert_eq!((again.pane, again.first_time), (opened_with, false), "measured a second time: the same pane, and not the first time");
        // A panel opened now has the new pane.
        slot.put(Open { pane: now, ..open_for(2) });
        assert_eq!(slot.measure(2, (250.0, 300.0), || 0).map(|measured| measured.pane), Some(now));
    }

    #[test]
    fn a_panel_that_is_not_open_or_has_no_display_is_not_measured() {
        let mut slot = Slot::default();
        assert!(slot.measure(1, (10.0, 10.0), || 0).is_none());
        slot.put(open_for(1));
        assert!(slot.measure(2, (10.0, 10.0), || 0).is_none(), "another token");
        slot.put(Open { display: None, ..open_for(3) });
        assert!(slot.measure(3, (10.0, 10.0), || 0).is_none());
        assert!(!slot.open.as_ref().unwrap().shown, "and nothing was taken for it");
    }

    #[test]
    fn the_first_measure_notes_the_window_to_hand_the_keyboard_back_to_and_a_later_one_does_not() {
        let mut slot = Slot::default();
        slot.put(open_for(1));
        assert!(slot.measure(1, (250.0, 300.0), || 42).is_some());
        assert_eq!(slot.open.as_ref().map(|open| (open.previous, open.shown)), Some((42, true)));
        assert!(slot.measure(1, (300.0, 300.0), || 43).is_some_and(|measured| !measured.first_time));
        assert_eq!(slot.open.as_ref().map(|open| open.previous), Some(42));
    }

    #[test]
    fn the_kind_of_a_panel_is_read_from_a_request_that_may_be_anything() {
        assert_eq!(kind_of(&json!({ "kind": "hub", "more": 1 })), HUB);
        for nothing in [json!(null), json!({}), json!({ "kind": 3 }), json!(["hub"]), json!("hub")] {
            assert_eq!(kind_of(&nothing), "", "{nothing}");
        }
        // The word is the one the pages use.
        assert!(include_str!("../../ui/src/lib/types.ts").contains(&format!("kind: '{HUB}'")));
    }

    #[test]
    fn what_is_done_for_the_hub_is_done_only_while_the_hub_is_open() {
        let panels = Panels::default();
        let done = std::cell::Cell::new(0);
        let work = || done.set(done.get() + 1);
        panels.while_open(HUB, work);
        assert_eq!(done.get(), 0, "nothing is open");
        lock(&panels.slot).put(open_for(1));
        panels.while_open(HUB, work);
        assert_eq!(done.get(), 0, "a menu is not the hub");
        lock(&panels.slot).put(Open { request: json!({ "kind": HUB }), ..open_for(2) });
        panels.while_open(HUB, || {
            assert!(panels.slot.try_lock().is_err(), "it could be closed in the middle of this");
            work();
        });
        assert_eq!(done.get(), 1);
        lock(&panels.slot).open.take();
        panels.while_open(HUB, work);
        assert_eq!(done.get(), 1, "it is closed again");
    }

    #[test]
    fn a_page_that_is_turned_is_said_to_whoever_opened_the_panel_and_only_while_it_is_the_open_one() {
        let mut slot = Slot::default();
        assert_eq!(slot.opener_of(1), None, "nothing is open");
        slot.put(open_for(1));
        assert_eq!((slot.opener_of(1), slot.opener_of(2)), (Some("bar"), None));
        // Another was asked for in the meantime: what the page says of the one before comes too late.
        slot.put(Open { from: "settings".into(), ..open_for(2) });
        assert_eq!((slot.opener_of(1), slot.opener_of(2)), (None, Some("settings")));
        slot.open.take();
        assert_eq!(slot.opener_of(2), None);
    }

    #[test]
    fn only_a_menu_bar_stands_in_front_of_a_panel_and_only_of_one_that_hangs_under_it() {
        for bar in ["bar", "bar-2", "bar-8"] {
            assert_eq!(bar_in_front(bar, 7, AnchorSide::Below), Some(7), "{bar}");
            for side in [AnchorSide::Above, AnchorSide::Left, AnchorSide::Right] {
                assert_eq!(bar_in_front(bar, 7, side), None, "{bar}");
            }
        }
        // Settings asks for the Control Hub under one of its buttons, and would cover it.
        for other in ["settings", "dock", "grid", "search", "panel", "bar-9", ""] {
            assert_eq!(bar_in_front(other, 7, AnchorSide::Below), None, "{other}");
        }
    }

    #[test]
    fn a_panel_that_takes_the_place_of_another_has_the_bar_of_its_own_in_front() {
        let mut slot = Slot::default();
        let mut bar_of = |token, bar| {
            slot.put(Open { bar, ..open_for(token) });
            slot.measure(token, (250.0, 300.0), || 0).unwrap().bar
        };
        // A menu under the bar, one under the bar of another display, and the menu of an icon in the dock.
        assert_eq!([bar_of(1, Some(7)), bar_of(2, Some(8)), bar_of(3, None)], [Some(7), Some(8), None]);
    }

    #[test]
    fn the_pages_with_a_tab_have_the_words_that_the_interface_uses_and_there_is_no_third() {
        let words = [Page::Main, Page::Today].map(|page| json!(page));
        assert_eq!(words, [json!("main"), json!("today")]);
        assert!(include_str!("../../ui/src/lib/types.ts").contains("page: 'main' | 'today';"));
        assert_eq!(words.map(|word| serde_json::from_value::<Page>(word).unwrap()), [Page::Main, Page::Today]);
        // The page about sound belongs to the controls: whoever opened the hub has no other button to light for it.
        assert!(serde_json::from_value::<Page>(json!("sound")).is_err());
    }

    // Numbers from the page ------------------------------------------------------------------------------

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect { x, y, width, height }
    }

    #[test]
    fn the_opener_is_moved_to_where_its_window_is_and_scaled() {
        let bar = PxRect::from_size(0, 0, 1920, 35);
        assert_eq!(opener_rect(bar, &rect(80.0, 0.0, 48.0, 28.0), 1.25), PxRect::new(100, 0, 160, 35));
        let second = PxRect::from_size(-1920, 0, 1920, 35);
        assert_eq!(opener_rect(second, &rect(80.0, 0.0, 48.0, 28.0), 1.25), PxRect::new(-1820, 0, -1760, 35));
    }

    #[test]
    fn an_opener_from_a_page_that_sends_nonsense_stays_a_rectangle_on_this_side_of_the_numbers() {
        let origin = PxRect::from_size(1920, 1100, 1920, 100);
        let extremes = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, -1e300, f64::MAX, f64::MIN, 0.0, -1.0];
        for scale in [1.0, 1.25, 3.0] {
            for x in extremes {
                for w in extremes {
                    let r = opener_rect(origin, &rect(x, x, w, w), scale);
                    assert!(r.right >= r.left && r.bottom >= r.top, "{r:?}");
                }
            }
        }
        // An origin at the end of the number range cannot overflow either.
        let far = PxRect::new(i32::MAX - 5, i32::MAX - 5, i32::MAX, i32::MAX);
        let r = opener_rect(far, &rect(1e300, 1e300, 1e300, 1e300), 2.0);
        assert_eq!((r.left, r.top, r.right, r.bottom), (i32::MAX, i32::MAX, i32::MAX, i32::MAX));
        let r = opener_rect(PxRect::new(i32::MIN, i32::MIN, i32::MIN + 5, i32::MIN + 5), &rect(-1e300, -1e300, 5.0, 5.0), 2.0);
        assert_eq!((r.left, r.top), (i32::MIN, i32::MIN));
    }

    #[test]
    fn a_nonsense_number_is_nothing_and_a_negative_size_is_no_size() {
        let origin = PxRect::from_size(0, 0, 1920, 35);
        assert_eq!(opener_rect(origin, &rect(f64::NAN, f64::INFINITY, f64::NAN, f64::NEG_INFINITY), 1.0), PxRect::new(0, 0, 0, 0));
        assert_eq!(opener_rect(origin, &rect(10.0, 10.0, -30.0, -1e300), 1.0), PxRect::new(10, 10, 10, 10));
    }

    #[test]
    fn a_panel_is_held_to_the_display_it_opens_on() {
        assert_eq!(panel_size(250.0, 300.0, 1.25, DISPLAY), (313, 375));
        assert_eq!(panel_size(1e6, 1e6, 1.25, DISPLAY), (1920, 1200), "taller than the display: it scrolls");
        assert_eq!(panel_size(0.0, -5.0, 1.0, DISPLAY), (1, 1));
        assert_eq!(panel_size(f64::NAN, f64::INFINITY, 1.0, DISPLAY), (1, 1), "not a number is nothing, and then at least a pixel");
        assert_eq!(panel_size(f64::MAX, f64::MIN, 4.0, DISPLAY), (1920, 1));
        // A second display to the left, a smaller one, and one that reports no size at all.
        assert_eq!(panel_size(5000.0, 5000.0, 1.0, PxRect::new(-1366, 0, 0, 768)), (1366, 768));
        assert_eq!(panel_size(50.0, 50.0, 1.0, PxRect::new(0, 0, 0, 0)), (1, 1));
        assert_eq!(panel_size(50.0, 50.0, 1.0, PxRect::new(10, 10, 0, 0)), (1, 1));
    }

    #[test]
    fn the_room_for_a_shadow_is_not_negative_and_not_enormous() {
        assert_eq!(shadow_room(28.0, 1.25), 35);
        assert_eq!(shadow_room(-28.0, 1.25), 0);
        assert_eq!(shadow_room(1e9, 1.0), 128);
        assert_eq!(shadow_room(f64::NAN, 1.25), 0);
        assert_eq!(shadow_room(f64::INFINITY, 1.25), 0);
        assert_eq!(shadow_room(f64::MAX, 2.0), 256);
    }

    #[test]
    fn sums_on_a_rectangle_saturate() {
        assert_eq!(sized(i32::MAX - 1, i32::MIN + 1, 10, -10), PxRect::new(i32::MAX - 1, i32::MIN + 1, i32::MAX, i32::MIN));
        assert_eq!(grown(PxRect::new(i32::MIN, 0, i32::MAX, 10), 5), PxRect::new(i32::MIN, -5, i32::MAX, 15));
        assert_eq!(grown(PxRect::new(10, 10, 20, 20), 5), PxRect::new(5, 5, 25, 25));
    }

    #[test]
    fn anchors_arrive_as_the_interface_writes_them() {
        let anchor: Anchor =
            serde_json::from_value(json!({ "rect": { "x": 1, "y": 2, "width": 3, "height": 4 }, "side": "above", "align": "center" })).unwrap();
        assert_eq!((anchor.side, anchor.align, anchor.rect.width), (AnchorSide::Above, AnchorAlign::Center, 3.0));
    }
}
