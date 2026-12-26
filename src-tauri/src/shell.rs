//! The background work: watching windows, the system's status, and the desktop's look and shape.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::appbar::Side;
use wowos_shell::com::ComGuard;
use wowos_shell::displays::{self, Display};
use wowos_shell::drops::filling;
use wowos_shell::games;
use wowos_shell::keys::KeyHook;
use wowos_shell::layout::Layout;
use wowos_shell::model::{Accent, NetworkStatus};
use wowos_shell::places;
use wowos_shell::status::Watcher;
use wowos_shell::tracker::{Snapshot, Tracker};
use wowos_shell::{PxRect, actions, appearance, autostart, catalog, instance, runloop, surface, util};

use tauri::{Emitter, Manager};
use windows::Win32::Foundation::HWND;

use crate::options::Mode;
use crate::pointer::Pointer;
use crate::screens::{Screen, Screens, bar_label, seat_of};
use crate::store::{Shared, lock};
use crate::{desk, drops, engine, overlays, watchdog, welcome};
#[cfg(debug_assertions)]
use crate::quick;

/// How often the desktop's look and shape are checked when nothing has asked for it sooner. Each
/// check is a handful of cheap reads.
const LOOK_EVERY: Duration = Duration::from_millis(1000);
/// After being asked to look, the look thread waits this long before it does, so that the several
/// changes a person's one action tends to make (a setting, then the desk's reaction to it) are
/// looked at together, and one look is not started in the middle of the next change.
const POKE_GAP: Duration = Duration::from_millis(30);
/// Closed overlays are looked over this often.
const RETIRE_EVERY: Duration = Duration::from_secs(15);
/// The recycle bin is asked about no sooner than this after it was last asked about...
const BIN_LEAST: Duration = Duration::from_secs(5);
/// ...and, however slow it was to answer, no later than this.
const BIN_MOST: Duration = Duration::from_secs(60);
/// The pause after asking is this many times as long as the asking took, within those two limits, so
/// that a slow disk or share is not asked about all the time.
const BIN_PATIENCE: u32 = 50;
/// How many of the first answers about the recycle bin are written to the log, with their times.
const BIN_LOGGED: u64 = 3;
/// How long the ending waits for the settings file to be written, at most. With the desktop's own
/// wait and the status watcher's it stays inside the time the watchdog allows the whole ending.
const SAVE_WAIT: Duration = Duration::from_secs(2);

static TRACKER_THREAD: AtomicU32 = AtomicU32::new(0);
/// The program is ending. From then on nothing here touches a surface: the toolkit hides them
/// itself, and a hide from another thread would wait for a main thread that is busy leaving.
static STOPPING: AtomicBool = AtomicBool::new(false);
/// The program gave up while still running (the web engine died): the bar and dock are hidden
/// for good, so that no blank surface stays up under the message.
static RETIRED: AtomicBool = AtomicBool::new(false);
/// The displays that an app has to itself, by their bounds. What is on them stands aside.
static COVERED: Mutex<Vec<PxRect>> = Mutex::new(Vec::new());
/// What is known of the app in front for the question whether a game has the display. Asked from the tracker's thread and from the
/// look, which is why it is kept here and not by either of them.
static GAMES: Mutex<games::Watch> = Mutex::new(games::Watch::new());
/// Whether the first complete look has been taken: the bar and dock have been placed, and the
/// display and the glass have been handed to their pages. Before that a surface would appear at
/// the toolkit's first size and with an empty state.
static LOOKED: AtomicBool = AtomicBool::new(false);
/// How many looks have been taken, and how many times the look thread woke because it was asked to
/// and not because a second had gone by. For the report.
static LOOKS: AtomicU64 = AtomicU64::new(0);
static POKED: AtomicU64 = AtomicU64::new(0);
/// How often the recycle bin was asked about, how long the last asking took (milliseconds), and the
/// pause that followed it (seconds). For the report.
static BIN_ASKS: AtomicU64 = AtomicU64::new(0);
static BIN_LAST_MS: AtomicU64 = AtomicU64::new(0);
static BIN_PAUSE_S: AtomicU64 = AtomicU64::new(0);

/// What the look thread has done. For the report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LookCounts {
    pub looks: u64,
    pub poked: u64,
    pub bin_asks: u64,
    pub bin_last_ms: u64,
    pub bin_pause_s: u64,
}

pub fn counts() -> LookCounts {
    LookCounts {
        looks: LOOKS.load(Ordering::Relaxed),
        poked: POKED.load(Ordering::Relaxed),
        bin_asks: BIN_ASKS.load(Ordering::Relaxed),
        bin_last_ms: BIN_LAST_MS.load(Ordering::Relaxed),
        bin_pause_s: BIN_PAUSE_S.load(Ordering::Relaxed),
    }
}

/// Whether the first complete look has been taken. For the report.
pub fn looked() -> bool {
    LOOKED.load(Ordering::SeqCst)
}

/// Whether anything is hidden for a full-screen app. For the report.
pub fn stood_aside() -> bool {
    !lock(&COVERED).is_empty()
}

/// How many displays an app has to itself. For the report.
pub fn covered_displays() -> usize {
    lock(&COVERED).len()
}

/// Whether an app has the display with these bounds to itself.
pub fn is_covered(display: PxRect) -> bool {
    lock(&COVERED).contains(&display)
}

/// Whether what is on a display stands aside for an app now. `several`: there is more than one display.
pub fn stands_aside(display: PxRect, several: bool) -> bool {
    aside_on(display, &lock(&COVERED), several)
}

/// Whether what is on a display stands aside, given the displays that apps have to themselves. With a single display
/// it does so for any of them: a game may have given the display another size since it was last looked at.
fn aside_on(display: PxRect, covered: &[PxRect], several: bool) -> bool {
    if several { covered.contains(&display) } else { !covered.is_empty() }
}

/// Whether a surface that stays up should be on screen. Pure. It is, once the pages of the first bar and the dock are up
/// and the first look has placed them, unless an app has its display to itself (`aside`), the program has retired
/// them, or it has given up: a look that finishes late must not put them up under the message.
fn wanted_when(pages_in: bool, looked: bool, aside: bool, retired: bool, giving_up: bool) -> bool {
    pages_in && looked && !aside && !retired && !giving_up
}

/// Whether one on the display with these bounds should be on screen now.
fn surface_wanted(display: PxRect, several: bool) -> bool {
    wanted_when(
        watchdog::pages_in(),
        LOOKED.load(Ordering::SeqCst),
        stands_aside(display, several),
        RETIRED.load(Ordering::SeqCst),
        watchdog::is_giving_up(),
    )
}

/// A surface that stays up, which is a bar or the dock, and where it belongs.
struct Stand {
    label: String,
    window: HWND,
    /// It can be shown as far as it is concerned: see `Standing::ready`.
    ready: bool,
    place: PxRect,
    display: PxRect,
    scale: f64,
}

/// The surfaces that stay up, those that have a window and a display.
fn stands(shared: &Shared, screens: &Screens) -> Vec<Stand> {
    let stand = |label: String, window: Option<HWND>, ready: bool, screen: Option<&Screen>, place: fn(&Layout) -> PxRect| {
        let (window, screen) = (window?, screen?);
        Some(Stand { label, window, ready, place: place(&screen.layout), display: screen.display.bounds, scale: screen.display.scale })
    };
    let first = [
        stand(bar_label(0), shared.windows.bar.get(), true, screens.main(), |layout| layout.bar),
        stand("dock".to_owned(), shared.windows.dock.get(), true, screens.with_dock(), |layout| layout.dock),
    ];
    let further = shared.bars.standing().into_iter().map(|bar| {
        stand(bar_label(bar.seat), Some(bar.window), bar.ready, screens.with_bar().get(bar.seat), |layout| layout.bar)
    });
    first.into_iter().chain(further).flatten().collect()
}

/// Names in a sentence: "bar", "bar and dock", "bar, dock and bar-2".
fn in_words(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The one place that decides whether the bars and the dock are shown, and shows or hides each whose
/// visibility differs. It reads the state afresh, holds no lock while it works, and is safe to
/// call from any thread at any time (`surface::show` and `hide` wait for the main thread, so a
/// lock around them could deadlock): whichever call runs last after the last change has the final
/// word, and the second pass sees to it that a change made while it worked is not missed.
/// `look` ends with it, so any interleaving is healed within a second.
fn reconcile(shared: &Shared) {
    if STOPPING.load(Ordering::SeqCst) {
        return;
    }
    // Twice at most: a change that lands while the windows are being set is caught by the second
    // pass; anything later is the next pass of `look`.
    for _ in 0..2 {
        let screens = lock(&shared.screens).clone();
        let (mut shown, mut hidden) = (Vec::new(), Vec::new());
        for stand in stands(shared, &screens) {
            let wanted = stand.ready && surface_wanted(stand.display, screens.several());
            if surface::is_visible(stand.window) == wanted {
                continue;
            }
            if wanted {
                surface::show(stand.window, false);
                // One that was moved to a display of another scale while it was hidden may hear of the scale only now, and
                // then has another size.
                if surface::bounds(stand.window) != stand.place {
                    surface::place(stand.window, stand.place);
                }
                shown.push(stand.label);
            } else {
                surface::hide(stand.window);
                hidden.push(stand.label);
            }
        }
        // Rare: at start, when a full-screen app comes and goes, and with a display.
        for (names, what) in [(&shown, "shown"), (&hidden, "hidden")] {
            if !names.is_empty() {
                log::info!("{} {what}", in_words(names));
            }
        }
        if shown.is_empty() && hidden.is_empty() {
            break;
        }
    }
}

/// Hides what is on the displays that a full-screen app has to itself, and brings it back after.
fn stand_aside(shared: &Shared, snapshot: &Snapshot) {
    let covered = snapshot.covered();
    let changed = {
        let mut held = lock(&COVERED);
        let changed = *held != covered;
        *held = covered;
        changed
    };
    if changed {
        reconcile(shared);
        shared.previews.close(shared);
    }
    if lock(&shared.screens).several() {
        leave_the_key(snapshot);
    }
    watch_games(shared, snapshot.front.fullscreen, games::exe_in_front(snapshot));
}

/// Tells the desk whether a game has the display, so that it lets go of the shortcuts that work in every program until it is gone
/// (a film or a browser in full screen is no game, and may have Search opened over it). Asked only while the app in front fills
/// its display, and Game Bar's list is read once for each app.
fn watch_games(shared: &Shared, fullscreen: bool, exe: Option<&str>) {
    let playing = lock(&GAMES).playing(fullscreen, exe, games::d3d_full_screen, games::recognised_files);
    shared.desk.game(playing);
}

/// `watch_games` for the app in front as the tracker last said. Direct3D full screen can begin and end without a change in the
/// windows that the tracker hears of, so this is also asked at every look.
fn look_for_games(shared: &Shared) {
    let (fullscreen, exe) = {
        let snapshot = lock(&shared.snapshot);
        let fullscreen = snapshot.front.fullscreen;
        (fullscreen, games::exe_in_front(&snapshot).filter(|_| fullscreen).map(str::to_owned))
    };
    watch_games(shared, fullscreen, exe.as_deref());
}

/// Whether a game or a film has the whole of a display. What opens by itself, the welcome, is never to cover it.
pub(crate) fn display_taken(shared: &Shared) -> bool {
    stood_aside() || lock(&shared.snapshot).front.fullscreen
}

/// While the app in front has a display to itself, the Windows key is that app's to use. With one display Explorer says when
/// (see `desk.rs`). With several it speaks of any of them, and it is the one in front that has the keyboard.
fn leave_the_key(snapshot: &Snapshot) {
    KeyHook::set_enabled(!snapshot.front.fullscreen);
}

/// For giving up while the program still runs: the bar and dock go, for good, and the dock's solid
/// regions are cleared so that its empty window does not go on swallowing clicks. A menu, an
/// overlay or Settings that happens to be open goes too: with the engine gone nothing in them
/// can be used or dismissed. Called from the watchdog, which bounds the wait. The same is wanted when only the process stays
/// (`stay_for_files`), whose main thread is free.
pub fn retire(shared: &Shared) {
    RETIRED.store(true, Ordering::SeqCst);
    shared.pointer.set_regions(Vec::new());
    reconcile(shared);
    // Settings is an ordinary window that the toolkit keeps, not one of the overlays.
    let settings = shared.app.get_webview_window("settings").and_then(|window| window.hwnd().ok());
    // A bar whose display has just gone is not one of those that `reconcile` looks at.
    let bars = shared.bars.standing().into_iter().map(|bar| bar.window);
    let overlays = overlays::NAMES.into_iter().filter_map(|name| shared.overlays.window(name));
    shared.switcher.close(shared);
    let windows = [shared.windows.panel.get(), shared.previews.window(), shared.switcher.window(), shared.quick.window(), settings];
    for window in windows.into_iter().flatten().chain(overlays).chain(bars) {
        if surface::is_visible(window) {
            surface::hide(window);
        }
    }
}

/// The part of a display that the dock may use: what other bars leave of it. That is the usable area (`work`), except
/// where a strip is held for the dock itself (`held`): the usable area ends at that strip, and the dock is to stand in it.
/// Once the taskbar is out of the way it is the display's edge at the bottom, whatever else is said about it.
fn dock_room(bounds: PxRect, work: PxRect, owns_screen: bool, held: Option<(Side, PxRect)>) -> PxRect {
    let mut room = work;
    match held {
        Some((Side::Top, strip)) => room.top = strip.top,
        Some((Side::Bottom, strip)) => room.bottom = strip.bottom,
        Some((Side::Left, strip)) => room.left = strip.left,
        Some((Side::Right, strip)) => room.right = strip.right,
        None => {}
    }
    if owns_screen {
        room.bottom = bounds.bottom;
    }
    // Never past the display, should Explorer name a place that is not on it.
    room.common(&bounds)
}

/// How often a surface that is not where it was put is put there again.
const MOST_PUTS: u32 = 5;

/// Sees to it that the surfaces that stay up are where they belong. Windows moves windows by itself when a display goes,
/// so each look asks where they are. One that will not stay in its place, because something else wants it elsewhere, is
/// left alone after a few tries, until it belongs somewhere else.
#[derive(Default)]
struct Placer {
    /// By window: where it was last put, and how often in a row it was not found there afterwards.
    puts: HashMap<isize, (PxRect, u32)>,
}

impl Placer {
    /// Whether a window that is at `is` has to be put at `wanted` now.
    fn is_due(&mut self, window: isize, is: PxRect, wanted: PxRect) -> bool {
        let put = self.puts.entry(window).or_insert((wanted, 0));
        if is == wanted || put.0 != wanted {
            *put = (wanted, 0);
        }
        let due = is != wanted && put.1 < MOST_PUTS;
        put.1 += u32::from(due);
        due
    }
}

/// Reads the desktop's look and shape, and updates the surfaces to match. Cheap when nothing
/// changed. Places the surfaces, brings their pages up to date, and only then lets `reconcile`
/// show them, so that nothing appears before it is ready to be seen.
///
/// Only the look thread calls this: whatever else changes something the look depends on (a setting,
/// the theme, the desk) pokes `Shared::nudge` and lets that thread do it. Two looks at once would
/// race each other with the glass and the placement of the surfaces. The thread has COM set up for
/// as long as it lives, which the question about the wallpaper needs.
fn look(shared: &Arc<Shared>, placer: &mut Placer) {
    LOOKS.fetch_add(1, Ordering::Relaxed);

    let mut settings = shared.settings();
    // What Windows says, and what the person chose beside it, make what is in force. The colour of the wallpaper is what the glass found
    // at the last look; the one that this look finds is put in below, once the glass has been looked at.
    let windows = appearance::read();
    let known = shared.glass.wallpaper_accent();
    shared.update(|state| state.appearance = windows.in_force(&settings.appearance, known.clone()));

    let displays = displays::all();
    if displays.is_empty() {
        // Windows is changing them: the next look sees what has come of it.
        return;
    }
    let free = |display: &Display| {
        dock_room(display.bounds, display.work, shared.desk.owns_screen(), shared.desk.dock_strip(display.bounds))
    };
    let home = lock(&shared.dock_home).clone();
    // The dock changes its edge once it has slid out of view, and not with the setting: see `dock_follow.rs`.
    let edge = *lock(&shared.dock_edge);
    settings.dock.position = edge;
    let screens = Screens::new(displays, &settings, home.as_deref(), free);
    let before = std::mem::replace(&mut *lock(&shared.screens), screens.clone());
    if !before.same_displays(&screens) {
        log::info!("displays: {}", screens.in_words());
        displays_changed(shared, &before, &screens);
    }

    let stands = stands(shared, &screens);
    for stand in &stands {
        if placer.is_due(util::hwnd_id(stand.window), surface::bounds(stand.window), stand.place) {
            surface::place(stand.window, stand.place);
        }
        engine::set_scale(&shared.app, &stand.label, stand.scale);
    }
    let infos = screens.infos();
    shared.update(|state| state.displays = infos);

    let accent_wanted = settings.appearance.accent == Accent::Wallpaper;
    // The copies of a wallpaper that changed are made on a thread of its own, which pokes this one when they are ready.
    let wake = || -> crate::glass::Waker {
        let shared = Arc::downgrade(shared);
        Arc::new(move || {
            if let Some(shared) = shared.upgrade() {
                shared.nudge.poke();
            }
        })
    };
    if let Some(glass) = shared.glass.refresh_apart(&screens, &shared.panes(), accent_wanted, wake) {
        shared.update(|state| state.glass = glass);
    }
    // A wallpaper that changed under the glass has changed its colour too, and reaches the pages in the same second.
    let found = shared.glass.wallpaper_accent();
    if found != known {
        shared.update(|state| state.appearance = windows.in_force(&settings.appearance, found));
    }
    // Only now are they as they are to be seen.
    for seat in stands.iter().filter_map(|stand| seat_of(&stand.label)) {
        shared.bars.placed(seat);
    }
    *lock(&shared.dock_at) = screens.with_dock().map(|screen| screen.display.id.clone());
    shared.update(|state| state.dock_edge = edge);

    if !LOOKED.swap(true, Ordering::SeqCst) {
        log::info!("the first look is complete");
    }
    reconcile(shared);

    // The bars of the other displays come after the first look and are not waited for: none of what the desk waits for
    // is theirs.
    if !STOPPING.load(Ordering::SeqCst) && !RETIRED.load(Ordering::SeqCst) {
        shared.bars.fit(shared, screens.with_bar().len().saturating_sub(1));
        // Last, and not waited for: a wallpaper that dark mode, a new day or a display has made out of date is drawn on a thread of its own.
        shared.wallpapers.tick(shared);
    }
}

/// A display was plugged in or went, or one has another size, scale or place. Also at the first look, when `before` is
/// empty.
fn displays_changed(shared: &Arc<Shared>, before: &Screens, now: &Screens) {
    if before.main().is_some() {
        // Whatever is open lies where it lay before, at the scale of before.
        shared.panels.close(shared, None, None);
        shared.overlays.close_all(shared);
        shared.previews.close(shared);
        shared.quick.close(shared);
        shared.desk.surfaces_move();
    }
    if before.several() != now.several() {
        // Someone else has the say about the Windows key from now on.
        leave_the_key(&lock(&shared.snapshot));
    }
}

/// Pure part of the first-run adoption: whether a taskbar pin that is not an installed app is taken.
/// A pin whose program is on a place that may not answer (a network path, or a drive that may not)
/// is taken without the file being looked for: the person pinned it, the dock shows it with a stand-in
/// if its server is away, and the question whether the file is there would wait for that server on
/// the thread that follows windows. Any other pin is taken when its file is there.
fn takes_pin(remote: bool, is_file: impl FnOnce() -> bool) -> bool {
    remote || is_file()
}

/// On the very first run the dock starts with the apps pinned to the Windows taskbar, so it is
/// familiar from the first moment. They are then the dock's pins like any other, kept in the settings
/// file, so that a person who changes nothing finds the same dock at the next start. The test that
/// the dock is still empty is made inside the change, so that a pin made by the person in the
/// meantime is never overwritten.
fn adopt_taskbar_pins(shared: &Shared, installed: &[catalog::Entry]) {
    if !shared.settings().dock.pins.is_empty() {
        return;
    }
    let pins: Vec<String> = catalog::taskbar_pins()
        .into_iter()
        .filter(|id| {
            installed.iter().any(|e| &e.id == id) || takes_pin(places::remote_place(id).is_some(), || std::path::Path::new(id).is_file())
        })
        .collect();
    if pins.is_empty() {
        return;
    }
    log::info!("first run: starting the dock with {} taskbar pins", pins.len());
    match shared.change_pins(|current| Ok(current.is_empty().then(|| pins.clone()))) {
        Ok(true) => {}
        Ok(false) => log::info!("first run: the dock already has pins; the taskbar's are left out"),
        Err(error) => log::warn!("first run: the taskbar's pins were not taken: {error}"),
    }
}

pub fn start(shared: Arc<Shared>) {
    // For the welcome, which is not to take the keyboard from a person who has turned to another program since now.
    welcome::note_start();
    // Whether we start at sign-in is whatever Windows has on record, not what a file says; except
    // under a profile folder, which never looks at Windows' list, where the file's value is all there
    // is. It is shown, and not written back: the list is the truth, and a copy of it in the file is
    // never read.
    let at_login = autostart::enabled(shared.settings().general.start_at_login);
    shared.mirror_start_at_login(at_login);

    // The taskbar and the keys are not started here: the desk starts on the look thread below,
    // once the bar and the dock have both reported in and the first look has put them on screen.
    // Until then nothing is held, so a start that never gets that far has taken nothing.

    // Windows and apps. The tracker lives on a thread with a message loop.
    let tracked = shared.clone();
    let _ = thread::Builder::new().name("wowos-windows".into()).spawn(move || {
        let _com = ComGuard::apartment();
        TRACKER_THREAD.store(runloop::current_thread(), Ordering::Relaxed);
        let seen = tracked.clone();
        let tracker = Tracker::start(move |snapshot| {
            *lock(&seen.snapshot) = snapshot.clone();
            seen.rebuild();
            seen.previews.windows_changed(&seen, snapshot);
            seen.overview.windows_changed(&seen);
            stand_aside(&seen, snapshot);
        });
        match tracker {
            Ok(tracker) => {
                let first = tracker.snapshot();
                stand_aside(&tracked, &first);
                *lock(&tracked.snapshot) = first;
                tracked.rebuild();
                // The dock is on screen; now learn what is installed. Apps that keep their
                // identity to themselves are then recognised by their program, so a pinned app
                // and the same app running are one icon.
                let installed = tracked.catalog(0);
                let _ = tracked.app.emit("apps://changed", ());
                tracker.reidentify();
                if tracked.first_run {
                    adopt_taskbar_pins(&tracked, &installed);
                }
                runloop::run(None);
                drop(tracker);
            }
            Err(error) => log::error!("cannot watch windows: {error}"),
        }
    });

    // Battery, network, sound and the rest.
    let status = shared.clone();
    let mut network = NetworkStatus::default();
    *lock(&shared.status) = Some(Watcher::start(move |now| {
        // Pictures of programs on a server that was given up can be had again once the network is back.
        if now.network.came_after(&network) {
            status.icons.network_came();
        }
        network = now.network.clone();
        let now = now.clone();
        status.update(|state| state.status = now);
    }));

    // The desktop's look and shape, the recycle bin, and launches that never produced a window.
    let looking = shared.clone();
    let _ = thread::Builder::new().name("wowos-look".into()).spawn(move || {
        // Once for all the looks and for the recycle bin, both of which ask the shell: setting COM up
        // and ending it again each second took twenty times the work of the look itself. The thread
        // has no windows and gives nothing of its own to others, so nobody waits for an answer from
        // it while it sleeps.
        let _com = ComGuard::apartment();
        // The bar and the dock are only worth anything once their pages are alive, and the
        // taskbar is only worth taking once they are on screen: a person left with neither is
        // worse off than one who still has the taskbar. If the pages never come, or the first look
        // never gets done, or the program is ending, the desk is never started.
        if !watchdog::wait_for_pages() {
            log::info!("the pages did not come up; the desk was not started");
            return;
        }
        // The taskbar is only taken where a page process that ends is noticed: the listener for
        // the engine's failures is on both pages. Without it a bar or dock that went blank would
        // stay so, with the taskbar gone, and nothing would know. Both are registered while the
        // surfaces are made, long before their pages report in, so this only ever says no when a
        // registration failed or silently did not happen.
        let unwatched = unwatched(&["bar", "dock"], engine::watching);
        if !unwatched.is_empty() {
            // The program goes on beside the taskbar, and the desk is told that the taskbar is not to be taken, whoever asks for it (the setting, the
            // trial): Settings says so, with the reason. Told here, before the desk starts, so that no look of it can come first.
            log::warn!("the engine's failures cannot be listened for on the {}; the taskbar is not taken", unwatched.join(" and "));
            looking.desk.forbid("unwatched");
        }
        let mut desk_started = false;
        // Once, at a first start, a moment after the desk has settled; at any other start it only says that it will not come.
        let mut greeting = welcome::Greeting::new(welcome::Case::at_start(&looking));
        let mut placer = Placer::default();
        let mut retire = Every::new(Instant::now(), RETIRE_EVERY);
        let mut bin = BinWatch::new(Instant::now());
        while !STOPPING.load(Ordering::Relaxed) && !RETIRED.load(Ordering::Relaxed) {
            look(&looking, &mut placer);
            if !desk_started && looked() {
                // The first look has placed the bar and dock, given their pages what they draw
                // from, and shown them. Now the taskbar and the keys; nothing happens here in
                // safe mode. The desk's own first sync moves the dock down onto the edge of the
                // display once the taskbar is out of the way.
                if !watchdog::first_look_done() {
                    log::info!("the program is ending; the desk was not started");
                    return;
                }
                looking.desk.start(looking.clone());
                // Not another look until the taskbar has been dealt with, one way or the other,
                // so that the two do not place the dock at different heights at the same time.
                looking.desk.wait_until_settled();
                desk_started = true;
                // (The heartbeat is not started here: the desk starts it, before it hides the taskbar, in every mode that can.)
                // The desk asked for a look when the taskbar went, and that ask is waiting; this
                // is the look it asked for, so that the dock stands where it belongs at once. Not
                // once the program is ending: nothing is laid out then.
                if !STOPPING.load(Ordering::Relaxed) {
                    look(&looking, &mut placer);
                }
                watchdog::debug_stall_main(&looking);
            }
            look_for_games(&looking);
            if desk_started {
                greeting.tick(&looking, display_taken(&looking));
            }
            // Made now, so that it is there when the pointer first rests on an icon.
            looking.previews.fit(&looking, looking.previews_on());
            // Only for those who have switched Alt+Tab on, and only as long as they have. In safe mode nothing listens for the keys;
            // the dry run of a development build has the page all the same, since a test plays the steps there (`debug_switcher`).
            looking.switcher.fit(&looking, looking.switcher_on() && (looking.options.mode != Mode::Safe || crate::dry::is_on()));
            looking.quick.fit(&looking);
            let mut rebuild = looking.expire_launching();
            let recheck = looking.bin_recheck.swap(false, Ordering::SeqCst);
            if bin.is_due(Instant::now(), recheck) {
                rebuild |= ask_about_bin(&looking, &mut bin);
            }
            if rebuild {
                looking.rebuild();
            }
            if retire.is_due(Instant::now()) {
                looking.overlays.retire(&looking);
            }
            // What Search found is not kept once Search is away, however it was dismissed.
            looking.finder.sweep(looking.overlays.is_shown("search"));
            // The next look is in a second, or as soon as something asks for one.
            if looking.nudge.wait(LOOK_EVERY) && !STOPPING.load(Ordering::Relaxed) {
                POKED.fetch_add(1, Ordering::Relaxed);
                thread::sleep(POKE_GAP);
                // Whatever asked during the gap is answered by the look that follows.
                looking.nudge.wait(Duration::ZERO);
            }
        }
    });

    drops::start(&shared);
    #[cfg(debug_assertions)]
    quick::test::watch(&shared);
    Pointer::watch(shared);
}

/// How often a process that stays looks whether Windows has finished.
const STAY_LOOK: Duration = Duration::from_millis(200);
/// The process stays for a while after the program was asked to end.
static STAYING: AtomicBool = AtomicBool::new(false);

/// For a program that has been asked to end. Windows may still be putting something into a folder that was dropped on the dock,
/// in this process (`wowos_shell::drops::filling`), and with the process gone a large file would be cut off. Then the person gets
/// what they asked for all the same: the bar and the dock go, everything is given back, and another copy can be started. Only the
/// process stays, and ends itself when Windows has finished; what there is to see of it is Windows' own window with the progress.
///
/// Returns whether it stays. The event loop then goes on, because this program's hidden windows must still answer Windows. Not when
/// the person is signing out, for which Windows ends every program, and not when the taskbar could not be given back in time:
/// the guard does that, and only once the process is gone.
pub fn stay_for_files(shared: &Arc<Shared>) -> bool {
    if STAYING.load(Ordering::SeqCst) {
        return true;
    }
    if filling() == 0 || watchdog::session_is_ending() {
        return false;
    }
    let shared = shared.clone();
    let spawned = thread::Builder::new().name("wowos-stay".into()).spawn(move || {
        log::info!("Windows is still copying what was dropped on the dock; everything else ends now, and the process when that is done");
        retire(&shared);
        if stop(&shared) {
            instance::release();
            watchdog::let_be();
            while filling() > 0 {
                thread::sleep(STAY_LOOK);
            }
        }
        log::info!("stopped");
        // As at any other end (see `main`): there is nothing left to do but this.
        util::terminate_self(0);
    });
    match spawned {
        Ok(_) => STAYING.store(true, Ordering::SeqCst),
        Err(error) => log::warn!("no thread to wait for Windows with, so what it is still copying is cut off: {error}"),
    }
    STAYING.load(Ordering::SeqCst)
}

/// Stops the background work. Called once, as the program ends. Returns whether the desktop has been given back.
pub fn stop(shared: &Shared) -> bool {
    // The clock on the ending starts here at the latest, whatever asked for it.
    watchdog::ending();
    // From now on no other thread touches a surface; the toolkit hides them when we return.
    STOPPING.store(true, Ordering::SeqCst);
    // The look thread is waiting out its pause; it should see the ending now and not in a second.
    shared.nudge.poke();
    // A change that is still being gathered is written now and not after the desktop has been given
    // back, which can take most of the ending's time: this does not wait, the wait for it is below.
    shared.saver.hurry();
    // Test hook, development builds only: an ending that does not get on with it.
    watchdog::debug_stall_exit();
    shared.quick.let_go();
    // First of all, the desktop goes back the way Windows had it. Whether that finished in time
    // is the desk's own business: what is left is the guard's.
    let given_back = shared.desk.stop(desk::STOP_WAIT);
    // Then what was changed in the settings and has not been written yet. The desktop comes first
    // because it is what could leave a person without a taskbar; this only keeps a setting, and
    // waits a bounded time, so that the ending's clock holds whatever the disk is doing.
    if !shared.saver.finish(SAVE_WAIT) {
        log::warn!("settings: the last change could not be written in time");
    }
    shared.pointer.stop();
    // What is on the desktop stays, as dark mode does; the worker that draws and sets it is told to end.
    shared.wallpapers.stop();
    runloop::quit(TRACKER_THREAD.load(Ordering::Relaxed));
    // The watcher is taken out of its slot first, so that the lock is not held while its thread
    // is waited for. Dropping it stops the thread and waits, for a bounded time.
    let watcher = lock(&shared.status).take();
    drop(watcher);
    given_back
}

/// Something that is due every `period`, the first time at once. Times are instants, not counts of
/// passes: a pass is no longer a second long.
struct Every {
    due: Instant,
    period: Duration,
}

impl Every {
    fn new(now: Instant, period: Duration) -> Every {
        Every { due: now, period }
    }

    /// True when it is due, which also sets the next time, a period on from now.
    fn is_due(&mut self, now: Instant) -> bool {
        if now < self.due {
            return false;
        }
        self.due = now + self.period;
        true
    }
}

/// How long to leave the recycle bin alone after asking about it took `took`: fifty times as long,
/// but not under five seconds nor over a minute.
fn bin_pause(took: Duration) -> Duration {
    took.saturating_mul(BIN_PATIENCE).clamp(BIN_LEAST, BIN_MOST)
}

/// When the recycle bin is to be asked about next.
struct BinWatch {
    due: Instant,
}

impl BinWatch {
    fn new(now: Instant) -> BinWatch {
        BinWatch { due: now }
    }

    /// Whether to ask now: the pause is over, or something (emptying the bin) says that the answer
    /// has surely changed.
    fn is_due(&self, now: Instant, recheck: bool) -> bool {
        recheck || now >= self.due
    }

    /// Notes that asking began at `began`, took `took`, and so when to ask again: the pause is
    /// counted from the end of the asking, not from its beginning.
    fn asked(&mut self, began: Instant, took: Duration) -> Duration {
        let pause = bin_pause(took);
        self.due = began + took + pause;
        pause
    }
}

/// Asks whether the recycle bin has anything in it, and notes how long that took. The question goes to
/// the shell, so the thread must have COM set up. Returns whether the dock needs to be built again.
fn ask_about_bin(shared: &Shared, watch: &mut BinWatch) -> bool {
    let began = Instant::now();
    let full = actions::bin_is_full();
    let took = began.elapsed();
    let pause = watch.asked(began, took);
    let n = BIN_ASKS.fetch_add(1, Ordering::Relaxed) + 1;
    BIN_LAST_MS.store(u64::try_from(took.as_millis()).unwrap_or(u64::MAX), Ordering::Relaxed);
    BIN_PAUSE_S.store(pause.as_secs(), Ordering::Relaxed);
    if n <= BIN_LOGGED {
        log::info!("recycle bin asked about (#{n}): took {} ms, next in {} s", took.as_millis(), pause.as_secs());
    }
    shared.bin_full.swap(full, Ordering::Relaxed) != full
}

/// The surfaces among `labels` that nothing is listening for the engine's failures on.
fn unwatched<'a>(labels: &[&'a str], watching: impl Fn(&str) -> bool) -> Vec<&'a str> {
    labels.iter().copied().filter(|label| !watching(label)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dock_does_not_climb_on_the_room_kept_for_it() {
        let bounds = PxRect::new(0, 0, 1920, 1200);
        let below = |top: i32, bottom: i32| Some((Side::Bottom, PxRect::new(0, top, 1920, bottom)));
        // Beside a taskbar of 60: before any strip is held, the dock stands on the taskbar.
        let before = dock_room(bounds, PxRect::new(0, 0, 1920, 1140), false, None);
        assert_eq!(before, PxRect::new(0, 0, 1920, 1140));
        // With the strips held the usable area ends at the top of the dock's own strip. The dock stays where it is.
        assert_eq!(dock_room(bounds, PxRect::new(0, 35, 1920, 1046), false, below(1046, 1140)), PxRect { top: 35, ..before });
        // In the taskbar's place it goes down to the display's edge, whatever the usable area says.
        assert_eq!(dock_room(bounds, PxRect::new(0, 35, 1920, 1106), true, below(1106, 1200)).bottom, 1200);
        // Never below the display, should Explorer name a row that is not on it.
        assert_eq!(dock_room(bounds, PxRect::new(0, 0, 1920, 1300), false, None), bounds);
        assert_eq!(dock_room(bounds, bounds, false, below(1206, 1300)), bounds);
    }

    #[test]
    fn a_dock_at_the_side_does_not_move_inwards_on_the_room_kept_for_it() {
        let bounds = PxRect::new(0, 0, 1920, 1200);
        // Another program's bar has the first 60 pixels, and the dock's strip is beside it.
        let left = Some((Side::Left, PxRect::new(60, 35, 154, 1140)));
        assert_eq!(dock_room(bounds, PxRect::new(154, 35, 1920, 1140), false, left), PxRect::new(60, 35, 1920, 1140));
        let right = Some((Side::Right, PxRect::new(1826, 35, 1920, 1200)));
        assert_eq!(dock_room(bounds, PxRect::new(0, 35, 1826, 1200), true, right), PxRect::new(0, 35, 1920, 1200));
        // On its way from the bottom to the side the strip at the bottom is still held for a moment: it ends the dock's part
        // no more than it did before.
        let below = Some((Side::Bottom, PxRect::new(0, 1046, 1920, 1140)));
        assert_eq!(dock_room(bounds, PxRect::new(0, 35, 1920, 1046), false, below), PxRect::new(0, 35, 1920, 1140));
    }

    #[test]
    fn the_bar_and_dock_are_wanted_only_when_every_condition_allows_it() {
        // All thirty-two combinations of the five facts: wanted exactly when the two things that
        // must have happened have, and none of the three that forbid it has.
        for bits in 0u8..32 {
            let flag = |n: u8| bits & (1 << n) != 0;
            let (pages_in, looked, aside, retired, giving_up) = (flag(0), flag(1), flag(2), flag(3), flag(4));
            let expected = pages_in && looked && !aside && !retired && !giving_up;
            assert_eq!(wanted_when(pages_in, looked, aside, retired, giving_up), expected, "{bits:05b}");
        }
        assert!(wanted_when(true, true, false, false, false));
    }

    #[test]
    fn nothing_is_shown_before_the_pages_are_in_and_the_first_look_is_taken() {
        assert!(!wanted_when(false, true, false, false, false), "a page that never reported");
        assert!(!wanted_when(true, false, false, false, false), "the first look is not complete");
    }

    #[test]
    fn nothing_is_shown_under_a_message_or_over_a_full_screen_app() {
        assert!(!wanted_when(true, true, true, false, false), "a full-screen app");
        assert!(!wanted_when(true, true, false, true, false), "retired after the engine died");
        assert!(!wanted_when(true, true, false, false, true), "a look that finished after the program gave up");
    }

    #[test]
    fn only_what_is_on_the_display_an_app_has_to_itself_stands_aside() {
        let (left, right) = (PxRect::new(0, 0, 1920, 1200), PxRect::new(1920, 0, 4480, 1440));
        assert!(aside_on(right, &[right], true) && !aside_on(left, &[right], true));
        assert!(!aside_on(left, &[], true) && !aside_on(left, &[], false));
        // A game on the only display has just given it another size: the bar does not come up over it for that.
        assert!(aside_on(PxRect::new(0, 0, 1280, 720), &[left], false));
    }

    #[test]
    fn surfaces_are_named_in_a_sentence() {
        let names = |names: &[&str]| in_words(&names.iter().map(|name| name.to_string()).collect::<Vec<_>>());
        assert_eq!([names(&[]), names(&["bar"]), names(&["bar", "dock"]), names(&["bar", "dock", "bar-2"])], ["", "bar", "bar and dock", "bar, dock and bar-2"]);
    }

    #[test]
    fn a_surface_that_is_not_in_its_place_is_put_there() {
        let mut placer = Placer::default();
        let (first, place) = (PxRect::from_size(100, 100, 600, 150), PxRect::from_size(0, 0, 1920, 35));
        assert!(placer.is_due(7, first, place));
        assert!(!placer.is_due(7, place, place), "there it stays");
        // Windows moved it when a display went.
        assert!(placer.is_due(7, first, place));
        assert!(!placer.is_due(7, place, place));
        // It belongs elsewhere now.
        assert!(placer.is_due(7, place, first));
    }

    #[test]
    fn a_surface_that_will_not_stay_in_its_place_is_left_alone_after_a_few_tries() {
        let mut placer = Placer::default();
        let (is, place) = (PxRect::from_size(0, 40, 1920, 35), PxRect::from_size(0, 0, 1920, 35));
        let tries = |placer: &mut Placer, wanted: PxRect| (0..20).filter(|_| placer.is_due(7, is, wanted)).count() as u32;
        assert_eq!(tries(&mut placer, place), MOST_PUTS);
        // Another window is counted for itself, and another place begins afresh.
        assert!(placer.is_due(8, is, place));
        assert_eq!(tries(&mut placer, PxRect::from_size(0, 0, 1920, 40)), MOST_PUTS);
        // And so does having been in its place in between.
        assert!(!placer.is_due(7, place, place));
        assert_eq!(tries(&mut placer, place), MOST_PUTS);
    }

    #[test]
    fn a_taskbar_pin_on_a_place_that_may_not_answer_is_taken_without_looking_for_its_file() {
        // Remote: taken, and the file is never looked for.
        assert!(takes_pin(true, || panic!("the file of a pin on a remote place was looked for")));
        // Not remote: taken when the file is there, and not when it is not.
        assert!(takes_pin(false, || true));
        assert!(!takes_pin(false, || false));
        // The pins that decide it: a network path is remote and asks Windows nothing.
        assert!(places::remote_place(r"\\nas\apps\tool.exe").is_some());
        assert!(places::remote_place("Some.App.Id").is_none());
    }

    #[test]
    fn the_surfaces_nobody_listens_on_are_named_in_the_order_asked() {
        let only = |watched: &'static [&'static str]| move |label: &str| watched.iter().any(|known| *known == label);
        assert!(unwatched(&["bar", "dock"], only(&["bar", "dock", "panel"])).is_empty());
        assert_eq!(unwatched(&["bar", "dock"], only(&["bar"])), ["dock"]);
        assert_eq!(unwatched(&["bar", "dock"], only(&["dock"])), ["bar"]);
        assert_eq!(unwatched(&["bar", "dock"], only(&[])), ["bar", "dock"]);
        assert_eq!(unwatched(&["bar", "dock"], only(&[])).join(" and "), "bar and dock");
    }

    // The look thread's own clock ---------------------------------------------------------------

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn the_pause_after_asking_about_the_bin_is_fifty_times_as_long_as_the_asking() {
        assert_eq!(bin_pause(Duration::from_millis(1)), Duration::from_secs(5), "fast: the floor");
        assert_eq!(bin_pause(Duration::from_millis(99)), Duration::from_secs(5), "4.95 seconds is still under the floor");
        assert_eq!(bin_pause(Duration::from_millis(400)), Duration::from_secs(20));
        assert_eq!(bin_pause(Duration::from_millis(1100)), Duration::from_secs(55));
        assert_eq!(bin_pause(Duration::from_millis(1200)), Duration::from_secs(60), "exactly the ceiling");
        assert_eq!(bin_pause(Duration::from_secs(5)), Duration::from_secs(60), "slow: the ceiling");
        assert_eq!(bin_pause(Duration::MAX), Duration::from_secs(60), "never an overflow");
        assert_eq!(bin_pause(Duration::ZERO), Duration::from_secs(5));
    }

    #[test]
    fn the_bin_is_asked_about_at_once_and_then_when_the_pause_is_over() {
        let t0 = Instant::now();
        let mut watch = BinWatch::new(t0);
        assert!(watch.is_due(t0, false), "the first time is at once");
        // Asking took 400 ms: the next is 20 s after it ended.
        let pause = watch.asked(t0, Duration::from_millis(400));
        assert_eq!(pause, Duration::from_secs(20));
        assert!(!watch.is_due(t0 + Duration::from_secs(20), false));
        assert!(!watch.is_due(t0 + Duration::from_millis(20_399), false));
        assert!(watch.is_due(t0 + Duration::from_millis(20_400), false));
        assert!(watch.is_due(t0 + Duration::from_secs(3600), false));
    }

    #[test]
    fn emptying_the_bin_has_it_asked_about_inside_the_pause() {
        let t0 = Instant::now();
        let mut watch = BinWatch::new(t0);
        watch.asked(t0, Duration::from_millis(2));
        assert!(!watch.is_due(t0 + SECOND, false));
        assert!(watch.is_due(t0 + SECOND, true));
    }

    #[test]
    fn a_slow_bin_is_asked_about_less_and_less_often_up_to_a_minute() {
        let mut now = Instant::now();
        let mut watch = BinWatch::new(now);
        let mut gaps = Vec::new();
        for took_ms in [10, 500, 900, 3000, 20_000] {
            let began = now;
            let took = Duration::from_millis(took_ms);
            watch.asked(began, took);
            let next = watch.due;
            gaps.push(next.duration_since(began + took).as_secs());
            now = next;
        }
        assert_eq!(gaps, [5, 25, 45, 60, 60]);
    }

    #[test]
    fn something_that_is_due_every_period_is_due_at_once_and_then_each_period() {
        let t0 = Instant::now();
        let mut every = Every::new(t0, Duration::from_secs(15));
        assert!(every.is_due(t0));
        assert!(!every.is_due(t0));
        assert!(!every.is_due(t0 + Duration::from_secs(14)));
        assert!(every.is_due(t0 + Duration::from_secs(15)));
        // Late: the next period counts from when it was noticed, so a long stall is not made up for
        // with a burst.
        assert!(every.is_due(t0 + Duration::from_secs(100)));
        assert!(!every.is_due(t0 + Duration::from_secs(101)));
        assert!(every.is_due(t0 + Duration::from_secs(115)));
    }

    #[test]
    fn an_instant_in_the_past_is_never_due_in_the_future() {
        // The clock is read twice in a pass; the second reading is never before the first, but a
        // check against an earlier reading must not panic or fire.
        let t0 = Instant::now();
        let mut every = Every::new(t0 + SECOND, Duration::from_secs(15));
        assert!(!every.is_due(t0));
        assert!(every.is_due(t0 + SECOND));
    }
}
