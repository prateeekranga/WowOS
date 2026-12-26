//! The one copy of everything the shell knows, shared by its threads.
//!
//! How a change travels. Every change to the state is made under the state lock, and under that
//! same lock two things are done with it: the part of the state that changed is handed to the
//! publisher's queue, and, if the settings changed, the new settings are handed to the saver. So
//! the order of the queue is the order of the changes, and the last settings handed to the saver
//! are the last that were made. One thread (`wowos-state`) takes the queue, merges what has piled
//! up and tells the pages; another (`wowos-save`, in `saver.rs`) writes the settings file. Neither
//! is ever waited for.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::catalog::{self, Entry};
use wowos_shell::com::ComGuard;
use wowos_shell::dock_hide::Pace;
use wowos_shell::dock_model::{self, Labels};
use wowos_shell::folders;
use wowos_shell::model::{
    AppGridSettings, CornerSettings, DockApp, DockAutoHide, DockDisplay, DockItem, DockPosition, DockSettings, FrontApp, GridItem, KeptFolder,
    Pane, Panes, Scheme, Settings, ShellState, SystemStatus,
};
use wowos_shell::status::Watcher;
use wowos_shell::tracker::{AppMeta, Snapshot};
use wowos_shell::{apps, settings};
use serde_json::{Map, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::bars::Bars;
use crate::desk::Desk;
use crate::drops::Drops;
use crate::finder::{AppPort, Finder};
use crate::glass::Glass;
use crate::newest::NewestFiles;
use crate::icons::Icons;
use crate::options::Options;
use crate::overlays::Overlays;
use crate::overview::Overview;
use crate::panels::Panels;
use crate::pictures::Pictures;
use crate::pointer::Pointer;
use crate::previews::Previews;
use crate::switcher::Switcher;
use crate::quick::Quick;
use crate::saver::Saver;
use crate::screens::Screens;
use crate::settings_file::PicturesFolder;
use crate::used::Used;
use crate::wallpapers::Wallpapers;

/// How long the list of installed apps is trusted before it is read again.
const CATALOG_FRESH_SECS: u64 = 60;

/// How long a clicked app may take to show its first window before its icon stops bouncing.
const LAUNCH_PATIENCE_SECS: u64 = 12;

/// Locks a mutex, carrying on with the data if another thread panicked while holding it. The
/// shell must keep running, and none of this data can be left half-written in a harmful way.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Pure part of `Shared::begin_launch`: whether `id` is in the list with a start that is less than
/// `patience` ago. A start in the future (the clock cannot go back, but two readings of it can
/// cross) counts as just now.
fn is_starting(list: &[(String, Instant)], id: &str, now: Instant, patience: Duration) -> bool {
    list.iter().any(|(known, since)| known == id && now.saturating_duration_since(*since) < patience)
}

/// The whole of `Shared::begin_launch` on a list: false when `id` is already starting, else it is
/// put in the list (replacing a start that has taken too long) and true. The caller holds the
/// list's lock across the call, which is what makes it one check-and-set.
fn begin_in(list: &mut Vec<(String, Instant)>, id: &str, now: Instant, patience: Duration) -> bool {
    if is_starting(list, id, now, patience) {
        return false;
    }
    list.retain(|(known, _)| known != id);
    list.push((id.to_owned(), now));
    true
}

/// Pure part of `Shared::knows_app`: whether an id is one the shell knows, asked of its three
/// sources in turn (a source is only asked if the ones before it said no, and no two are held at
/// once). An empty id is nothing.
fn app_is_known(id: &str, running: impl FnOnce() -> bool, pinned: impl FnOnce() -> bool, listed: impl FnOnce() -> bool) -> bool {
    !id.is_empty() && (running() || pinned() || listed())
}

fn is_running_in(snapshot: &Snapshot, id: &str) -> bool {
    snapshot.apps.iter().any(|app| app.meta.id == id)
}

fn is_pinned_in(pins: &[String], id: &str) -> bool {
    pins.iter().any(|pin| pin == id)
}

/// Whether the app is one of those that have sound, which are known only while the Control Hub shows them. Many have no window
/// and no icon in the dock.
fn has_sound_in(status: &SystemStatus, id: &str) -> bool {
    status.sound.as_ref().is_some_and(|sound| sound.apps.iter().any(|app| app.id == id))
}

// Waking a thread that waits out a pause --------------------------------------------------------

/// Wakes a thread that is waiting out a pause. Poking never waits; pokes that come before the thread
/// looks count as one, and a poke made while the thread is busy is kept for its next wait.
#[derive(Default)]
pub struct Nudge {
    poked: Mutex<bool>,
    signal: Condvar,
}

impl Nudge {
    pub fn poke(&self) {
        *lock(&self.poked) = true;
        self.signal.notify_all();
    }

    /// Waits for a poke, or until `pause` is over. True if it was poked, and the poke is used up.
    pub fn wait(&self, pause: Duration) -> bool {
        let held = lock(&self.poked);
        let (mut held, _) = self.signal.wait_timeout_while(held, pause, |poked| !*poked).unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *held)
    }
}

// One run of a job at a time, and none asked for lost -------------------------------------------

/// Runs a job one pass at a time for whoever asks, without ever making an asker wait for a pass that
/// someone else is running.
///
/// Asking sets a flag and tries for the right to run. The one who gets it runs passes for as long as
/// the flag keeps being set, so a request that arrives during a pass is served by the next; everyone
/// else returns at once, knowing the one who runs will see the flag. After letting go, the runner
/// looks at the flag once more, for a request that came between its last look and the unlock. Each
/// pass reads its inputs afresh, so the last pass always sees the newest of them: a stale result can
/// never be the last one published.
#[derive(Default)]
pub struct Coalesce {
    wanted: AtomicBool,
    running: Mutex<()>,
    passes: AtomicU64,
}

impl Coalesce {
    /// Asks for a pass, and runs passes if no one else is running them.
    pub fn run(&self, mut pass: impl FnMut()) {
        self.wanted.store(true, Ordering::SeqCst);
        self.drain(&mut pass);
    }

    /// Asks for a pass without running one: for a pass that is itself running and finds its result stale.
    pub fn want(&self) {
        self.wanted.store(true, Ordering::SeqCst);
    }

    fn drain(&self, pass: &mut dyn FnMut()) {
        loop {
            let guard = match self.running.try_lock() {
                Ok(guard) => guard,
                Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                Err(TryLockError::WouldBlock) => return,
            };
            self.until_quiet(pass);
            drop(guard);
            if !self.wanted.load(Ordering::SeqCst) {
                return;
            }
        }
    }

    fn until_quiet(&self, pass: &mut dyn FnMut()) {
        while self.wanted.swap(false, Ordering::SeqCst) {
            self.passes.fetch_add(1, Ordering::SeqCst);
            pass();
        }
    }

    /// Runs `work` at a time when no pass runs, waiting for one that is in progress, and then the
    /// passes that were asked for meanwhile. Only for a caller that may wait: not the main thread.
    pub fn exclusive<R>(&self, work: impl FnOnce() -> R, mut pass: impl FnMut()) -> R {
        let guard = lock(&self.running);
        let result = work();
        self.until_quiet(&mut pass);
        drop(guard);
        if self.wanted.load(Ordering::SeqCst) {
            self.drain(&mut pass);
        }
        result
    }

    /// How many passes have run. For the report.
    pub fn passes(&self) -> u64 {
        self.passes.load(Ordering::SeqCst)
    }
}

// Telling the pages, in order -------------------------------------------------------------------

/// The parts of the state that changed, by the names the pages use, each as a whole.
pub type Patch = Map<String, Value>;

/// Joins a later patch onto an earlier one: a part that is in both is the later one. Exact only
/// because every part of a patch is a whole part of the state (`diff` makes nothing else); a patch
/// that carried half a part would lose the other half here.
fn merge(into: &mut Patch, from: Patch) {
    into.extend(from);
}

#[derive(Default)]
struct Counts {
    /// Patches handed to the queue.
    queued: AtomicU64,
    /// Patches the publisher has taken out of it and passed on (merged ones count each).
    taken: AtomicU64,
    /// Messages sent: at most `taken`, fewer when patches were merged.
    emitted: AtomicU64,
}

/// The queue that carries patches to the pages, and the thread `wowos-state` that sends them.
///
/// Sending a message to a page from the main thread is done on the spot, from any other thread it is
/// queued behind the main thread's work, so two threads that tell the pages about the same part can
/// be heard in the wrong order. Here only this one thread ever sends, in the order the patches were
/// queued, and when the main thread is slow what has piled up is merged into one message.
pub struct Publisher {
    queue: Option<Sender<Patch>>,
    emit: Arc<dyn Fn(Patch) + Send + Sync>,
    counts: Arc<Counts>,
}

impl Publisher {
    /// Starts the thread. `emit` tells the pages. If the thread cannot be started the patches are sent
    /// by whoever made them, as they were before: in the right order only most of the time.
    pub fn start(emit: impl Fn(Patch) + Send + Sync + 'static) -> Publisher {
        let emit: Arc<dyn Fn(Patch) + Send + Sync> = Arc::new(emit);
        let counts = Arc::new(Counts::default());
        let (send, receive) = mpsc::channel();
        let (sender, tally) = (emit.clone(), counts.clone());
        let spawned = thread::Builder::new().name("wowos-state".into()).spawn(move || publish_all(&receive, &*sender, &tally));
        let queue = match spawned {
            Ok(_) => Some(send),
            Err(error) => {
                log::warn!("state: the publishing thread could not be started ({error}); changes are sent where they are made");
                None
            }
        };
        Publisher { queue, emit, counts }
    }

    /// Queues a patch. Called with the state lock held, which is what makes the queue's order the
    /// order of the changes. Gives the patch back when it has to be sent by the caller instead (no
    /// thread): to be sent once the lock is let go.
    fn send(&self, patch: Patch) -> Option<Patch> {
        let Some(queue) = &self.queue else { return Some(patch) };
        self.counts.queued.fetch_add(1, Ordering::SeqCst);
        match queue.send(patch) {
            Ok(()) => None,
            Err(failed) => {
                // The thread has gone: cannot happen before the process ends.
                self.counts.taken.fetch_add(1, Ordering::SeqCst);
                Some(failed.0)
            }
        }
    }

    fn emit_now(&self, patch: Patch) {
        (self.emit)(patch);
    }

    /// Patches queued, and messages sent. For the report.
    pub fn counts(&self) -> (u64, u64) {
        (self.counts.queued.load(Ordering::SeqCst), self.counts.emitted.load(Ordering::SeqCst))
    }

    /// Whether everything queued has been sent. For tests.
    #[cfg(test)]
    fn idle(&self) -> bool {
        self.counts.queued.load(Ordering::SeqCst) == self.counts.taken.load(Ordering::SeqCst)
    }
}

/// The publisher's thread: takes a patch, adds whatever else is waiting, sends the lot as one.
fn publish_all(queue: &Receiver<Patch>, emit: &(dyn Fn(Patch) + Send + Sync), counts: &Counts) {
    while let Ok(mut patch) = queue.recv() {
        let mut taken = 1;
        while let Ok(next) = queue.try_recv() {
            merge(&mut patch, next);
            taken += 1;
        }
        emit(patch);
        counts.emitted.fetch_add(1, Ordering::SeqCst);
        counts.taken.fetch_add(taken, Ordering::SeqCst);
    }
}

// The state ---------------------------------------------------------------------------------------

/// The state, and what happens to every change of it: told to the pages in order, and, for the
/// settings, written to disk. Apart from `Shared` so that it can be tested without a running program.
pub struct Store {
    state: Mutex<ShellState>,
    out: Publisher,
    saver: Arc<Saver>,
}

impl Store {
    pub fn new(state: ShellState, out: Publisher, saver: Arc<Saver>) -> Store {
        Store { state: Mutex::new(state), out, saver }
    }

    /// Reads from the state without copying it.
    pub fn with<R>(&self, read: impl FnOnce(&ShellState) -> R) -> R {
        read(&lock(&self.state))
    }

    pub fn state(&self) -> ShellState {
        lock(&self.state).clone()
    }

    pub fn settings(&self) -> Settings {
        lock(&self.state).settings.clone()
    }

    /// Has the settings written though nothing in them changed, so that a file is there. Under the state lock, like a change, so that it is
    /// handed over in order with the changes made before and after it. For the welcome, which is shown to a person once, and is
    /// remembered by the file: its absence is what a first run is, and a first run's own changes may not have made it yet.
    pub fn keep(&self) {
        let state = lock(&self.state);
        self.saver.submit(state.settings.clone());
    }

    /// The one place a change is made. Under the state lock: `change` is run, and what it changed is
    /// queued for the pages and, with `save` and a difference in the settings, for the disk. Nothing
    /// is queued when nothing changed.
    fn apply<R>(&self, change: impl FnOnce(&mut ShellState) -> R, save: bool) -> R {
        let (result, late) = {
            let mut state = lock(&self.state);
            let before = state.clone();
            let result = change(&mut state);
            if save && before.settings != state.settings {
                self.saver.submit(state.settings.clone());
            }
            let patch = diff(&before, &state);
            let late = if patch.is_empty() { None } else { self.out.send(patch) };
            (result, late)
        };
        if let Some(patch) = late {
            self.out.emit_now(patch);
        }
        result
    }

    /// Changes any part of the state. Not the way to change the settings (see `change_settings`,
    /// which also tidies them), but a change of them made here is written all the same: no door
    /// lets a setting change without the file following.
    pub fn update(&self, change: impl FnOnce(&mut ShellState)) {
        self.apply(change, true);
    }

    /// Changes the settings, tidies them, tells the pages and queues the write, in one step: two
    /// changes are told and written in the order they were made, and nothing is written when
    /// nothing changed. Whether the dock's pins or its folders changed is the answer.
    pub fn change_settings(&self, edit: impl FnOnce(&mut Settings)) -> bool {
        self.apply(
            |state| {
                let (pins, folders) = (state.settings.dock.pins.clone(), state.settings.folders.clone());
                edit(&mut state.settings);
                settings::sanitize(&mut state.settings);
                state.settings.dock.pins != pins || state.settings.folders != folders
            },
            true,
        )
    }

    /// Sets the pins to `pins` and, in the same update, the dock and the front app built from them,
    /// if the pins are still `expected`: the pages never see the new pins without the new dock. False,
    /// and nothing changed, when the pins are something else by now.
    fn apply_pins(&self, expected: &[String], pins: Vec<String>, dock: Vec<DockItem>, front: FrontApp) -> bool {
        self.apply(
            |state| {
                if state.settings.dock.pins != expected {
                    return false;
                }
                state.settings.dock.pins = pins;
                settings::sanitize(&mut state.settings);
                state.dock = dock;
                state.front = front;
                true
            },
            true,
        )
    }

    /// Patches queued and messages sent, and the saver's counts. For the report.
    pub fn flow(&self) -> Flow {
        let (queued, emitted) = self.out.counts();
        Flow { queued, emitted, writes: self.saver.writes(), pending: self.saver.pending(), failed: self.saver.failed() }
    }
}

/// What the state's publisher and saver have done. For the report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flow {
    pub queued: u64,
    pub emitted: u64,
    pub writes: u64,
    pub pending: bool,
    pub failed: bool,
}

/// The native handle of a surface's window, once it exists.
#[derive(Default)]
pub struct Handle(AtomicIsize);

impl Handle {
    pub fn set(&self, window: isize) {
        self.0.store(window, Ordering::Relaxed);
    }

    pub fn get(&self) -> Option<windows::Win32::Foundation::HWND> {
        match self.0.load(Ordering::Relaxed) {
            0 => None,
            raw => Some(wowos_shell::util::hwnd(raw)),
        }
    }
}

#[derive(Default)]
pub struct Windows {
    pub bar: Handle,
    pub dock: Handle,
    pub panel: Handle,
}

pub struct Shared {
    pub app: AppHandle,
    pub options: Options,
    pub labels: Labels,
    /// The state, and what happens to every change of it.
    store: Store,
    /// Writes the settings file. Shared with the store, which hands it every change; kept here for
    /// the exit, which has it write what waits, and for the report.
    pub saver: Arc<Saver>,
    /// What the tracker last saw.
    pub snapshot: Mutex<Snapshot>,
    /// Every app we have met, running or pinned, by id, and the folders that are kept in the dock. Icons and launching are looked up here.
    pub known: Arc<Mutex<HashMap<String, AppMeta>>>,
    /// The program each installed app's shortcut points at, by the app's id, as of the last read of
    /// the list. The icons need it to know which place a program is on before they ask Windows.
    targets: Arc<Mutex<HashMap<String, String>>>,
    /// Apps that were asked to start and have not shown a window yet.
    launching: Mutex<Vec<(String, Instant)>>,
    pub bin_full: AtomicBool,
    /// Set when the recycle bin has just been emptied, so that the look thread asks about it now and
    /// not when its pause is over.
    pub bin_recheck: AtomicBool,
    /// Wakes the look thread, which is the only thread that lays the surfaces out.
    pub nudge: Nudge,
    /// The dock and the front app are worked out again, one pass at a time.
    rebuilds: Coalesce,
    /// The displays, and where the bar and the dock are on each, as of the last look.
    pub screens: Mutex<Screens>,
    /// The display the dock was last called to, by its id (see `screens::arrangement`).
    pub dock_home: Mutex<Option<String>>,
    /// The display the dock has been put on, by its id, with all that its page draws there.
    pub dock_at: Mutex<Option<String>>,
    /// The edge of the display that the dock is to be put at. It follows the setting once the dock is out of view.
    pub dock_edge: Mutex<DockPosition>,
    pub windows: Windows,
    /// The menu bars of the displays other than the main one.
    pub bars: Bars,
    pub status: Mutex<Option<Watcher>>,
    pub glass: Glass,
    pub icons: Icons,
    pub panels: Panels,
    pub overlays: Overlays,
    /// All windows as pictures: what is in that overlay.
    pub overview: Overview,
    /// The windows of an app, shown above its icon in the dock.
    pub previews: Previews,
    /// Alt+Tab, when the person has switched it on: a sheet with an icon for each open app.
    pub switcher: Switcher,
    /// What is in the file that is selected in File Explorer.
    pub quick: Quick,
    pub pointer: Pointer,
    /// What is dragged onto the dock from other programs.
    pub drops: Drops,
    /// The taskbar, the room kept on screen, and the keys that open Search.
    pub desk: Desk,
    /// Files and folders found by name for Search, and the list of what was found.
    pub finder: Finder,
    /// The list in the panel at the icon of Downloads.
    pub newest: NewestFiles,
    /// The pictures of files that the pages ask for by a word: those of the newest files and of the one Search keeps in view.
    pub pictures: Pictures,
    /// What Search has been used to open, and how often, to put it higher next time.
    pub used: Used,
    /// The first app in view when the App Grid was last put away, by its id. Kept in memory only.
    pub grid_at: Mutex<Option<String>>,
    /// Wallpapers drawn by WowOS, and the pictures of the Wallpaper page.
    pub wallpapers: Wallpapers,
    /// The folder of pictures that the person chose for the wallpaper, on this computer.
    pub wallpaper_folder: PicturesFolder,
    /// The installed apps, and when the list was read.
    catalog: Mutex<(Arc<Vec<Entry>>, Option<Instant>)>,
    /// The list is being read again in the background.
    refreshing: AtomicBool,
    /// True when neither a settings file nor its last good copy existed at start: the first run on this computer.
    pub first_run: bool,
}

impl Shared {
    pub fn new(app: AppHandle, options: Options) -> Arc<Shared> {
        let settings_path = settings::default_path();
        let first_run = settings::never_saved(&settings_path);
        let known = Arc::new(Mutex::new(HashMap::new()));
        let targets = Arc::new(Mutex::new(HashMap::new()));
        let settings = settings::load(&settings_path);
        let dock_edge = settings.dock.position;
        let state = ShellState { settings, dock_edge, ..Default::default() };
        let told = app.clone();
        let out = Publisher::start(move |patch| {
            let _ = told.emit("shell://state", Value::Object(patch));
        });
        // The settings page learns that a write failed, or works again, from this event.
        let flipped = app.clone();
        // The pages learn which icons can be asked for again from this event: `{ "keys": [...] }`.
        let icons_told = app.clone();
        let saver = Saver::start(settings_path, move || {
            let _ = flipped.emit("info://changed", ());
        });
        let finder = Finder::new(Arc::new(AppPort::new(app.clone())));
        Arc::new(Shared {
            app,
            options,
            labels: Labels::default(),
            store: Store::new(state, out, saver.clone()),
            saver,
            snapshot: Mutex::new(Snapshot::default()),
            known: known.clone(),
            targets: targets.clone(),
            launching: Mutex::new(Vec::new()),
            bin_full: AtomicBool::new(false),
            bin_recheck: AtomicBool::new(false),
            nudge: Nudge::default(),
            rebuilds: Coalesce::default(),
            screens: Mutex::default(),
            dock_home: Mutex::default(),
            dock_at: Mutex::default(),
            dock_edge: Mutex::new(dock_edge),
            windows: Windows::default(),
            bars: Bars::default(),
            status: Mutex::new(None),
            glass: Glass::default(),
            icons: Icons::start(
                known,
                targets,
                Arc::new(move |keys| {
                    let _ = icons_told.emit("icons://changed", serde_json::json!({ "keys": keys }));
                }),
            ),
            panels: Panels::default(),
            overlays: Overlays::default(),
            overview: Overview::default(),
            newest: NewestFiles::default(),
            pictures: Pictures::default(),
            used: Used::default(),
            grid_at: Mutex::new(None),
            wallpapers: Wallpapers::default(),
            wallpaper_folder: PicturesFolder::default(),
            previews: Previews::default(),
            switcher: Switcher::default(),
            quick: Quick::default(),
            pointer: Pointer::default(),
            drops: Drops::default(),
            desk: Desk::default(),
            finder,
            catalog: Mutex::new((Arc::default(), None)),
            refreshing: AtomicBool::new(false),
            first_run,
        })
    }

    /// A copy of the whole state, for a surface that has just loaded.
    pub fn state(&self) -> ShellState {
        self.store.state()
    }

    pub fn settings(&self) -> Settings {
        self.store.settings()
    }

    /// Only the group of the wallpapers, which the wallpapers ask each second: so that the whole of the settings is not copied for it.
    pub fn wallpaper_settings(&self) -> wowos_shell::model::WallpaperSettings {
        self.store.with(|state| state.settings.wallpaper.clone())
    }

    /// The theme of Windows as the look thread last read it. The wallpapers ask each second, so it copies one value.
    pub fn theme(&self) -> Scheme {
        self.store.with(|state| state.appearance.theme)
    }

    /// What the glass of each kind of surface is to be right now, from the settings and from what Windows says. Asked by the look thread
    /// for the strips, and through [`Shared::pane`] by everything that opens.
    pub fn panes(&self) -> Panes {
        self.store.with(|state| Panes::of(&state.settings, state.appearance.theme, !state.appearance.reduce_transparency))
    }

    /// The pane of everything that opens apart from the bar and the dock: a panel, a menu, the previews, Quick Preview, Search. What
    /// opens keeps the pane it was opened with, and every later cut of its picture is made for that one.
    pub fn pane(&self) -> Pane {
        self.panes().rest()
    }

    /// Whether and when the dock hides itself, and how long it waits before it shows and before it hides. Asked many times a second, so it
    /// copies two small values and not the whole of the settings.
    pub fn dock_hiding(&self) -> (DockAutoHide, Pace) {
        self.store.with(|state| (state.settings.dock.auto_hide, Pace::of(&state.settings.dock)))
    }

    /// Whether the dock goes to the display it is called to with the pointer. Asked as often.
    pub fn dock_follows(&self) -> bool {
        self.store.with(|state| state.settings.dock.display == DockDisplay::Pointer)
    }

    /// The edge of the display that the dock is set to be on, and the one it has been put at. Asked as often.
    pub fn dock_edges(&self) -> (DockPosition, DockPosition) {
        self.store.with(|state| (state.settings.dock.position, state.dock_edge))
    }

    /// What the corners of a display do. Asked as often.
    pub fn corners(&self) -> CornerSettings {
        self.store.with(|state| state.settings.corners)
    }

    /// Whether an app's windows are shown when the pointer rests on its icon in the dock (`dock.previews`).
    pub fn previews_on(&self) -> bool {
        self.store.with(|state| state.settings.dock.previews)
    }

    /// Whether Alt+Tab opens the App Switcher and not Windows' own list (`overview.appSwitcher`).
    pub fn switcher_on(&self) -> bool {
        self.store.with(|state| state.settings.overview.app_switcher)
    }

    /// Whether Space shows the file that is selected in File Explorer (`general.quickPreview`).
    pub fn quick_preview_on(&self) -> bool {
        self.store.with(|state| state.settings.general.quick_preview)
    }

    /// How the person has arranged the App Grid.
    pub fn grid(&self) -> Vec<GridItem> {
        self.store.with(|state| state.settings.grid.clone())
    }

    /// How the App Grid looks (`appGrid.*`).
    pub fn app_grid(&self) -> AppGridSettings {
        self.store.with(|state| state.settings.app_grid.clone())
    }

    /// The apps the person has hidden from the App Grid, by id.
    pub fn grid_hidden(&self) -> Vec<String> {
        self.store.with(|state| state.settings.grid_hidden.clone())
    }

    /// Whether Search remembers what is opened from it (`search.learn`).
    pub fn learns(&self) -> bool {
        self.store.with(|state| state.settings.search.learn)
    }

    /// Whether Search may look for files and folders by name (`search.files`).
    pub fn files_on(&self) -> bool {
        self.store.with(|state| state.settings.search.files)
    }

    /// What the last reset changed, which `undo_settings` can take back.
    pub fn undo(&self) -> Option<wowos_shell::journal::Journal> {
        self.store.with(|state| state.settings.undo.clone())
    }

    /// Changes the state and tells every surface which top-level parts changed, in the order the
    /// changes were made. Not for the settings: those change through `change_settings` or
    /// `change_pins`, which have them written to disk too.
    pub fn update(&self, change: impl FnOnce(&mut ShellState)) {
        self.store.update(change);
    }

    /// The one way a setting changes. Changes, tidies, tells the pages and queues the write to disk,
    /// all while holding the state lock, so that two changes made on two threads are told and written
    /// in the order they were made. Nothing waits for the disk. Does nothing visible when nothing
    /// changed. If the change alters the pins or the folders, the dock is built again for them.
    pub fn change_settings(&self, edit: impl FnOnce(&mut Settings)) {
        if self.store.change_settings(edit) {
            self.rebuild();
        }
    }

    /// Has the settings file written now though nothing changed (`Store::keep`): after this a start is no first run.
    pub fn keep_settings(&self) {
        self.store.keep();
    }

    /// Whether the settings say WowOS starts at sign-in, as Windows' own list says it. It mirrors
    /// that list and is deliberately not written to the settings file: where the list is the truth, the
    /// file's copy is never read.
    pub fn mirror_start_at_login(&self, on: bool) {
        self.store.apply(|state| state.settings.general.start_at_login = on, false);
    }

    /// Changes the dock's pins as `decide` says, and in the same update builds the dock for them, so
    /// that the pages never see new pins with the old dock, and the dock is never published from older
    /// pins over newer ones. `decide` is given the pins as they are when it runs and answers the new
    /// list, `None` for no change (nothing is written), or why not. Returns whether anything changed.
    ///
    /// It waits for a rebuild that is in progress, so it is not for the main thread.
    pub fn change_pins(&self, decide: impl Fn(&[String]) -> Result<Option<Vec<String>>, String>) -> Result<bool, String> {
        self.rebuilds.exclusive(|| self.change_pins_held(&decide), || self.rebuild_pass())
    }

    /// Changes the folders that are kept in the dock as `decide` says from those that are there; none for no change. The dock is built for
    /// them, so it is not for the main thread.
    pub fn change_folders(&self, decide: impl FnOnce(&[KeptFolder]) -> Option<Vec<KeptFolder>>) {
        self.change_settings(|settings| {
            if let Some(folders) = decide(&settings.folders) {
                settings.folders = folders;
            }
        });
    }

    /// The folders that are kept in the dock.
    pub fn folders(&self) -> Vec<KeptFolder> {
        self.store.with(|state| state.settings.folders.clone())
    }

    /// The kept folder that the dock's item `id` stands for.
    pub fn folder(&self, id: &str) -> Option<KeptFolder> {
        self.store.with(|state| state.settings.folders.iter().find(|folder| folders::id_of(&folder.path) == id).cloned())
    }

    fn change_pins_held(&self, decide: &dyn Fn(&[String]) -> Result<Option<Vec<String>>, String>) -> Result<bool, String> {
        let _com = ComGuard::apartment();
        change_pins_with(
            || self.settings().dock.pins,
            // Folders that change meanwhile ask for another pass, which follows this one.
            |pins| self.build_dock(pins, &self.folders()),
            |expected, pins, dock, front| self.store.apply_pins(expected, pins, dock, front),
            decide,
        )
    }

    /// What the publisher and the saver have done. For the report.
    pub fn flow(&self) -> Flow {
        self.store.flow()
    }

    /// How many passes of `rebuild` have run. For the report.
    pub fn rebuild_passes(&self) -> u64 {
        self.rebuilds.passes()
    }

    /// Tells the browser engine whether a surface can be seen. One it believes hidden stops
    /// drawing and lets go of the memory it draws with, which is most of what a surface costs.
    /// This is separate from the window itself being shown, which is done natively.
    pub fn engine_visible(&self, label: &str, visible: bool) {
        if let Some(window) = self.app.get_webview_window(label) {
            let webview: &tauri::Webview = window.as_ref();
            let done = if visible { webview.show() } else { webview.hide() };
            if let Err(error) = done {
                log::warn!("{label}: engine visibility not changed: {error}");
            }
        }
    }

    /// The installed apps. Read again if the list is older than `max_age_secs`. Reading takes
    /// about a second and needs COM, which this sets up for the calling thread if need be.
    pub fn catalog(&self, max_age_secs: u64) -> Arc<Vec<Entry>> {
        {
            let held = lock(&self.catalog);
            if held.1.is_some_and(|at| at.elapsed().as_secs() < max_age_secs) {
                return held.0.clone();
            }
        }
        let _com = wowos_shell::com::ComGuard::apartment();
        let fresh = Arc::new(catalog::installed());
        apps::set_known(fresh.iter().map(|e| e.id.clone()), catalog::aliases(&fresh));
        *lock(&self.targets) = fresh.iter().filter_map(|e| Some((e.id.clone(), e.target.clone()?))).collect();
        *lock(&self.catalog) = (fresh.clone(), Some(Instant::now()));
        fresh
    }

    /// The installed apps as last read, at once. If that was a while ago the list is read again in
    /// the background, and `apps://changed` tells the interface when it turns out different.
    pub fn apps(self: &Arc<Self>) -> Arc<Vec<Entry>> {
        let (list, stale) = {
            let held = lock(&self.catalog);
            (held.0.clone(), held.1.is_none_or(|at| at.elapsed().as_secs() >= CATALOG_FRESH_SECS))
        };
        if stale && !self.refreshing.swap(true, Ordering::AcqRel) {
            let shared = self.clone();
            let before = list.clone();
            let spawned = thread::Builder::new().name("wowos-apps".into()).spawn(move || {
                let fresh = shared.catalog(0);
                shared.refreshing.store(false, Ordering::Release);
                if *fresh != *before {
                    let _ = shared.app.emit("apps://changed", ());
                }
            });
            if let Err(error) = spawned {
                // The list is as it was; the next ask tries again.
                self.refreshing.store(false, Ordering::Release);
                log::warn!("could not start a thread for reading the list of apps: {error}");
            }
        }
        list
    }

    /// The installed-apps entry for an id, from the list as last read.
    pub fn listed(&self, id: &str) -> Option<Entry> {
        lock(&self.catalog).0.iter().find(|e| e.id == id).cloned()
    }

    /// What we know about an app, working it out from its id if we have not met it.
    pub fn describe(&self, id: &str) -> AppMeta {
        if let Some(meta) = lock(&self.known).get(id) {
            return meta.clone();
        }
        // An id is either a program's full path or an identifier the app registered with Windows.
        let is_path = id.contains('\\') || id.contains('/');
        let (aumid, exe) = if is_path { (None, Some(id.to_owned())) } else { (Some(id.to_owned()), None) };
        // A development build keeps a pinned test path (one that holds a test word of the icons) from
        // being asked about at all, as it keeps it from the icon lookup.
        let name = self
            .listed(id)
            .map(|e| e.name)
            .or_else(|| if crate::icons::hooked_text(id) { None } else { apps::display_name(aumid.as_deref(), exe.as_deref()) })
            .unwrap_or_else(|| apps::file_stem(id));
        let meta = AppMeta { id: id.to_owned(), name, aumid, exe, elevated: false };
        lock(&self.known).insert(id.to_owned(), meta.clone());
        meta
    }

    /// Whether the installed-apps list, as last read, has an entry for `id`.
    pub fn is_listed(&self, id: &str) -> bool {
        lock(&self.catalog).0.iter().any(|e| e.id == id)
    }

    /// Whether the dock shows an item with this id now.
    pub fn in_dock(&self, id: &str) -> bool {
        self.store.with(|state| state.dock.iter().any(|item| item.id() == id))
    }

    /// The app with this id as the dock shows it, if it does.
    pub fn dock_app(&self, id: &str) -> Option<DockApp> {
        self.store.with(|state| {
            state.dock.iter().find_map(|item| match item {
                DockItem::App(app) if app.id == id => Some(app.clone()),
                _ => None,
            })
        })
    }

    /// Whether an app id is one the shell knows: running now, pinned, or installed. A page may only
    /// name such an app: it is everything the dock, Search and the App Grid ever offer, so nothing
    /// they show is refused, and a made-up id (a program path, an address) is. The three lists are
    /// looked at one after the other, never together.
    pub fn knows_app(&self, id: &str) -> bool {
        app_is_known(
            id,
            || is_running_in(&lock(&self.snapshot), id),
            || self.store.with(|state| is_pinned_in(&state.settings.dock.pins, id)),
            || self.is_listed(id),
        )
    }

    /// Whether the icon protocol may look up `key`: one of the dock's own pictures, an app met
    /// before, an app the shell knows, or one that has sound while the Control Hub lists those. Anything
    /// else (a path, a share, an address) gets a stand-in, so that a page cannot make the shell read
    /// arbitrary places for pictures.
    pub fn icon_allowed(&self, key: &str) -> bool {
        crate::icons::is_special(key)
            || lock(&self.known).contains_key(key)
            || self.knows_app(key)
            || self.store.with(|state| has_sound_in(&state.status, key))
    }

    /// Marks `id` as starting, as one check and one change under one lock, so that two clicks that
    /// arrive on two threads at once cannot both go on to start it. False when it is already
    /// starting (started less than `LAUNCH_PATIENCE_SECS` ago and no window yet): the caller must
    /// then not start it again.
    pub fn begin_launch(&self, id: &str) -> bool {
        begin_in(&mut lock(&self.launching), id, Instant::now(), Duration::from_secs(LAUNCH_PATIENCE_SECS))
    }

    /// Forgets a start that failed, so that the icon stops bouncing at once and the next click
    /// tries again.
    pub fn cancel_launch(&self, id: &str) {
        lock(&self.launching).retain(|(known, _)| known != id);
    }

    /// How many apps have been asked to start and have no window yet. For the report.
    pub fn launching_count(&self) -> usize {
        lock(&self.launching).len()
    }

    /// Forgets launches that have gone on too long. Returns whether any were forgotten.
    pub fn expire_launching(&self) -> bool {
        let mut launching = lock(&self.launching);
        let before = launching.len();
        launching.retain(|(_, since)| since.elapsed().as_secs() < LAUNCH_PATIENCE_SECS);
        launching.len() != before
    }

    /// Works out the dock and the front app again from what the tracker last saw, and from the pins and the folders.
    ///
    /// Every writer of those inputs calls this after writing, and it is a coalescing runner: it asks
    /// for a pass and, if no one else is running passes, runs them until none is asked for; if
    /// someone is, it returns at once and that one will see the request. A caller never waits for a
    /// pass another thread is running, and the last pass always reads the newest inputs.
    pub fn rebuild(&self) {
        self.rebuilds.run(|| self.rebuild_pass());
    }

    /// One pass: reads the inputs afresh and publishes the dock and the front app built from them.
    fn rebuild_pass(&self) {
        let _com = ComGuard::apartment();
        let Settings { dock: DockSettings { pins, .. }, folders, .. } = self.settings();
        let (dock, front) = self.build_dock(&pins, &folders);
        let mut stale = false;
        self.update(|state| {
            // Pins or folders that changed while the dock was being built: it is not the dock to show.
            if state.settings.dock.pins == pins && state.settings.folders == folders {
                state.dock = dock;
                state.front = front;
            } else {
                stale = true;
            }
        });
        if stale {
            self.rebuilds.want();
        }
    }

    /// The dock and the front app for `pins` and these folders, from what the tracker last saw.
    fn build_dock(&self, pins: &[String], kept: &[KeptFolder]) -> (Vec<DockItem>, FrontApp) {
        let snapshot = lock(&self.snapshot).clone();
        // Ids that stand for a process (`pid:`) come and go with it. Once its windows are gone it is
        // not kept in the map of apps met, nor its pictures in the icon cache, which would only grow.
        let live: HashSet<&str> = snapshot.apps.iter().map(|app| app.meta.id.as_str()).collect();
        {
            let mut known = lock(&self.known);
            for app in &snapshot.apps {
                known.insert(app.meta.id.clone(), app.meta.clone());
            }
            known.retain(|id, _| crate::icons::keep_id(id, |id| live.contains(id)) && !folders::is_id(id));
            // By this the icons know whose picture a kept folder has.
            known.extend(kept.iter().map(|folder| {
                let id = folders::id_of(&folder.path);
                (id.clone(), AppMeta { id, name: folder.name.clone(), aumid: None, exe: Some(folder.path.clone()), elevated: false })
            }));
        }
        self.icons.forget_pids(|id| live.contains(id));
        let launching: Vec<String> = {
            let mut launching = lock(&self.launching);
            // An app that now has a window has finished starting.
            launching.retain(|(id, _)| !snapshot.apps.iter().any(|a| &a.meta.id == id));
            launching.iter().map(|(id, _)| id.clone()).collect()
        };
        let dock = dock_model::dock(pins, kept, &snapshot, &launching, self.bin_full.load(Ordering::Relaxed), &self.labels, |id| {
            self.describe(id)
        });
        let front = dock_model::front(&snapshot, &self.labels);
        (dock, front)
    }
}

/// How often a change of the pins is tried again when the pins changed under it.
const PIN_ATTEMPTS: usize = 5;

/// The steps of a change of the pins, with the reading, the building and the publishing given: ask
/// `decide` what the pins are to become, from the pins as they are now; build the dock for them
/// with no lock held; publish pins and dock together only if the pins are still what `decide` saw. If
/// they are not, begin again, so that the answer is always worked out from the newest pins. Nothing
/// else builds the dock while this runs (the caller holds the rebuild runner), so the pins can only
/// change under a plain change of the settings, which no command does with them: the repeat is for
/// that, and is bounded.
fn change_pins_with(
    read: impl Fn() -> Vec<String>,
    build: impl Fn(&[String]) -> (Vec<DockItem>, FrontApp),
    publish: impl Fn(&[String], Vec<String>, Vec<DockItem>, FrontApp) -> bool,
    decide: &dyn Fn(&[String]) -> Result<Option<Vec<String>>, String>,
) -> Result<bool, String> {
    for _ in 0..PIN_ATTEMPTS {
        let basis = read();
        let Some(wanted) = decide(&basis)? else { return Ok(false) };
        let pins = tidy_pins(wanted);
        if pins == basis {
            return Ok(false);
        }
        let (dock, front) = build(&pins);
        if publish(&basis, pins, dock, front) {
            return Ok(true);
        }
    }
    Err("the dock's pins were changed while this change was being made; try again".into())
}

/// Pins as the settings may hold them: tidied the way every change of the settings tidies them.
fn tidy_pins(pins: Vec<String>) -> Vec<String> {
    let mut scratch = Settings::default();
    scratch.dock.pins = pins;
    settings::sanitize(&mut scratch);
    scratch.dock.pins
}

/// The top-level parts of the state that differ, by the names the interface uses.
fn diff(before: &ShellState, after: &ShellState) -> Map<String, Value> {
    let mut patch = Map::new();
    macro_rules! part {
        ($field:ident) => {
            part!($field, stringify!($field))
        };
        // For a field whose name in the interface differs from its name here.
        ($field:ident, $name:expr) => {
            if before.$field != after.$field
                && let Ok(value) = serde_json::to_value(&after.$field)
            {
                patch.insert($name.to_owned(), value);
            }
        };
    }
    part!(displays);
    part!(front);
    part!(dock);
    part!(dock_hidden, "dockHidden");
    part!(dock_edge, "dockEdge");
    part!(status);
    part!(glass);
    part!(appearance);
    part!(settings);
    patch
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_parts_are_sent() {
        let before = ShellState::default();
        let mut after = before.clone();
        assert!(diff(&before, &after).is_empty());
        after.status.volume.level = 0.5;
        after.settings.dock.size = 64;
        let patch = diff(&before, &after);
        let mut keys: Vec<&str> = patch.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["settings", "status"]);
        assert_eq!(patch["settings"]["dock"]["size"], 64);
    }

    // One launch at a time ----------------------------------------------------------------------

    const PATIENCE: Duration = Duration::from_secs(12);

    fn started(id: &str, at: Instant) -> Vec<(String, Instant)> {
        vec![(id.to_owned(), at)]
    }

    #[test]
    fn an_app_started_a_moment_ago_is_starting() {
        let t = Instant::now();
        let list = started("a", t);
        assert!(is_starting(&list, "a", t, PATIENCE), "at the very moment");
        assert!(is_starting(&list, "a", t + Duration::from_secs(5), PATIENCE));
        assert!(is_starting(&list, "a", t + Duration::from_millis(11_999), PATIENCE));
    }

    #[test]
    fn an_app_that_has_taken_too_long_is_not_starting_any_more() {
        let t = Instant::now();
        let list = started("a", t);
        assert!(!is_starting(&list, "a", t + PATIENCE, PATIENCE), "exactly the patience: over");
        assert!(!is_starting(&list, "a", t + Duration::from_secs(13), PATIENCE));
        assert!(!is_starting(&list, "a", t + Duration::from_secs(3600), PATIENCE));
    }

    #[test]
    fn another_app_or_an_empty_list_is_not_starting() {
        let t = Instant::now();
        assert!(!is_starting(&started("a", t), "b", t, PATIENCE));
        assert!(!is_starting(&started("a", t), "", t, PATIENCE));
        assert!(!is_starting(&[], "a", t, PATIENCE));
        assert!(!is_starting(&[], "", t, PATIENCE));
    }

    #[test]
    fn a_start_that_seems_to_lie_ahead_counts_as_now() {
        let t = Instant::now();
        let list = started("a", t + Duration::from_secs(1));
        assert!(is_starting(&list, "a", t, PATIENCE));
    }

    #[test]
    fn only_the_entry_of_the_id_asked_about_decides() {
        let t = Instant::now();
        let list = vec![("old".to_owned(), t), ("new".to_owned(), t + Duration::from_secs(10))];
        let now = t + Duration::from_secs(13);
        assert!(!is_starting(&list, "old", now, PATIENCE));
        assert!(is_starting(&list, "new", now, PATIENCE));
    }

    #[test]
    fn a_second_start_of_the_same_app_is_refused_until_the_first_is_over() {
        let t = Instant::now();
        let mut list = Vec::new();
        assert!(begin_in(&mut list, "a", t, PATIENCE));
        assert!(!begin_in(&mut list, "a", t + Duration::from_secs(1), PATIENCE), "a click a second later");
        assert!(begin_in(&mut list, "b", t + Duration::from_secs(1), PATIENCE), "another app is its own matter");
        assert!(!begin_in(&mut list, "a", t + Duration::from_secs(11), PATIENCE));
        // After the patience a start that has gone nowhere is replaced, not added next to.
        assert!(begin_in(&mut list, "a", t + Duration::from_secs(13), PATIENCE));
        assert_eq!(list.iter().filter(|(id, _)| id == "a").count(), 1);
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn a_start_that_failed_and_was_forgotten_can_be_tried_again_at_once() {
        let t = Instant::now();
        let mut list = Vec::new();
        assert!(begin_in(&mut list, "a", t, PATIENCE));
        list.retain(|(known, _)| known != "a");
        assert!(begin_in(&mut list, "a", t + Duration::from_millis(5), PATIENCE));
    }

    #[test]
    fn of_many_clicks_at_the_same_moment_on_many_threads_exactly_one_starts_the_app() {
        for _ in 0..50 {
            let list = Arc::new(Mutex::new(Vec::new()));
            let now = Instant::now();
            let winners: usize = (0..8)
                .map(|_| {
                    let list = list.clone();
                    thread::spawn(move || begin_in(&mut lock(&list), "a", now, PATIENCE))
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|handle| usize::from(handle.join().unwrap()))
                .sum();
            assert_eq!(winners, 1);
        }
    }

    // Which apps a page may name ----------------------------------------------------------------

    fn app(id: &str) -> wowos_shell::tracker::AppSnapshot {
        wowos_shell::tracker::AppSnapshot {
            meta: AppMeta { id: id.to_owned(), name: format!("name of {id}"), aumid: None, exe: None, elevated: false },
            attention: false,
            windows: Vec::new(),
        }
    }

    fn snapshot(ids: &[&str]) -> Snapshot {
        Snapshot { apps: ids.iter().map(|id| app(id)).collect(), ..Snapshot::default() }
    }

    fn pins(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    /// The gate as `knows_app` builds it, over made-up lists.
    fn known(id: &str, running: &[&str], pinned: &[&str], installed: &[&str]) -> bool {
        let snapshot = snapshot(running);
        let pins = pins(pinned);
        app_is_known(id, || is_running_in(&snapshot, id), || is_pinned_in(&pins, id), || installed.contains(&id))
    }

    #[test]
    fn an_app_that_has_sound_may_have_its_picture_while_the_list_is_shown() {
        use wowos_shell::model::{AppSound, SoundDetails};
        let app = AppSound { id: r"c:\tools\player.exe".into(), name: "Player".into(), level: 1.0, muted: false, playing: true };
        let mut status = SystemStatus { sound: Some(SoundDetails { outputs: Vec::new(), apps: vec![app] }), ..SystemStatus::default() };
        assert!(has_sound_in(&status, r"c:\tools\player.exe"));
        assert!(!has_sound_in(&status, r"c:\tools\other.exe") && !has_sound_in(&status, "Player"));
        status.sound = None;
        assert!(!has_sound_in(&status, r"c:\tools\player.exe"), "the hub is closed");
    }

    #[test]
    fn a_running_a_pinned_and_an_installed_app_are_known() {
        assert!(known("run", &["run"], &[], &[]));
        assert!(known("pin", &[], &["pin"], &[]));
        assert!(known("inst", &[], &[], &["inst"]));
        assert!(known(r"C:\Tools\a.exe", &[], &[r"C:\Tools\a.exe"], &[]), "a pinned program path");
    }

    #[test]
    fn an_id_in_none_of_the_three_lists_is_not_known() {
        assert!(!known("nope", &["run"], &["pin"], &["inst"]));
        assert!(!known(r"C:\Windows\System32\cmd.exe", &["run"], &["pin"], &["inst"]));
        assert!(!known("https://example.com", &["run"], &["pin"], &["inst"]));
        assert!(!known(r"\\server\share\a.exe", &[], &[], &[]));
    }

    #[test]
    fn an_empty_id_is_never_known() {
        assert!(!known("", &[""], &[""], &[""]));
        assert!(!known("", &[], &[], &[]));
    }

    #[test]
    fn the_ids_must_match_whole_and_exactly() {
        assert!(!known("run", &["running"], &["pinned"], &["installed"]));
        assert!(!known("RUN", &["run"], &["run"], &["run"]), "ids are compared as written");
        assert!(!known("run ", &["run"], &["run"], &["run"]));
    }

    #[test]
    fn a_source_is_not_asked_when_an_earlier_one_has_answered() {
        let asked = std::cell::Cell::new(0);
        let yes = |count: &std::cell::Cell<i32>| {
            count.set(count.get() + 1);
            true
        };
        assert!(app_is_known("a", || yes(&asked), || yes(&asked), || yes(&asked)));
        assert_eq!(asked.get(), 1);
        asked.set(0);
        assert!(app_is_known("a", || false, || yes(&asked), || yes(&asked)));
        assert_eq!(asked.get(), 1);
        asked.set(0);
        assert!(!app_is_known("", || yes(&asked), || yes(&asked), || yes(&asked)));
        assert_eq!(asked.get(), 0, "an empty id asks nobody");
    }

    // Joining patches ---------------------------------------------------------------------------

    fn patch(value: Value) -> Patch {
        match value {
            Value::Object(map) => map,
            other => panic!("not an object: {other}"),
        }
    }

    #[test]
    fn a_later_part_replaces_an_earlier_one_whole_and_other_parts_stay() {
        let mut into = patch(serde_json::json!({ "dock": [1], "status": { "a": 1, "b": 2 } }));
        merge(&mut into, patch(serde_json::json!({ "dock": [2, 3], "settings": { "x": 1 }, "status": { "a": 9, "b": 2 } })));
        assert_eq!(into["dock"], serde_json::json!([2, 3]));
        assert_eq!(into["status"], serde_json::json!({ "a": 9, "b": 2 }), "the whole part, not a mix of the two");
        assert_eq!(into["settings"], serde_json::json!({ "x": 1 }));
        assert_eq!(into.len(), 3);
    }

    #[test]
    fn merging_in_order_gives_what_sending_each_in_order_would_have_left() {
        // What a page holds after the patches one by one is what it holds after their merge.
        let states: Vec<Patch> = (0..20)
            .map(|n| patch(serde_json::json!({ "dock": [n], "front": { "name": format!("n{n}") }, "status": n % 3 })))
            .collect();
        let mut one_by_one = Patch::new();
        for next in states.iter().cloned() {
            one_by_one.extend(next);
        }
        let mut merged = states[0].clone();
        for next in states.iter().skip(1).cloned() {
            merge(&mut merged, next);
        }
        assert_eq!(merged, one_by_one);
    }

    // Waking a thread ---------------------------------------------------------------------------

    #[test]
    fn a_poke_before_the_wait_is_kept_and_used_up_by_it() {
        let nudge = Nudge::default();
        nudge.poke();
        nudge.poke();
        let began = Instant::now();
        assert!(nudge.wait(Duration::from_secs(5)), "poked");
        assert!(began.elapsed() < Duration::from_secs(2), "returned at once");
        assert!(!nudge.wait(Duration::from_millis(20)), "pokes before the wait count as one, and it is used up");
    }

    #[test]
    fn a_wait_nobody_pokes_ends_by_itself_after_its_pause() {
        let nudge = Nudge::default();
        let began = Instant::now();
        assert!(!nudge.wait(Duration::from_millis(40)));
        assert!(began.elapsed() >= Duration::from_millis(30));
        assert!(!nudge.wait(Duration::ZERO));
    }

    #[test]
    fn a_poke_from_another_thread_wakes_a_long_wait() {
        let nudge = Arc::new(Nudge::default());
        let poker = nudge.clone();
        let handle = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            poker.poke();
        });
        let began = Instant::now();
        assert!(nudge.wait(Duration::from_secs(30)));
        assert!(began.elapsed() < Duration::from_secs(10));
        handle.join().unwrap();
    }

    // One run of a job at a time ----------------------------------------------------------------

    #[test]
    fn a_request_made_during_a_pass_is_served_by_the_next_pass() {
        let runner = Coalesce::default();
        let mut seen = Vec::new();
        let mut asked_again = false;
        runner.run(|| {
            seen.push("pass");
            if !asked_again {
                asked_again = true;
                runner.want();
            }
        });
        assert_eq!(seen, ["pass", "pass"]);
        assert_eq!(runner.passes(), 2);
    }

    #[test]
    fn a_request_made_while_another_thread_runs_a_pass_returns_at_once_and_is_not_lost() {
        let runner = Arc::new(Coalesce::default());
        let (started, release) = (Arc::new((Mutex::new(false), Condvar::new())), Arc::new((Mutex::new(false), Condvar::new())));
        let passes = Arc::new(AtomicU64::new(0));
        let (r, st, rel, count) = (runner.clone(), started.clone(), release.clone(), passes.clone());
        let slow = thread::spawn(move || {
            r.run(|| {
                if count.fetch_add(1, Ordering::SeqCst) == 0 {
                    *lock(&st.0) = true;
                    st.1.notify_all();
                    let held = lock(&rel.0);
                    let _ = rel.1.wait_timeout_while(held, Duration::from_secs(10), |open| !*open);
                }
            });
        });
        {
            let held = lock(&started.0);
            let _ = started.1.wait_timeout_while(held, Duration::from_secs(10), |up| !*up);
        }
        // The first pass is held open. Asking now must not wait for it.
        let began = Instant::now();
        let count = passes.clone();
        runner.run(|| {
            count.fetch_add(100, Ordering::SeqCst);
        });
        assert!(began.elapsed() < Duration::from_secs(5), "returned without waiting for the pass in progress");
        assert_eq!(passes.load(Ordering::SeqCst), 1, "and ran nothing of its own");
        *lock(&release.0) = true;
        release.1.notify_all();
        slow.join().unwrap();
        // The runner saw the request and ran one more pass (counted by the runner's closure: +1).
        assert_eq!(passes.load(Ordering::SeqCst), 2, "the request was served by the running thread");
        assert_eq!(runner.passes(), 2);
    }

    #[test]
    fn many_requests_from_many_threads_end_with_the_newest_inputs_published_and_none_lost() {
        // The shape of `rebuild`: the inputs are changed, then a pass is asked for; each pass reads
        // the inputs afresh and publishes what it made, slowly. Whatever the interleaving, after the
        // last request has returned the published result is the one made from the last input.
        for round in 0..20 {
            let rig = rig(&format!("coalesce-{round}"));
            let runner = Arc::new(Coalesce::default());
            let inputs = Arc::new(Mutex::new(0u64));
            let in_pass = Arc::new(AtomicBool::new(false));
            let overlapped = Arc::new(AtomicBool::new(false));
            let store = rig.store.clone();
            let threads: Vec<_> = (0..6u64)
                .map(|t| {
                    let (runner, inputs, in_pass, overlapped, store) =
                        (runner.clone(), inputs.clone(), in_pass.clone(), overlapped.clone(), store.clone());
                    thread::spawn(move || {
                        for n in 0..25u64 {
                            *lock(&inputs) = t * 1000 + n;
                            runner.run(|| {
                                if in_pass.swap(true, Ordering::SeqCst) {
                                    overlapped.store(true, Ordering::SeqCst);
                                }
                                let read = *lock(&inputs);
                                if read % 7 == 0 {
                                    thread::yield_now();
                                }
                                store.update(|state| state.front.name = format!("built from {read}"));
                                in_pass.store(false, Ordering::SeqCst);
                            });
                        }
                    })
                })
                .collect();
            for handle in threads {
                handle.join().unwrap();
            }
            assert!(!overlapped.load(Ordering::SeqCst), "two passes ran at once");
            let last = *lock(&inputs);
            assert_eq!(store.state().front.name, format!("built from {last}"), "round {round}");
            assert!(runner.passes() >= 1 && runner.passes() <= 150, "passes: {}", runner.passes());
            wait_idle(&store);
            // And what the pages were last told is that same result.
            let heard = lock(&rig.heard).clone();
            let told = heard.iter().rev().find_map(|p| p.get("front")).and_then(|front| front["name"].as_str()).map(str::to_owned);
            assert_eq!(told, Some(format!("built from {last}")), "round {round}: the pages' last word");
        }
    }

    #[test]
    fn work_that_must_not_overlap_a_pass_waits_for_the_pass_in_progress() {
        let runner = Arc::new(Coalesce::default());
        let events = Arc::new(Mutex::new(Vec::new()));
        let (started, release) = (Arc::new((Mutex::new(false), Condvar::new())), Arc::new((Mutex::new(false), Condvar::new())));
        let (r, ev, st, rel) = (runner.clone(), events.clone(), started.clone(), release.clone());
        let slow = thread::spawn(move || {
            r.run(|| {
                lock(&ev).push("pass begins");
                *lock(&st.0) = true;
                st.1.notify_all();
                let held = lock(&rel.0);
                let _ = rel.1.wait_timeout_while(held, Duration::from_secs(10), |open| !*open);
                lock(&ev).push("pass ends");
            });
        });
        {
            let held = lock(&started.0);
            let _ = started.1.wait_timeout_while(held, Duration::from_secs(10), |up| !*up);
        }
        let (r, ev) = (runner.clone(), events.clone());
        let exclusive = thread::spawn(move || {
            r.exclusive(
                || {
                    lock(&ev).push("work");
                    7
                },
                || lock(&ev).push("pass after the work"),
            )
        });
        thread::sleep(Duration::from_millis(50));
        assert_eq!(*lock(&events), ["pass begins"], "the work waits while a pass runs");
        *lock(&release.0) = true;
        release.1.notify_all();
        slow.join().unwrap();
        assert_eq!(exclusive.join().unwrap(), 7);
        assert_eq!(*lock(&events), ["pass begins", "pass ends", "work"]);
    }

    #[test]
    fn requests_made_during_exclusive_work_are_served_when_it_is_done() {
        let runner = Coalesce::default();
        let mut passes = 0;
        let answer = runner.exclusive(
            || {
                // A rebuild asked for while the work runs: it returns at once (the lock is ours).
                runner.want();
                "done"
            },
            || passes += 1,
        );
        assert_eq!(answer, "done");
        assert_eq!(passes, 1);
    }

    // The way a change travels --------------------------------------------------------------------

    struct Rig {
        store: Arc<Store>,
        heard: Arc<Mutex<Vec<Patch>>>,
        saver: Arc<Saver>,
        path: std::path::PathBuf,
        dir: std::path::PathBuf,
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn rig(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-store-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        let heard = Arc::new(Mutex::new(Vec::new()));
        let sink = heard.clone();
        let out = Publisher::start(move |patch| lock(&sink).push(patch));
        let saver = Saver::start(path.clone(), || {});
        Rig { store: Arc::new(Store::new(ShellState::default(), out, saver.clone())), heard, saver, path, dir }
    }

    fn wait_idle(store: &Store) {
        let limit = Instant::now() + Duration::from_secs(10);
        while !store.out.idle() {
            assert!(Instant::now() < limit, "the publisher did not catch up");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_change_is_told_to_the_pages_and_nothing_is_told_when_nothing_changed() {
        let rig = rig("told");
        rig.store.update(|state| state.status.volume.level = 0.5);
        rig.store.update(|state| state.status.volume.level = 0.5);
        wait_idle(&rig.store);
        let heard = lock(&rig.heard).clone();
        assert_eq!(heard.len(), 1, "the second update changed nothing");
        assert_eq!(heard[0].keys().collect::<Vec<_>>(), ["status"]);
    }

    #[test]
    fn a_setting_changes_is_told_and_is_written_once_in_a_while_with_the_last_value() {
        let rig = rig("written");
        for size in 30..60 {
            assert!(!rig.store.change_settings(|settings| settings.dock.size = size));
        }
        wait_idle(&rig.store);
        assert!(rig.saver.finish(Duration::from_secs(10)));
        assert!(rig.saver.writes() >= 1 && rig.saver.writes() < 30, "gathered: {} writes for 30 changes", rig.saver.writes());
        assert_eq!(settings::load(&rig.path).dock.size, 59, "the file holds the last change");
        let told = lock(&rig.heard).iter().rev().find_map(|p| p.get("settings")).cloned().unwrap();
        assert_eq!(told["dock"]["size"], 59);
    }

    #[test]
    fn a_change_that_changes_nothing_writes_nothing() {
        let rig = rig("nothing");
        let size = rig.store.settings().dock.size;
        assert!(!rig.store.change_settings(|settings| settings.dock.size = size));
        assert!(!rig.saver.pending());
        assert!(rig.saver.finish(Duration::from_secs(10)));
        assert_eq!(rig.saver.writes(), 0);
        assert!(!rig.path.exists(), "no file was made");
        assert!(lock(&rig.heard).is_empty());
    }

    #[test]
    fn several_settings_changed_in_one_step_are_one_message_and_one_write() {
        let rig = rig("batch");
        rig.store.change_settings(|settings| {
            for (path, value) in [("dock.size", serde_json::json!(70)), ("bar.height", serde_json::json!(31)), ("hub.look", serde_json::json!("rings"))] {
                settings::apply(settings, path, value).unwrap();
            }
        });
        wait_idle(&rig.store);
        let heard = lock(&rig.heard).clone();
        assert_eq!(heard.len(), 1, "one message for the three");
        let told = &heard[0]["settings"];
        assert_eq!((&told["dock"]["size"], &told["bar"]["height"], &told["hub"]["look"]), (&70.into(), &31.into(), &"rings".into()));
        assert!(rig.saver.finish(Duration::from_secs(10)));
        assert_eq!(rig.saver.writes(), 1, "one write for the three");
        let loaded = settings::load(&rig.path);
        assert_eq!((loaded.dock.size, loaded.bar.height, loaded.hub.look), (70, 31, wowos_shell::model::HubLook::Rings));
    }

    #[test]
    fn what_a_reset_can_take_back_is_written_beside_the_settings_and_no_page_is_told_of_it() {
        let rig = rig("reset");
        rig.store.change_settings(|settings| settings.dock.size = 72);
        rig.store.change_settings(|settings| wowos_shell::journal::reset(settings, &["dock.size".to_owned()]).unwrap());
        assert_eq!(rig.store.settings().dock.size, 48);
        wait_idle(&rig.store);
        for patch in lock(&rig.heard).iter() {
            assert!(patch["settings"].get("undo").is_none(), "the pages are told the settings, which do not hold it");
        }
        assert!(rig.saver.finish(Duration::from_secs(10)));
        // After a restart it is still there, and taking it back puts the size back.
        let mut restarted = settings::load(&rig.path);
        assert_eq!(restarted.dock.size, 48);
        assert_eq!(restarted.undo.as_ref().map(|journal| journal.names()), Some(vec!["dock.size".to_owned()]));
        wowos_shell::journal::undo(&mut restarted);
        assert_eq!((restarted.dock.size, restarted.undo), (72, None));
    }

    #[test]
    fn pins_set_through_the_settings_are_tidied_too() {
        let rig = rig("tidied");
        rig.store.change_settings(|settings| settings.dock.pins = vec!["a".into(), "a".into(), "a".into()]);
        assert_eq!(rig.store.settings().dock.pins, ["a"], "tidied: none twice");
    }

    #[test]
    fn folders_that_change_ask_for_another_dock_and_are_written() {
        let rig = rig("folders");
        let keep = |path: &str| {
            let folder = KeptFolder { path: path.into(), name: "Work".into() };
            rig.store.change_settings(|settings| settings.folders = vec![folder])
        };
        assert!(keep(r"D:\Work"), "the dock is to be built for it");
        assert!(!keep(r"D:\Work"), "it is there already");
        assert!(!keep("Work") || rig.store.settings().folders.is_empty(), "no full path");
        assert!(rig.saver.finish(Duration::from_secs(10)));
        assert!(rig.path.exists());
        assert!(!format!("{:?}", lock(&rig.heard)).contains("Work"), "no page is told where one is");
    }

    #[test]
    fn two_threads_changing_settings_leave_the_state_the_pages_and_the_file_agreeing() {
        for round in 0..10 {
            let rig = rig(&format!("threads-{round}"));
            let store = rig.store.clone();
            let threads: Vec<_> = (0..4u32)
                .map(|t| {
                    let store = store.clone();
                    thread::spawn(move || {
                        for n in 0..30u32 {
                            // Two threads each set a different setting, and one the same as the other.
                            store.change_settings(|settings| {
                                settings.dock.size = 30 + (t * 30 + n) % 50;
                                settings.bar.height = 24 + (t + n) % 12;
                            });
                        }
                    })
                })
                .collect();
            for handle in threads {
                handle.join().unwrap();
            }
            wait_idle(&store);
            assert!(rig.saver.finish(Duration::from_secs(10)));
            let last = store.settings();
            let told = lock(&rig.heard).iter().rev().find_map(|p| p.get("settings")).cloned().unwrap();
            assert_eq!(told, serde_json::to_value(&last).unwrap(), "round {round}: the pages' last word is the state");
            assert_eq!(settings::load(&rig.path), last, "round {round}: the file is the state");
        }
    }

    #[test]
    fn a_change_of_the_pins_with_its_dock_is_one_patch() {
        let rig = rig("pins");
        let dock = vec![DockItem::Separator { id: "s".into() }];
        let front = FrontApp { name: "A".into(), ..FrontApp::default() };
        assert!(rig.store.apply_pins(&[], vec!["a".into(), "b".into()], dock.clone(), front));
        wait_idle(&rig.store);
        let heard = lock(&rig.heard).clone();
        assert_eq!(heard.len(), 1, "one patch");
        let mut parts: Vec<&str> = heard[0].keys().map(String::as_str).collect();
        parts.sort_unstable();
        assert_eq!(parts, ["dock", "front", "settings"], "the pins never travel without the dock built from them");
        assert_eq!(heard[0]["settings"]["dock"]["pins"], serde_json::json!(["a", "b"]));
        assert_eq!(rig.store.state().dock, dock);
    }

    #[test]
    fn pins_are_not_set_over_pins_that_are_no_longer_the_ones_the_dock_was_built_from() {
        let rig = rig("stale-pins");
        rig.store.change_settings(|settings| settings.dock.pins = vec!["x".into()]);
        wait_idle(&rig.store);
        let before = lock(&rig.heard).len();
        // Built from the empty list; the pins are no longer that.
        let applied = rig.store.apply_pins(&[], vec!["a".into()], vec![DockItem::Separator { id: "s".into() }], FrontApp::default());
        assert!(!applied);
        wait_idle(&rig.store);
        assert_eq!(lock(&rig.heard).len(), before, "nothing was told");
        assert_eq!(rig.store.settings().dock.pins, ["x"]);
        assert!(rig.store.state().dock.is_empty());
    }

    #[test]
    fn the_adoption_of_the_taskbars_pins_leaves_pins_the_person_made_alone() {
        // `decide` of the adoption: only an empty dock takes them. Tested over the real steps.
        let pins = std::cell::RefCell::new(Vec::<String>::new());
        let adopt = |current: &[String]| -> Result<Option<Vec<String>>, String> {
            Ok(current.is_empty().then(|| vec!["taskbar".to_owned()]))
        };
        let published = std::cell::RefCell::new(Vec::new());
        let person_pins_during_the_build = std::cell::Cell::new(true);
        let result = change_pins_with(
            || pins.borrow().clone(),
            |_| {
                // While the dock is being built the person pins an app.
                if person_pins_during_the_build.replace(false) {
                    *pins.borrow_mut() = vec!["mine".to_owned()];
                }
                (Vec::new(), FrontApp::default())
            },
            |expected, new, _, _| {
                if *pins.borrow() != expected {
                    return false;
                }
                *pins.borrow_mut() = new.clone();
                published.borrow_mut().push(new);
                true
            },
            &adopt,
        );
        assert_eq!(result, Ok(false), "decided again on the newer pins, which are not empty: nothing to adopt");
        assert_eq!(*pins.borrow(), ["mine"], "the person's pin stands");
        assert!(published.borrow().is_empty());
    }

    #[test]
    fn a_change_of_the_pins_is_worked_out_from_the_pins_as_they_are_when_it_runs() {
        let pins = std::cell::RefCell::new(vec!["a".to_owned()]);
        let builds = std::cell::Cell::new(0);
        let add_b = |current: &[String]| -> Result<Option<Vec<String>>, String> {
            let mut next = current.to_vec();
            next.push("b".into());
            Ok(Some(next))
        };
        let result = change_pins_with(
            || pins.borrow().clone(),
            |_| {
                builds.set(builds.get() + 1);
                // Another change lands during the first build only.
                if builds.get() == 1 {
                    pins.borrow_mut().push("c".into());
                }
                (Vec::new(), FrontApp::default())
            },
            |expected, new, _, _| {
                if *pins.borrow() != expected {
                    return false;
                }
                *pins.borrow_mut() = new;
                true
            },
            &add_b,
        );
        assert_eq!(result, Ok(true));
        assert_eq!(*pins.borrow(), ["a", "c", "b"], "neither change was lost");
        assert_eq!(builds.get(), 2);
    }

    fn no_change(_: &[String]) -> Result<Option<Vec<String>>, String> {
        Ok(None)
    }

    fn the_same_list(current: &[String]) -> Result<Option<Vec<String>>, String> {
        Ok(Some(current.to_vec()))
    }

    #[test]
    fn nothing_is_built_or_published_when_the_change_changes_nothing() {
        let builds = std::cell::Cell::new(0);
        let cases: [&dyn Fn(&[String]) -> Result<Option<Vec<String>>, String>; 2] = [&no_change, &the_same_list];
        for decide in cases {
            let result = change_pins_with(
                || vec!["a".to_owned()],
                |_| {
                    builds.set(builds.get() + 1);
                    (Vec::new(), FrontApp::default())
                },
                |_, _, _, _| panic!("published"),
                decide,
            );
            assert_eq!(result, Ok(false));
        }
        assert_eq!(builds.get(), 0);
    }

    #[test]
    fn a_refused_change_of_the_pins_says_why_and_builds_nothing() {
        let refuse = |_: &[String]| -> Result<Option<Vec<String>>, String> { Err("not an app the dock knows".to_owned()) };
        let result = change_pins_with(Vec::new, |_| panic!("built"), |_, _, _, _| panic!("published"), &refuse);
        assert_eq!(result, Err("not an app the dock knows".to_owned()));
    }

    #[test]
    fn a_change_that_keeps_losing_its_footing_gives_up_after_a_few_tries() {
        let decided = std::cell::Cell::new(0);
        let decide = |current: &[String]| -> Result<Option<Vec<String>>, String> {
            decided.set(decided.get() + 1);
            let mut next = current.to_vec();
            next.push("b".into());
            Ok(Some(next))
        };
        let result = change_pins_with(Vec::new, |_| (Vec::new(), FrontApp::default()), |_, _, _, _| false, &decide);
        assert!(result.is_err());
        assert_eq!(decided.get(), PIN_ATTEMPTS);
    }

    #[test]
    fn pins_are_tidied_the_way_every_change_tidies_them() {
        assert_eq!(tidy_pins(vec!["a".into(), "b".into(), "a".into()]), ["a", "b"]);
        let many: Vec<String> = (0..300).map(|n| format!("app{n}")).collect();
        assert_eq!(tidy_pins(many).len(), settings::MAX_PINS);
    }

    #[test]
    fn the_start_at_login_that_mirrors_windows_is_not_written() {
        // The store's `apply` with `save: false`, which is what `mirror_start_at_login` does.
        let rig = rig("mirror");
        rig.store.apply(|state| state.settings.general.start_at_login = true, false);
        wait_idle(&rig.store);
        assert!(rig.store.settings().general.start_at_login);
        assert!(!rig.saver.pending());
        assert!(rig.saver.finish(Duration::from_secs(10)));
        assert_eq!(rig.saver.writes(), 0);
        let told = lock(&rig.heard).clone();
        assert_eq!(told.len(), 1, "the pages are told");
    }

    #[test]
    fn keeping_the_settings_writes_a_file_though_nothing_changed_and_tells_nobody() {
        let rig = rig("keep");
        assert!(!rig.path.exists(), "no file: this is what a first run is");
        rig.store.keep();
        assert!(rig.saver.finish(Duration::from_secs(10)));
        assert!(rig.path.is_file());
        assert_eq!(rig.saver.writes(), 1);
        wait_idle(&rig.store);
        assert!(lock(&rig.heard).is_empty(), "nothing changed, so the pages hear nothing");
    }
}
