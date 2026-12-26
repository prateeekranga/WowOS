//! All Windows: every open window as a live picture, side by side over the blurred desktop, to choose one from.
//!
//! The view is one of the overlays: `overlays.rs` makes its window, shows it and puts it away. Here is what is in it. The page
//! is told which windows there are and where on the screen each of them is; it lays them out and answers with a place for the
//! picture of each (`overview_places`). Windows draws the pictures there by itself, over the page (`wowos_shell::thumbnail`):
//! this program never gets to see them.
//!
//! When the view comes up, every picture lies exactly over its window and a picture of the desktop is behind them, so that
//! nothing seems to have changed. Then the windows glide to their places while the desktop fades. When the person leaves, they
//! glide back, the chosen one in front. A thread moves them, one step for each time the screen is drawn, and ends when they are
//! there. With several displays, the windows of all of them come to the display that the view is on.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::displays::Display;
use wowos_shell::model::{DockApp, Rect};
use wowos_shell::thumbnail::{Thumbnail, next_frame};
use wowos_shell::tracker::{Snapshot, WindowSnapshot};
use wowos_shell::util::{hwnd, hwnd_id};
use wowos_shell::{PxRect, control, surface};
use serde::Serialize;
use serde_json::Value;
use tauri::Emitter;
use windows::Win32::Foundation::HWND;

use crate::overlays::Going;
use crate::previews::{Place, in_window, on_main};
use crate::store::{Shared, lock};

/// The name of the overlay, and of its page.
pub const LABEL: &str = "overview";

/// How long the windows take to their places, from one place to another when the view changes, and back. The page fades with them
/// for as long (`--open` and `--leave` in `ui/src/surfaces/overview/Overview.svelte`).
const OPEN: Duration = Duration::from_millis(320);
const MOVE: Duration = Duration::from_millis(220);
const LEAVE: Duration = Duration::from_millis(240);
/// How long the view waits, when its windows are back, for the chosen one to come to the front behind it.
const ARRIVES: Duration = Duration::from_millis(150);
/// How strongly a minimised window is drawn, out of 255.
const MINIMISED: u8 = 150;
/// The most windows that are shown.
const MOST: usize = 100;

/// How the view is left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    /// Nothing was chosen: the keyboard goes back to the window that had it.
    Back,
    /// This window was chosen, and comes to the front.
    To(isize),
    /// The person has turned to something else, which keeps the keyboard.
    Elsewhere,
}

/// How a picture is drawn: where in our window, physical pixels, and how strongly, out of 255.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    place: PxRect,
    strength: u8,
}

impl Look {
    fn full(place: PxRect) -> Look {
        Look { place, strength: u8::MAX }
    }

    /// The look that is a `share` of the way from this one to `to`.
    fn towards(self, to: Look, share: f64) -> Look {
        let between = |a: i32, b: i32| a + (f64::from(b.saturating_sub(a)) * share).round() as i32;
        let (a, b) = (self.place, to.place);
        Look {
            place: PxRect::new(between(a.left, b.left), between(a.top, b.top), between(a.right, b.right), between(a.bottom, b.bottom)),
            strength: between(i32::from(self.strength), i32::from(to.strength)).clamp(0, 255) as u8,
        }
    }
}

/// A picture's way from one look to another.
#[derive(Debug)]
struct Way {
    from: Look,
    to: Look,
    /// How it was last drawn.
    drawn: Option<Look>,
}

impl Way {
    fn at(look: Look) -> Way {
        Way { from: look, to: look, drawn: None }
    }

    /// Sets out from where it is now.
    fn send(&mut self, to: Look) {
        self.from = self.drawn.unwrap_or(self.from);
        self.to = to;
    }

    /// Whether it is on its way there, or there already.
    fn goes_to(&self, look: Look) -> bool {
        self.drawn.is_some() && self.to == look
    }

    /// The look after this share of the way, unless it is drawn like that already.
    fn step(&mut self, share: f64) -> Option<Look> {
        let look = self.from.towards(self.to, share);
        (self.drawn.replace(look) != Some(look)).then_some(look)
    }
}

/// How far a window has come after this share of its time: it sets out gently, is soon fast, and comes in slowly. This is
/// `cubic-bezier(0.32, 0.08, 0.16, 1)`, as a page would write it.
fn eased(time: f64) -> f64 {
    let curve = |a: f64, b: f64, t: f64| 3.0 * (1.0 - t) * (1.0 - t) * t * a + 3.0 * (1.0 - t) * t * t * b + t * t * t;
    if time <= 0.0 || time >= 1.0 {
        return time.clamp(0.0, 1.0);
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if curve(0.32, 0.16, middle) < time { low = middle } else { high = middle }
    }
    curve(0.08, 1.0, low)
}

/// The app a window belongs to: its id, and its name and the key of its icon as the dock has them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Owner {
    pub id: String,
    pub name: String,
    pub icon: String,
}

impl From<DockApp> for Owner {
    fn from(app: DockApp) -> Owner {
        Owner { id: app.id, name: app.name, icon: app.icon }
    }
}

/// One window in the view.
#[derive(Debug)]
struct Card {
    window: WindowSnapshot,
    owner: Owner,
    /// Where the window is, or where a minimised one would come back to, from the corner of our window.
    home: PxRect,
    /// Where it goes in the view, once the page has said so.
    place: Option<PxRect>,
    /// None where Windows has no picture to give. The page has the app's icon there.
    picture: Option<Thumbnail>,
    way: Way,
}

impl Card {
    /// Over its window. A minimised one has none on the screen: its picture comes and goes in its place, unless it `comes_back`.
    fn at_home(&self, comes_back: bool) -> Look {
        if !self.window.minimized || comes_back {
            return Look::full(self.home);
        }
        let place = self.place.unwrap_or(self.home);
        // A little smaller, so that it seems to come from further away.
        let (across, down) = (place.width() / 20, place.height() / 20);
        Look { place: PxRect::new(place.left + across, place.top + down, place.right - across, place.bottom - down), strength: 0 }
    }

    /// In its place in the view. One that the page has no place for is not seen.
    fn in_place(&self) -> Look {
        let strength = if self.window.minimized { MINIMISED } else { u8::MAX };
        self.place.map_or(Look { place: self.home, strength: 0 }, |place| Look { place, strength })
    }
}

/// The picture of the desktop behind the windows: the part of the desktop that it is of, and how it is drawn.
#[derive(Debug)]
struct Desktop {
    picture: Thumbnail,
    part: PxRect,
    way: Way,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The page lays the windows out, and the view is not on the screen yet.
    Coming,
    There,
    Leaving(Leave),
}

/// The view that is open, or about to be.
#[derive(Debug)]
struct Open {
    /// Which opening this is.
    number: u64,
    /// The number of what the page was last sent.
    token: u64,
    stage: Stage,
    /// Our window, where it is on the screen, and the scale it is drawn at.
    ours: isize,
    frame: PxRect,
    scale: f64,
    /// Only the windows of this app.
    only: Option<Owner>,
    /// Nothing glides: Windows is set to show no animations.
    still: bool,
    /// The window in front first.
    cards: Vec<Card>,
    desktop: Option<Desktop>,
    /// Since when they are on their way, and how long it takes.
    since: Instant,
    lasts: Duration,
    /// A thread moves them.
    moving: bool,
}

impl Open {
    /// What the page is told.
    fn show(&self) -> Value {
        let css = |place: PxRect| {
            let [x, y, width, height] = [place.left, place.top, place.width(), place.height()].map(|length| f64::from(length) / self.scale);
            Rect { x, y, width, height }
        };
        let windows = self.cards.iter().map(|Card { window: WindowSnapshot { id, title, minimized }, owner, home, picture, .. }| Seen {
            id: *id,
            title,
            name: &owner.name,
            icon: &owner.icon,
            minimized: *minimized,
            rect: css(*home),
            picture: picture.is_some(),
        });
        let show = Show {
            token: self.token,
            app: self.only.as_ref().map(|app| app.name.as_str()),
            desktop: self.desktop.as_ref().map(|desktop| css(desktop.way.to.place)),
            windows: windows.collect(),
        };
        serde_json::to_value(show).unwrap_or_default()
    }

    /// Whether the view shows these windows, as they are.
    fn is_up_to_date(&self, windows: &[(Owner, WindowSnapshot)]) -> bool {
        self.cards.len() == windows.len().min(MOST)
            && self.cards.iter().all(|card| windows.iter().any(|(owner, window)| card.window == *window && card.owner == *owner))
    }

    /// Everything is drawn as it is on the screen without the view, which is about to be shown.
    fn wait_at_home(&mut self) {
        for card in &mut self.cards {
            card.way = Way::at(if self.still { card.in_place() } else { card.at_home(false) });
        }
        self.draw(Instant::now());
    }

    /// Everything sets out for where it belongs now. False when it is there, or on its way there: then nothing changes.
    fn set_out(&mut self, lasts: Duration, now: Instant) -> bool {
        let leaving = match self.stage {
            Stage::Leaving(how) => Some(how),
            _ => None,
        };
        let goal = |card: &Card| leaving.map_or_else(|| card.in_place(), |how| card.at_home(how == Leave::To(card.window.id)));
        let faded = |way: &Way| Look { strength: if leaving.is_some() { u8::MAX } else { 0 }, ..way.to };
        let is_known = self.cards.iter().all(|card| card.way.goes_to(goal(card)))
            && self.desktop.as_ref().is_none_or(|desktop| desktop.way.goes_to(faded(&desktop.way)));
        // Leaving takes its time even when there is no window to go back, because the page fades meanwhile.
        if is_known && leaving.is_none() {
            return false;
        }
        for card in &mut self.cards {
            let to = goal(card);
            if card.way.drawn.is_none() {
                // One that has only just come appears where it goes.
                card.way.from = Look { strength: 0, ..to };
            }
            card.way.send(to);
        }
        if let Some(Desktop { way, .. }) = &mut self.desktop {
            way.send(faded(way));
        }
        (self.since, self.lasts) = (now, if self.still { Duration::ZERO } else { lasts });
        true
    }

    /// Has Windows draw everything as it should look now. True once all of it is where it goes.
    fn draw(&mut self, now: Instant) -> bool {
        let gone = now.saturating_duration_since(self.since);
        let time = if gone >= self.lasts { 1.0 } else { gone.as_secs_f64() / self.lasts.as_secs_f64() };
        let share = eased(time);
        for Card { picture, way, .. } in &mut self.cards {
            if let (Some(look), Some(picture)) = (way.step(share), picture) {
                picture.show(look.place, look.strength);
            }
        }
        if let Some(Desktop { picture, part, way }) = &mut self.desktop
            && let Some(look) = way.step(time)
        {
            picture.show_part(*part, look.place, look.strength);
        }
        time >= 1.0
    }
}

/// What the page is told to draw. Lengths are CSS pixels from the corner of the page.
#[derive(Serialize)]
struct Show<'a> {
    token: u64,
    /// The name of the app when only its windows are shown.
    app: Option<&'a str>,
    /// Where the picture of the desktop is, if there is one.
    desktop: Option<Rect>,
    windows: Vec<Seen<'a>>,
}

/// A window as the page has it.
#[derive(Serialize)]
struct Seen<'a> {
    id: isize,
    title: &'a str,
    /// The name of its app, and the key of the app's icon.
    name: &'a str,
    icon: &'a str,
    minimized: bool,
    rect: Rect,
    /// Windows draws a picture of it.
    picture: bool,
}

/// The windows that there are now, each with its app, or only those of one app.
fn windows_of(shared: &Shared, snapshot: &Snapshot, only: Option<&Owner>) -> Vec<(Owner, WindowSnapshot)> {
    let shown = snapshot.apps.iter().filter(|app| only.is_none_or(|only| app.meta.id == only.id));
    let windows = shown.flat_map(|app| {
        let owner = match shared.dock_app(&app.meta.id) {
            Some(app) => app.into(),
            None => Owner { id: app.meta.id.clone(), name: app.meta.name.clone(), icon: app.meta.id.clone() },
        };
        app.windows.iter().map(move |window| (owner.clone(), window.clone()))
    });
    windows.filter(|(_, window)| test_only().is_none_or(|(pid, _)| control::process_of(hwnd(window.id)) == Some(pid))).collect()
}

/// Test hook, development builds only: with `WOWOS_OVERVIEW_OF=<process id>` the view has the windows of that process alone, and not the
/// desktop, so that a test never has a picture of what the person has open. `<process id>,desktop` keeps the desktop.
#[cfg(debug_assertions)]
fn test_only() -> Option<(u32, bool)> {
    let text = std::env::var("WOWOS_OVERVIEW_OF").ok()?;
    let (pid, rest) = text.split_once(',').unwrap_or((&text, ""));
    // With anything but a number there is no window at all.
    Some((pid.parse().unwrap_or(0), rest == "desktop"))
}

#[cfg(not(debug_assertions))]
fn test_only() -> Option<(u32, bool)> {
    None
}

/// Where a window is, from the corner of our window at `frame`. `size` is that of its picture.
fn home_of(window: isize, frame: PxRect, size: Option<(i32, i32)>) -> PxRect {
    fitted(control::seen_at(hwnd(window)).unwrap_or(frame), size).offset(-frame.left, -frame.top)
}

/// The part of `place` that a picture of this `size` covers. What is known of a minimised window's place has the invisible border around
/// it, which is at its sides and below it.
fn fitted(place: PxRect, size: Option<(i32, i32)>) -> PxRect {
    size.map_or(place, |(width, height)| PxRect::from_size(place.left + (place.width() - width) / 2, place.top, width, height))
}

/// The card of a window that comes into the view in our window `ours`, which is at `frame`.
fn card_in(ours: HWND, frame: PxRect, owner: Owner, window: WindowSnapshot) -> Card {
    // Without a size there is nothing to see on it.
    let picture = Thumbnail::of(hwnd(window.id), ours).and_then(|picture| Some((picture.size()?, picture)));
    let home = home_of(window.id, frame, picture.as_ref().map(|(size, _)| *size));
    Card { window, owner, home, place: None, picture: picture.map(|(_, picture)| picture), way: Way::at(Look::full(home)) }
}

/// The desktop as it is on this display. What bars take of the display is left out: they are over the desktop, and the page fades there.
fn desktop_in(ours: HWND, frame: PxRect, display: &Display) -> Option<Desktop> {
    let (picture, whole) = Thumbnail::of_desktop(ours)?;
    let seen = display.work.common(&frame);
    let way = Way::at(Look::full(seen.offset(-frame.left, -frame.top)));
    (!seen.is_empty()).then(|| Desktop { picture, part: seen.offset(-whole.left, -whole.top), way })
}

/// The cards for these windows. Those that are there already keep their picture and their order; new ones come before them.
fn renewed(old: Vec<Card>, windows: Vec<(Owner, WindowSnapshot)>, card: impl Fn(Owner, WindowSnapshot) -> Card) -> Vec<Card> {
    let mut windows: Vec<Option<(Owner, WindowSnapshot)>> = windows.into_iter().map(Some).collect();
    let mut kept = Vec::new();
    for card in old {
        let now = windows.iter_mut().find(|now| now.as_ref().is_some_and(|(_, window)| window.id == card.window.id));
        if let Some((owner, window)) = now.and_then(Option::take) {
            kept.push(Card { window, owner, ..card });
        }
    }
    let new = windows.into_iter().flatten().map(|(owner, window)| card(owner, window));
    new.chain(kept).take(MOST).collect()
}

#[derive(Default)]
pub struct Overview {
    record: Mutex<Option<Open>>,
    /// The app whose windows alone are shown.
    only: Mutex<Option<Owner>>,
    /// The last number given to an opening or to something the page was sent.
    last: AtomicU64,
    /// Glides made, and of the last one the steps, how long it took, and the longest time between two steps, both in thousandths of a
    /// second. For the report.
    glides: AtomicU64,
    steps: AtomicU64,
    took: AtomicU64,
    longest: AtomicU64,
}

impl Overview {
    fn next(&self) -> u64 {
        self.last.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// The report's line: how many windows are in the view, and what was counted of the glides.
    pub fn line(&self) -> String {
        let windows = lock(&self.record).as_ref().map(|open| open.cards.len());
        let [glides, steps, took, longest] = [&self.glides, &self.steps, &self.took, &self.longest].map(|count| count.load(Ordering::Relaxed));
        let (open, windows) = (windows.is_some(), windows.unwrap_or(0));
        format!("overview open={open} windows={windows} glides={glides} last-steps={steps} last-ms={took} last-longest-ms={longest}")
    }

    /// Opens the view with all windows, or only those of one app, on the display with the id `on`. Leaves it when it shows them already.
    /// Main thread.
    pub fn toggle(&self, shared: &Arc<Shared>, only: Option<Owner>, on: Option<String>) -> Result<(), String> {
        let was = std::mem::replace(&mut *lock(&self.only), only.clone());
        if was != only && lock(&self.record).as_ref().is_some_and(|open| open.stage == Stage::There) {
            // It stays, with other windows.
            self.renew(shared);
            return Ok(());
        }
        shared.overlays.toggle(shared, LABEL, on)
    }

    /// The view opens in our window `ours`, which has been put at `frame` on this display. Answers what the page is to be told. Main thread.
    pub fn begin(&self, shared: &Shared, ours: HWND, frame: PxRect, display: &Display) -> Value {
        let only = lock(&self.only).clone();
        let still = shared.state().appearance.reduce_motion;
        let snapshot = lock(&shared.snapshot).clone();
        let mut windows = windows_of(shared, &snapshot, only.as_ref());
        let order = control::nearest_first(&windows.iter().map(|(_, window)| window.id).collect::<Vec<_>>());
        windows.sort_by_key(|(_, window)| order.iter().position(|id| *id == window.id).unwrap_or(usize::MAX));
        windows.truncate(MOST);

        // The picture that is asked for last is in front of the others. So the desktop comes first, and the window in front last.
        let desktop = if still || test_only().is_some_and(|(_, desktop)| !desktop) { None } else { desktop_in(ours, frame, display) };
        let mut cards: Vec<Card> = windows.into_iter().rev().map(|(owner, window)| card_in(ours, frame, owner, window)).collect();
        cards.reverse();
        let open = Open {
            number: self.next(),
            token: self.next(),
            stage: Stage::Coming,
            ours: hwnd_id(ours),
            frame,
            scale: display.scale,
            only,
            still,
            cards,
            desktop,
            since: Instant::now(),
            lasts: Duration::ZERO,
            moving: false,
        };
        let show = open.show();
        *lock(&self.record) = Some(open);
        show
    }

    /// The page has laid out what it was last sent. Main thread.
    pub fn places(&self, shared: &Arc<Shared>, token: u64, places: &[Place]) {
        {
            let mut record = lock(&self.record);
            let Some(open) = record.as_mut().filter(|open| open.token == token) else { return };
            for card in &mut open.cards {
                let place = places.iter().find(|place| place.id == card.window.id);
                card.place = place.map(|place| in_window(&place.rect, open.scale));
            }
            if open.stage == Stage::Coming {
                open.wait_at_home();
            }
            if open.stage != Stage::There || !open.set_out(MOVE, Instant::now()) {
                return;
            }
        }
        self.go(shared);
    }

    /// The view is on the screen, with every picture over its window: they set out for their places. Main thread.
    pub fn shown(&self, shared: &Arc<Shared>) {
        {
            let mut record = lock(&self.record);
            let Some(open) = record.as_mut().filter(|open| open.stage == Stage::Coming) else { return };
            open.stage = Stage::There;
            open.set_out(OPEN, Instant::now());
        }
        self.go(shared);
        // A window may have come or gone while the page laid them out.
        self.renew(shared);
    }

    /// The person leaves the view: the windows glide back, and then it is put away. False when there is nothing on the screen to glide, and
    /// the view is to be put away as it is. Nothing changes when they are on their way back already. From any thread.
    pub fn leave(&self, shared: &Arc<Shared>, how: Leave) -> bool {
        let (number, frame, windows) = match &*lock(&self.record) {
            Some(open) if matches!(open.stage, Stage::Leaving(_)) => return true,
            Some(open) if open.stage == Stage::There && !open.still => {
                let size = |card: &Card| card.picture.as_ref().and_then(Thumbnail::size);
                (open.number, open.frame, open.cards.iter().map(|card| (card.window.id, size(card))).collect::<Vec<_>>())
            }
            _ => return false,
        };
        // They may have moved since: where they are is asked again, with no lock held.
        let homes: Vec<(isize, PxRect)> = windows.into_iter().map(|(window, size)| (window, home_of(window, frame, size))).collect();
        {
            let mut record = lock(&self.record);
            let open = match record.as_mut() {
                Some(open) if open.number == number && open.stage == Stage::There => open,
                // Another thread was faster.
                Some(open) => return matches!(open.stage, Stage::Leaving(_)),
                None => return false,
            };
            let ours = hwnd(open.ours);
            for card in &mut open.cards {
                if let Some((_, home)) = homes.iter().find(|(window, _)| *window == card.window.id) {
                    card.home = *home;
                }
                if how == Leave::To(card.window.id)
                    && let (Some(picture), Some(look)) = (&mut card.picture, card.way.drawn)
                    && let Some(again) = Thumbnail::of(hwnd(card.window.id), ours)
                {
                    // Asked for once more, it is in front of the others.
                    again.show(look.place, look.strength);
                    *picture = again;
                }
            }
            open.stage = Stage::Leaving(how);
            open.set_out(LEAVE, Instant::now());
        }
        let _ = shared.app.emit_to(LABEL, "overview://leave", ());
        self.go(shared);
        true
    }

    /// This window was chosen: it comes to the front, and the view goes. Waits for the window, so not on the main thread.
    pub fn pick(&self, shared: &Arc<Shared>, window: isize) {
        // The view first: one that is not being left is put away at once when it loses the keyboard.
        if !self.leave(shared, Leave::To(window)) {
            shared.overlays.close_all(shared);
        }
        if !control::activate(hwnd(window)) {
            log::debug!("overview: the window would not come forward");
        }
    }

    /// The view has been put away: the pictures go, and a thread that moves them has nothing more to do. Main thread.
    pub fn end(&self) {
        *lock(&self.record) = None;
    }

    /// The tracker has something new to say. If it is about the windows in the view, that is brought up to date.
    pub fn windows_changed(&self, shared: &Shared) {
        if lock(&self.record).as_ref().is_some_and(|open| open.stage == Stage::There) {
            on_main(shared, |core| core.overview.renew(core));
        }
    }

    /// Main thread.
    fn renew(&self, shared: &Shared) {
        let only = lock(&self.only).clone();
        let snapshot = lock(&shared.snapshot).clone();
        let windows = windows_of(shared, &snapshot, only.as_ref());
        let show = {
            let mut record = lock(&self.record);
            let Some(open) = record.as_mut().filter(|open| open.stage == Stage::There) else { return };
            if open.only == only && open.is_up_to_date(&windows) {
                return;
            }
            let (ours, frame) = (hwnd(open.ours), open.frame);
            open.cards = renewed(std::mem::take(&mut open.cards), windows, |owner, window| card_in(ours, frame, owner, window));
            open.only = only;
            open.token = self.next();
            open.show()
        };
        let _ = shared.app.emit_to(LABEL, "overview://windows", show);
    }

    /// Sees to it that what has set out is moved, by the thread that is at it already or by a new one.
    fn go(&self, shared: &Arc<Shared>) {
        let number = {
            let mut record = lock(&self.record);
            let Some(open) = record.as_mut().filter(|open| !open.moving) else { return };
            if open.lasts.is_zero() {
                open.draw(Instant::now());
                return;
            }
            open.moving = true;
            open.number
        };
        let mover = shared.clone();
        if let Err(error) = thread::Builder::new().name("wowos-overview".into()).spawn(move || mover.overview.glide(&mover, number)) {
            log::warn!("overview: the thread that moves the windows could not be started ({error})");
            let mut record = lock(&self.record);
            let Some(open) = record.as_mut() else { return };
            (open.moving, open.lasts) = (false, Duration::ZERO);
            open.draw(Instant::now());
            let stage = open.stage;
            drop(record);
            self.arrived(shared, number, stage);
        }
    }

    /// Moves the windows until they are where they go.
    fn glide(&self, shared: &Arc<Shared>, number: u64) {
        let began = Instant::now();
        let (mut steps, mut last, mut longest) = (0, began, Duration::ZERO);
        let stage = loop {
            {
                let mut record = lock(&self.record);
                let Some(open) = record.as_mut().filter(|open| open.number == number) else { return };
                let now = Instant::now();
                (steps, longest, last) = (steps + 1, longest.max(now - last), now);
                if open.draw(now) {
                    open.moving = false;
                    break open.stage;
                }
            }
            next_frame();
        };
        self.glides.fetch_add(1, Ordering::Relaxed);
        self.steps.store(steps, Ordering::Relaxed);
        self.took.store(began.elapsed().as_millis() as u64, Ordering::Relaxed);
        self.longest.store(longest.as_millis() as u64, Ordering::Relaxed);
        if let Stage::Leaving(Leave::To(window)) = stage {
            let until = Instant::now() + ARRIVES;
            while !surface::is_foreground(hwnd(window)) && Instant::now() < until {
                next_frame();
            }
        }
        // The last step has to be on the screen before the view goes.
        next_frame();
        self.arrived(shared, number, stage);
    }

    /// The windows are where they go. If that is back where they came from, the view is put away.
    fn arrived(&self, shared: &Shared, number: u64, stage: Stage) {
        let Stage::Leaving(how) = stage else { return };
        // On the main thread, where the view is opened too: nothing comes between the look and what is done.
        on_main(shared, move |core| {
            if lock(&core.overview.record).as_ref().is_some_and(|open| open.number == number) {
                core.overlays.dismiss(core, LABEL, how == Leave::Back, Going::AtOnce);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const HOME: PxRect = PxRect { left: 100, top: 200, right: 900, bottom: 800 };
    const PLACE: PxRect = PxRect { left: 1000, top: 100, right: 1400, bottom: 400 };

    fn owner(id: &str) -> Owner {
        Owner { id: id.into(), name: format!("The app {id}"), icon: format!("icon-{id}") }
    }

    fn window(id: isize, minimized: bool) -> WindowSnapshot {
        WindowSnapshot { id, title: format!("Window {id}"), minimized }
    }

    /// A card without a picture, as there is no window manager to ask in a test. It has its way all the same.
    fn card(owner: Owner, window: WindowSnapshot) -> Card {
        Card { window, owner, home: HOME, place: None, picture: None, way: Way::at(Look::full(HOME)) }
    }

    fn view(cards: Vec<Card>) -> Open {
        Open {
            number: 1,
            token: 2,
            stage: Stage::Coming,
            ours: 0,
            frame: PxRect::new(1, 1, 1919, 1199),
            scale: 1.25,
            only: None,
            still: false,
            cards,
            desktop: None,
            since: Instant::now(),
            lasts: Duration::ZERO,
            moving: false,
        }
    }

    fn looks(open: &Open) -> Vec<Option<Look>> {
        open.cards.iter().map(|card| card.way.drawn).collect()
    }

    #[test]
    fn a_window_sets_out_gently_and_comes_in_slowly() {
        assert_eq!((eased(-1.0), eased(0.0), eased(1.0), eased(7.0)), (0.0, 0.0, 1.0, 1.0));
        let shares: Vec<f64> = (0..=50).map(|step| eased(f64::from(step) / 50.0)).collect();
        assert!(shares.windows(2).all(|pair| pair[0] <= pair[1]), "it never goes back");
        // What the curve comes to when it is worked out by itself.
        for (time, share) in [(0.1, 0.0655), (0.3, 0.5185), (0.5, 0.8250), (0.9, 0.9953)] {
            assert!((eased(time) - share).abs() < 0.0001, "after {time}: {}", eased(time));
        }
    }

    #[test]
    fn a_picture_goes_from_where_it_is_to_where_it_is_sent() {
        let (home, place) = (Look::full(HOME), Look { place: PLACE, strength: 155 });
        assert_eq!((home.towards(place, 0.0), home.towards(place, 1.0)), (home, place));
        assert_eq!(home.towards(place, 0.5), Look { place: PxRect::new(550, 150, 1150, 600), strength: 205 });

        let mut way = Way::at(home);
        assert!(!way.goes_to(home), "it has not been drawn yet");
        assert_eq!((way.step(1.0), way.step(1.0)), (Some(home), None), "what is drawn already is not drawn again");
        way.send(place);
        assert!(way.goes_to(place) && !way.goes_to(home));
        assert_eq!(way.step(0.5), Some(home.towards(place, 0.5)));
        // Sent back halfway, it turns round there.
        way.send(home);
        assert_eq!(way.step(0.0), None);
        assert_eq!(way.step(1.0), Some(home));
    }

    #[test]
    fn the_picture_of_a_window_is_put_exactly_over_it() {
        let seen = PxRect::new(208, 200, 792, 592);
        assert_eq!(fitted(seen, Some((584, 392))), seen);
        // What is known of a minimised window has the invisible border around it.
        assert_eq!(fitted(PxRect::new(200, 200, 800, 600), Some((584, 392))), seen);
        assert_eq!(fitted(seen, None), seen);
    }

    #[test]
    fn a_minimised_window_comes_and_goes_in_its_place() {
        let mut open = card(owner("a"), window(1, false));
        let mut away = card(owner("a"), window(2, true));
        // Before the page has a place for them.
        assert_eq!((open.at_home(false), open.in_place().strength), (Look::full(HOME), 0));
        (open.place, away.place) = (Some(PLACE), Some(PLACE));
        assert_eq!((open.at_home(false), open.in_place()), (Look::full(HOME), Look::full(PLACE)));
        assert_eq!(away.at_home(false), Look { place: PxRect::new(1020, 115, 1380, 385), strength: 0 });
        assert_eq!(away.in_place(), Look { place: PLACE, strength: MINIMISED });
        // The one that was chosen goes to where Windows brings it back.
        assert_eq!(away.at_home(true), Look::full(HOME));
    }

    #[test]
    fn the_windows_glide_to_their_places_and_back() {
        let mut open = view(vec![card(owner("a"), window(1, false)), card(owner("b"), window(2, true))]);
        for card in &mut open.cards {
            card.place = Some(PLACE);
        }
        open.wait_at_home();
        let at_home = |open: &Open, chosen: isize| open.cards.iter().map(|card| Some(card.at_home(card.window.id == chosen))).collect::<Vec<_>>();
        let in_place = |open: &Open| open.cards.iter().map(|card| Some(card.in_place())).collect::<Vec<_>>();
        assert_eq!(looks(&open), at_home(&open, 0), "each window is where it is on the screen");

        let start = Instant::now();
        open.stage = Stage::There;
        assert!(open.set_out(OPEN, start));
        assert!(!open.draw(start) && !open.draw(start + OPEN / 2));
        let halfway = looks(&open);
        assert!(halfway != at_home(&open, 0) && halfway != in_place(&open));
        // The page answers once more, with the same places: they go on as they were.
        assert!(!open.set_out(MOVE, start + OPEN / 2));
        assert_eq!((open.since, open.lasts), (start, OPEN));
        assert!(open.draw(start + OPEN));
        assert_eq!(looks(&open), in_place(&open));
        assert!(!open.set_out(MOVE, start + OPEN), "all are there");

        // Left for the minimised window: it comes back to where it was.
        let left = start + OPEN * 2;
        open.stage = Stage::Leaving(Leave::To(2));
        assert!(open.set_out(LEAVE, left));
        assert!(!open.draw(left) && open.draw(left + LEAVE));
        assert_eq!(looks(&open), at_home(&open, 2));
        assert_eq!(looks(&open)[1], Some(Look::full(HOME)));
    }

    #[test]
    fn leaving_takes_its_time_without_any_window() {
        let mut open = view(Vec::new());
        open.wait_at_home();
        open.stage = Stage::There;
        assert!(!open.set_out(OPEN, Instant::now()));
        let left = Instant::now();
        open.stage = Stage::Leaving(Leave::Back);
        assert!(open.set_out(LEAVE, left), "the page has to fade");
        assert!(!open.draw(left + LEAVE / 2) && open.draw(left + LEAVE));
    }

    #[test]
    fn nothing_glides_when_windows_is_set_to_show_no_animations() {
        let mut open = view(vec![card(owner("a"), window(1, false))]);
        (open.still, open.cards[0].place) = (true, Some(PLACE));
        open.wait_at_home();
        assert_eq!(looks(&open), [Some(Look::full(PLACE))], "it is in its place from the start");
        open.stage = Stage::There;
        let now = Instant::now();
        assert!(!open.set_out(OPEN, now));
        open.cards[0].place = Some(HOME);
        assert!(open.set_out(MOVE, now) && open.draw(now), "and in another at once");
        assert_eq!(looks(&open), [Some(Look::full(HOME))]);
    }

    #[test]
    fn a_window_that_comes_while_the_view_is_open_appears_in_its_place() {
        let mut open = view(vec![card(owner("a"), window(1, false))]);
        (open.stage, open.cards[0].place) = (Stage::There, Some(PLACE));
        let now = Instant::now();
        assert!(open.set_out(MOVE, now));
        open.draw(now);
        assert_eq!(looks(&open), [Some(Look { place: PLACE, strength: 0 })]);
        open.draw(now + MOVE);
        assert_eq!(looks(&open), [Some(Look::full(PLACE))]);
    }

    #[test]
    fn what_is_shown_already_keeps_its_picture_and_its_order() {
        let mut open = view(vec![card(owner("a"), window(1, false)), card(owner("b"), window(2, false)), card(owner("b"), window(3, false))]);
        open.cards[2].place = Some(PLACE);
        let same = |open: &Open| open.cards.iter().map(|card| (card.owner.clone(), card.window.clone())).collect::<Vec<_>>();
        let mut now = same(&open);
        now.reverse();
        assert!(open.is_up_to_date(&now), "the order in which the windows are told of says nothing");

        // The first one has gone, a new one has come, and one was minimised and has another title.
        let changed = WindowSnapshot { title: "Another".into(), ..window(3, true) };
        let now = vec![(owner("b"), changed.clone()), (owner("b"), window(2, false)), (owner("c"), window(4, false))];
        assert!(!open.is_up_to_date(&now) && !open.is_up_to_date(&now[..2]));
        open.cards = renewed(std::mem::take(&mut open.cards), now.clone(), card);
        assert_eq!(open.cards.iter().map(|card| card.window.id).collect::<Vec<_>>(), [4, 2, 3]);
        assert_eq!((&open.cards[2].window, open.cards[2].place), (&changed, Some(PLACE)));
        assert!(open.is_up_to_date(&now));
    }

    #[test]
    fn there_is_a_limit_to_how_many_windows_are_shown() {
        let now: Vec<_> = (0..MOST as isize + 5).map(|id| (owner("a"), window(id, false))).collect();
        let mut open = view(Vec::new());
        open.cards = renewed(Vec::new(), now.clone(), card);
        assert_eq!(open.cards.len(), MOST);
        assert!(open.is_up_to_date(&now), "it is not laid out again for those that are left out");
    }

    #[test]
    fn the_page_is_told_where_the_windows_are_in_its_own_lengths() {
        let mut open = view(vec![card(owner("a"), window(1, true))]);
        open.only = Some(owner("a"));
        let one = json!({ "id": 1, "title": "Window 1", "name": "The app a", "icon": "icon-a", "minimized": true, "picture": false,
            "rect": { "x": 80.0, "y": 160.0, "width": 640.0, "height": 480.0 } });
        assert_eq!(open.show(), json!({ "token": 2, "app": "The app a", "desktop": null, "windows": [one] }));
        open.only = None;
        assert_eq!(open.show()["app"], Value::Null);
    }
}
