//! The shell's hold on the desktop: the taskbar out of the way, room kept for the bar and dock,
//! and the keys that work in every program.
//!
//! One thread owns all of it, because all of it means waiting on Explorer or hearing from
//! Windows. That thread compares what the settings ask for with what is in place, and closes
//! the gap: at start, once a second while the taskbar is hidden, and whenever Windows says the
//! desktop changed. Whatever it took, it gives back when the program ends or the session does.
//!
//! In safe mode none of this runs. A plain start (full mode) follows `general.hideTaskbar`, which is on until the person switches it off, and has no
//! trial. With `--beside` the taskbar stays unless the person has kept it away (`general.inPlace`, which only the trial in `trial.rs` writes) or is
//! trying it for a few seconds.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::appbar::{self, Reservation, Side};
use wowos_shell::control::Chord;
use wowos_shell::displays::{self, Display};
use wowos_shell::keys::{Hotkey, KeyHook};
use wowos_shell::layout::layout;
use wowos_shell::model::{DockAutoHide, GeneralSettings, Settings};
use wowos_shell::taskbar::{self, Edge, Outcome, Takeover, Whose};
use wowos_shell::{PxRect, guard, instance, runloop, util};
use tauri::Emitter;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW, KillTimer, PBT_APMRESUMEAUTOMATIC, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetTimer, WM_APP, WM_DISPLAYCHANGE, WM_ENDSESSION,
    WM_HOTKEY, WM_POWERBROADCAST, WM_QUERYENDSESSION, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::options::Mode;
use crate::trial::Trial;
use crate::{commands, dry, screens, shell, watchdog};
use crate::store::{Shared, lock};

/// The class of the desk's windows, by which a second copy finds the one that runs. It carries the name the program had
/// before it was called WowOS, and so do the numbers of the messages below: a copy from that time (up to 0.3.2) can
/// be asked to quit by one of today, and the other way round. See `instance.rs`, whose claim keeps its name for the
/// same reason.
const CLASS: PCWSTR = w!("OrielDesk");

/// Settings changed, or someone wants the desktop looked at again now.
const WM_REFRESH: u32 = WM_APP + 1;
/// The Windows key was pressed and released alone.
const WM_TAP: u32 = WM_APP + 2;
/// Give everything back and end the thread.
const WM_STOP: u32 = WM_APP + 3;
/// Look again shortly; something happened while we were busy.
const WM_LATER: u32 = WM_APP + 4;
/// End the program, as Quit in the logo menu does. From a copy that was started with `--quit`.
const WM_LEAVE: u32 = WM_APP + 5;
/// A game took the display or gave it back (`Desk::game`).
const WM_GAME: u32 = WM_APP + 6;

const TIMER_KEEP: usize = 1;
const KEEP_EVERY_MS: u32 = 1000;
/// Runs only while a shortcut is refused and no game is in front: asks for it again.
const TIMER_RETRY: usize = 2;
/// Runs once, from the moment the taskbar is hidden for a trial until the moment its time is out, so that it ends then and not up to a
/// second later (`TIMER_KEEP`).
const TIMER_TRIAL: usize = 3;
/// A timer is a little early or late; this much is added so that it never fires before the moment it is set for.
const TRIAL_SLACK: Duration = Duration::from_millis(20);
const RETRY_EVERY_MS: u32 = 5000;
/// How long a shortcut that Windows refused is left alone before it is asked for again.
const RETRY_EVERY: Duration = Duration::from_millis(RETRY_EVERY_MS as u64);
/// A timer comes a little early or late. A refusal this close to being due counts as due, so that a tick is not wasted on it.
const RETRY_SLACK: Duration = Duration::from_millis(500);
/// The shortcuts that work in every program: the action each of them does (`commands::act`), and its chord in the
/// settings. Each is registered with Windows under its place in this list, counted from one.
const SHORTCUTS: [(&str, fn(&Settings) -> &str); 3] = [
    ("open-search", |settings| &settings.search.shortcut),
    ("open-overview", |settings| &settings.overview.shortcut),
    ("open-app-overview", |settings| &settings.overview.app_shortcut),
];
/// How long a missing taskbar is waited for. At sign-in we may start before Explorer.
const PATIENCE: Duration = Duration::from_secs(30);
/// How long after a refusal a change of some other setting earns the taskbar another try. A try can take five seconds, while a guard that something
/// blocks is waited for, and a slider in Settings sends a change with every step.
const REST: Duration = Duration::from_secs(60);
/// How long the first arrangement of the surfaces waits for the taskbar to be dealt with.
const SETTLE_WAIT: Duration = Duration::from_secs(4);
/// How long the program waits at exit for the desktop to be handed back.
pub const STOP_WAIT: Duration = Duration::from_secs(8);
/// How long a running copy without a window of this thread is given: it may be starting, or almost gone.
const DESK_APPEARS: Duration = Duration::from_secs(3);

/// What became of the taskbar and the keys, for the interface to explain.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// `hidden`, `shown`, `for-now` (hidden by the settings, and shown because the person wants to see it for now), or the reason it was left alone:
    /// `no-taskbar`, `not-at-bottom`, `no-record`, `no-guard`, `unwatched`, `auto-hide`, `ghost`.
    pub taskbar: &'static str,
    /// The shortcut for Search: `on`, `taken` (another program holds it), `invalid`, or `off`.
    pub shortcut: &'static str,
    /// The same for the view of all windows, and for that of the windows of the app in front.
    pub overview_shortcut: &'static str,
    pub app_shortcut: &'static str,
    pub win_key: bool,
    /// The taskbar is hidden for a trial that has time left. Not sent: the page is told the seconds (`Info::trial_left`), which change
    /// all the time, and this is what changes when it begins and ends, so that the pages hear of it.
    #[serde(skip)]
    pub trial: bool,
}

impl Default for Report {
    fn default() -> Self {
        Report { taskbar: "shown", shortcut: "off", overview_shortcut: "off", app_shortcut: "off", win_key: false, trial: false }
    }
}

/// Where the desk thread is in its life.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// No thread yet. Also what safe mode stays in for good: nothing is ever started there.
    #[default]
    NotStarted,
    /// The thread has been started and has not finished giving everything back.
    Running,
    /// The thread has finished, and with it every hand-back.
    Ended,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Phase::NotStarted => "not-started",
            Phase::Running => "running",
            Phase::Ended => "ended",
        }
    }
}

/// The desk thread's life, and the word that it must not begin another one.
///
/// Two things must hold. A stop that comes before the thread has been started, or before its
/// window exists, must still win: nothing may be taken after it. And a stop must say truthfully
/// whether the desktop was handed back, however often it is asked and whatever an earlier asker
/// saw, because the one who restores the taskbar from outside (the watchdog) must not do so while
/// this thread may still hide it again.
#[derive(Default)]
struct Life {
    phase: Mutex<Phase>,
    changed: Condvar,
    /// The program is ending and the main thread is waiting for us. Moving a surface from now
    /// on would wait for the main thread in turn, so nothing is rearranged any more, and nothing
    /// new is taken.
    closing: AtomicBool,
}

impl Life {
    fn phase(&self) -> Phase {
        *self.phase.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_closing(&self) -> bool {
        self.closing.load(Ordering::SeqCst)
    }

    /// Takes the right to start the thread. Refused if one was started already, or if a stop has
    /// been asked for. `closing` is read under the lock that `stop` also takes after setting it:
    /// either this sees the stop, or the stop sees `Running`.
    fn begin(&self) -> bool {
        let mut phase = self.phase.lock().unwrap_or_else(PoisonError::into_inner);
        if *phase != Phase::NotStarted || self.closing.load(Ordering::SeqCst) {
            return false;
        }
        *phase = Phase::Running;
        true
    }

    /// The thread has finished, or could not be started.
    fn end(&self) {
        *self.phase.lock().unwrap_or_else(PoisonError::into_inner) = Phase::Ended;
        self.changed.notify_all();
    }

    /// Refuses any start from now on, then waits up to `wait` for a running thread to end. Calls
    /// `wake` first if the thread is running, to tell it to hand everything back. Returns true if
    /// the thread was never started or has ended, false if it is still busy after `wait`. Safe to
    /// call again, from several threads: the answer is always about the thread as it is now.
    fn stop(&self, wait: Duration, wake: impl FnOnce()) -> bool {
        self.closing.store(true, Ordering::SeqCst);
        let phase = self.phase.lock().unwrap_or_else(PoisonError::into_inner);
        match *phase {
            Phase::NotStarted | Phase::Ended => return true,
            Phase::Running => {}
        }
        drop(phase);
        wake();
        let phase = self.phase.lock().unwrap_or_else(PoisonError::into_inner);
        let (phase, _) = self
            .changed
            .wait_timeout_while(phase, wait, |phase| *phase != Phase::Ended)
            .unwrap_or_else(PoisonError::into_inner);
        *phase == Phase::Ended
    }
}

/// Ends the life when the thread leaves, however it leaves.
struct EndOnDrop<'a>(&'a Life);

impl Drop for EndOnDrop<'_> {
    fn drop(&mut self) {
        self.0.end();
    }
}

#[derive(Default)]
pub struct Desk {
    window: AtomicIsize,
    /// The taskbar is hidden and its place is ours.
    owned: AtomicBool,
    /// The taskbar was hidden at some time in this run, whatever became of it since.
    taken: AtomicBool,
    /// While a strip is held for the dock: the display it is on, along which side of it, and the strip.
    strip: Mutex<Option<(PxRect, Side, PxRect)>>,
    report: Mutex<Report>,
    /// Whether the first look at the desktop has been taken.
    settled: (Mutex<bool>, Condvar),
    life: Life,
    /// A game has the display, so the shortcuts that work in every program are let go of until it gives the display back.
    playing: AtomicBool,
    /// The trial of the taskbar's absence, which the person starts, answers and may let run out.
    trial: Mutex<Trial>,
    /// The settings want the taskbar away, and the person wants to see it for now: Show Windows Taskbar in the logo menu, for something that is only
    /// there. It stays until they hide it again, change the switch in Settings, or quit. Nothing writes it down: whoever forgets to hide it again must
    /// not find two bars at the next start.
    for_now: AtomicBool,
    /// Why the taskbar is not to be taken at all in this run, whoever asks for it. Told before the thread starts.
    barred: Mutex<Option<&'static str>>,
}

/// Why a trial was not started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrialRefusal {
    /// The desk does not run: it has not started yet, or the program is ending.
    NotRunning,
    /// A trial is asked for or runs already.
    Busy,
}

impl Desk {
    /// Whether the dock may stand at the very bottom of the display.
    pub fn owns_screen(&self) -> bool {
        self.owned.load(Ordering::Relaxed)
    }

    /// The strip that is held for the dock on the display `bounds`, and along which side: where Explorer placed it, clear
    /// of the taskbar and of other programs' bars. The display's usable area cannot say where the dock may stand then,
    /// since it ends at our own strip: a dock placed by it would climb by its own height with every look.
    pub fn dock_strip(&self, bounds: PxRect) -> Option<(Side, PxRect)> {
        lock(&self.strip).filter(|(display, ..)| *display == bounds).map(|(_, side, strip)| (side, strip))
    }

    /// Notes the strip held for the dock, or that there is none. Returns whether that is a change.
    fn note_strip(&self, strip: Option<(PxRect, Side, PxRect)>) -> bool {
        let mut held = lock(&self.strip);
        let changed = *held != strip;
        *held = strip;
        changed
    }

    pub fn phase(&self) -> Phase {
        self.life.phase()
    }

    /// Whether a stop has been asked for. From then on nothing new is taken.
    pub fn is_closing(&self) -> bool {
        self.life.is_closing()
    }

    /// Whether the taskbar was hidden at some time in this run.
    pub fn took_over(&self) -> bool {
        self.taken.load(Ordering::Relaxed)
    }

    pub fn report(&self) -> Report {
        lock(&self.report).clone()
    }

    /// The taskbar is not to be taken in this run, for the reason given (a word of `Report::taskbar`), whatever asks for it: a
    /// setting, a trial. Told before the thread starts, so that no look can come first.
    pub fn forbid(&self, reason: &'static str) {
        *lock(&self.barred) = Some(reason);
    }

    fn forbidden(&self) -> Option<&'static str> {
        *lock(&self.barred)
    }

    /// The person asks for the taskbar to go for a trial. Answers at once; the thread tries on its next look, which this asks for, and the
    /// pages hear what came of it with the rest of the report.
    pub fn ask_trial(&self) -> Result<(), TrialRefusal> {
        if self.phase() != Phase::Running || self.is_closing() {
            return Err(TrialRefusal::NotRunning);
        }
        if !lock(&self.trial).ask() {
            return Err(TrialRefusal::Busy);
        }
        self.refresh();
        Ok(())
    }

    /// Ends the trial, if there is one: the taskbar comes back at the thread's next look, which this asks for. Put It Back, the Settings window
    /// that is closed (nobody is left to answer the question) and a program that ends. True if there was one; with none this is nothing, and
    /// the thread is not woken for it.
    pub fn end_trial(&self) -> bool {
        let was = lock(&self.trial).end();
        if was {
            self.refresh();
        }
        was
    }

    /// The taskbar comes back for now (`for_now`), and a trial that runs is over. The thread does it at its next look, which this asks for.
    pub fn show_for_now(&self) {
        self.for_now.store(true, Ordering::SeqCst);
        lock(&self.trial).end();
        self.refresh();
    }

    /// What the settings say holds again: the person hides the taskbar, or has changed the switch. With nothing shown for now this is nothing, and
    /// the thread is not woken for it.
    pub fn follow_settings(&self) {
        if self.for_now.swap(false, Ordering::SeqCst) {
            self.refresh();
        }
    }

    pub fn is_shown_for_now(&self) -> bool {
        self.for_now.load(Ordering::SeqCst)
    }

    /// Whether a trial runs with time left at `now`: the question can be answered.
    pub fn trial_runs(&self, now: Instant) -> bool {
        lock(&self.trial).runs(now)
    }

    /// The seconds that are left of the trial at `now`, if one runs.
    pub fn trial_left(&self, now: Instant) -> Option<u32> {
        lock(&self.trial).left(now)
    }

    /// The person said Keep. Only a trial that runs with time left can be kept. `keep` makes it a setting and is run while the trial is still
    /// there, and the trial ends after it: the thread reads the trial before the settings (`State::sync`), so a look that finds the trial over
    /// finds the setting on, and the taskbar is never given back for a moment in between. Returns whether it was kept.
    pub fn keep_trial(&self, now: Instant, keep: impl FnOnce()) -> bool {
        if !self.trial_runs(now) {
            return false;
        }
        keep();
        self.end_trial();
        true
    }

    /// Waits, briefly, until the taskbar has been dealt with one way or the other, so that the
    /// surfaces can appear in their final place.
    pub fn wait_until_settled(&self) {
        let (flag, signal) = &self.settled;
        let settled = lock(flag);
        let _ = signal.wait_timeout_while(settled, SETTLE_WAIT, |done| !*done);
    }

    fn settle(&self) {
        let (flag, signal) = &self.settled;
        *lock(flag) = true;
        signal.notify_all();
    }

    fn post(&self, message: u32) -> bool {
        // SeqCst, like the store in `run`: see there for why.
        match self.window.load(Ordering::SeqCst) {
            0 => false,
            // SAFETY: posting to a window handle; fails harmlessly if the window has gone.
            raw => unsafe { PostMessageW(Some(util::hwnd(raw)), message, WPARAM(0), LPARAM(0)) }.is_ok(),
        }
    }

    /// Settings changed: compare again.
    pub fn refresh(&self) {
        self.post(WM_REFRESH);
    }

    /// Tells whether a game has the display now (`games`). Returns whether that is a change, which is passed on to the thread:
    /// a game uses Alt+Space and the like itself, and a program that has them registered takes them away from it.
    pub fn game(&self, playing: bool) -> bool {
        let changed = self.playing.swap(playing, Ordering::SeqCst) != playing;
        if changed {
            self.post(WM_GAME);
        }
        changed
    }

    /// The bars or the dock belong on other displays than before: the dock was called to one, or one came or went. What is
    /// kept for them goes with them. Windows says itself when the displays change, but while it is at it there may be none
    /// to be found, and beside the taskbar this thread looks at nothing it was not told of.
    pub fn surfaces_move(&self) {
        self.post(WM_LATER);
    }

    /// Starts the thread that holds the desktop. In safe mode there is none: nothing is held.
    /// Refused, quietly, once a stop has been asked for.
    pub fn start(&self, shared: Arc<Shared>) {
        if shared.options.mode == Mode::Safe {
            log::info!("desk: nothing to hold in safe mode");
            self.settle();
            return;
        }
        if !self.life.begin() {
            log::info!("desk: not started; it was started already or the program is ending");
            self.settle();
            return;
        }
        log::info!("desk: starting ({} mode)", shared.options.mode.name());
        let spawned = thread::Builder::new().name("wowos-desk".into()).spawn(move || {
            let _end = EndOnDrop(&shared.desk.life);
            run(&shared);
            shared.desk.settle();
        });
        if spawned.is_err() {
            log::error!("desk: the thread could not be started; running beside the taskbar");
            self.life.end();
            self.settle();
        }
    }

    /// Gives the desktop back and waits up to `wait` for that to finish. True if there was
    /// nothing to give back (never started) or it has all been given back; false if the thread is
    /// still busy, in which case whoever restores the taskbar from outside must not, and the
    /// guard and the record on disk finish the job. Safe to call more than once.
    pub fn stop(&self, wait: Duration) -> bool {
        let ended = self.life.stop(wait, || {
            self.post(WM_STOP);
        });
        if !ended {
            // Explorer is not answering.
            log::warn!("the desktop was not handed back in time; the guard will finish the job");
        }
        ended
    }
}

/// Asks a running copy of the program, if there is one, to hand the desktop back and stop
/// managing it until it is started again. Returns whether a copy was told.
pub fn ask_running_copy_to_let_go() -> bool {
    // SAFETY: posting to a window handle; fails harmlessly if the window has gone.
    running_desk().is_some_and(|window| unsafe { PostMessageW(Some(window), WM_STOP, WPARAM(0), LPARAM(0)) }.is_ok())
}

/// A window of the desk thread of the copy that runs, if one does and has such a thread. The windows that
/// hold the strips are of the same class, and a message means the same at each of them.
fn running_desk() -> Option<HWND> {
    // SAFETY: looking a window up by its class; there may be none.
    unsafe { FindWindowW(CLASS, PCWSTR::null()) }.ok().filter(|window| !window.0.is_null())
}

/// What came of asking the running copy to quit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leaving {
    /// No copy runs.
    NoneRuns,
    /// The copy that runs was started from another file. It was not asked.
    OtherCopy,
    /// It has ended, and gave back what it held.
    Ended,
    /// It is still there: it did not end in time, or there is no way to ask it, because it runs in safe
    /// mode or has let go of the desktop already.
    StillRuns,
}

/// The program file of the copy that runs. None when none does, and when it cannot be known: one in safe mode has no desk, and one that is just
/// starting has none yet.
pub fn running_copy() -> Option<PathBuf> {
    instance::Process::of_window(running_desk()?)?.file()
}

/// Asks the running copy of the program to quit, as Quit in its logo menu does, and waits up to `wait` for
/// its process to end. Only a copy that runs from the file `exe` is asked: the setup program uses this for
/// the copy it is about to replace, and one that belongs to another folder is none of its business.
pub fn ask_running_copy_to_quit(exe: &Path, wait: Duration) -> Leaving {
    let unasked = || if instance::is_claimed() { Leaving::StillRuns } else { Leaving::NoneRuns };
    let deadline = Instant::now() + DESK_APPEARS;
    let window = loop {
        if let Some(window) = running_desk() {
            break window;
        }
        if !instance::is_claimed() || Instant::now() >= deadline {
            return unasked();
        }
        thread::sleep(Duration::from_millis(100));
    };
    let Some(process) = instance::Process::of_window(window) else {
        return unasked();
    };
    if !process.runs_from(exe) {
        return Leaving::OtherCopy;
    }
    // Whether it could be told does not matter: if its window has just gone, it is ending.
    // SAFETY: posting to a window handle; fails harmlessly if the window has gone.
    let _ = unsafe { PostMessageW(Some(window), WM_LEAVE, WPARAM(0), LPARAM(0)) };
    if process.ends_within(wait) { Leaving::Ended } else { Leaving::StillRuns }
}

/// Room kept along one side of a display, and the hidden window that keeps it.
struct Strip {
    window: HWND,
    reservation: Reservation,
    /// The id of the display. A strip belongs to it for as long as there is a strip: when the display goes, or needs none any
    /// more, the strip is given back, and another display gets one of its own.
    display: String,
}

struct State {
    shared: Arc<Shared>,
    window: HWND,
    exe: PathBuf,
    takeover: Option<Takeover>,
    /// Why the taskbar was left alone the last time we tried.
    refused: Option<&'static str>,
    /// When that was, for `REST`.
    refused_at: Option<Instant>,
    /// The last look wanted the taskbar hidden.
    wished: bool,
    /// Until when a taskbar that is not there yet is waited for (`PATIENCE`). A moment and not a number of tries: at sign-in Windows sends a
    /// burst of messages, and each of them is a look.
    patient_until: Instant,
    /// The session is ending; hide nothing until we know whether it really does.
    ending: bool,
    /// Everything has been given back for good. Windows may still deliver a message or two
    /// before the thread ends, and none of them may start anything again.
    stopping: bool,
    /// A hand-back that could not be finished has been reported, so it is not reported again
    /// every second.
    owing: bool,
    /// Someone asked for the desktop to be looked at again on purpose (`WM_REFRESH`), which may earn a taskbar that was refused another try at the
    /// next look (`forgets_reason`).
    deliberate: bool,
    /// `TIMER_KEEP` is set.
    ticking: bool,
    /// `TIMER_TRIAL` is set.
    trial_timer: bool,
    /// The dry run has been said to stop a kept taskbar from going.
    said_dry: bool,
    /// For the bars, one for each display that has one.
    tops: Vec<Strip>,
    /// For the dock.
    dock: Option<Strip>,
    /// For each of `SHORTCUTS`, the chord we last tried and the registration if it worked.
    shortcuts: Shortcuts<Hotkey>,
    /// `TIMER_RETRY` is set.
    retrying: bool,
    /// The keyboard hook, there while the Windows key's lone press or the App Switcher is wanted.
    keys: Option<KeyHook>,
    /// The hook takes the Windows key's lone press.
    taps: bool,
    taskbar_created: u32,
    appbar_message: u32,
}

/// The chords to hold now, in the order of `SHORTCUTS`, as the settings spell them but trimmed. An empty one is none: no chord was asked
/// for, or a game has the display (`paused`) and everything is let go of until it is gone.
fn chords_wanted(settings: &Settings, paused: bool) -> [&str; SHORTCUTS.len()] {
    SHORTCUTS.map(|(_, chord)| if paused { "" } else { chord(settings).trim() })
}

/// Whether a shortcut that Windows refused at `refused_at` is to be asked for again at `now`.
fn retry_due(refused_at: Instant, now: Instant) -> bool {
    now.saturating_duration_since(refused_at) + RETRY_SLACK >= RETRY_EVERY
}

/// How it stands with a chord that was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    /// Windows has not been asked for it yet.
    Untried,
    /// Windows gave it to us. It may have been let go of since, for a game.
    Got,
    /// Windows refused it, at this time: another program may hold it.
    Refused(Instant),
}

/// What one go at a shortcut came to. Only the first refusal and a late success are worth a line in the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Try {
    /// Nothing was asked of Windows.
    Idle,
    Got,
    /// Windows gave the chord now, after it had refused it.
    GotAtLast,
    Refused,
    /// Windows refused again a chord whose refusal has been said already.
    RefusedAgain,
}

/// One shortcut: the chord, what Windows made of it and the registration if we hold it. `H` stands for the registration.
struct Slot<H> {
    /// The chord as the settings spell it (trimmed) when it was last looked at. Empty before the first look.
    chord: String,
    held: Option<H>,
    standing: Standing,
    /// The refusal has been written to the log and the chord not got since.
    warned: bool,
}

impl<H> Slot<H> {
    fn new() -> Slot<H> {
        Slot { chord: String::new(), held: None, standing: Standing::Untried, warned: false }
    }

    /// A chord that is not the one we knew starts over, and what was held for the old one is given back.
    fn follow(&mut self, asked: &str, release: &mut impl FnMut(H)) {
        if self.chord == asked {
            return;
        }
        if let Some(old) = self.held.take() {
            release(old);
        }
        *self = Slot::new();
        self.chord = asked.to_owned();
    }

    /// Takes or gives back the registration to match `hold`, which is the chord to hold now or empty for none. What is known of the
    /// chord stays when it is given back, so that it is asked for again when it is wanted again, and the report does not change.
    fn go(&mut self, hold: &str, now: Instant, register: impl FnOnce(&str) -> Option<H>, release: &mut impl FnMut(H)) -> Try {
        if hold.is_empty() {
            if let Some(old) = self.held.take() {
                release(old);
            }
            return Try::Idle;
        }
        let ask = match self.standing {
            Standing::Untried | Standing::Got => self.held.is_none(),
            // A chord that is not valid is refused whatever is done: it is not asked for again.
            Standing::Refused(at) => self.held.is_none() && retry_due(at, now) && Chord::parse(hold).is_some(),
        };
        if !ask {
            return Try::Idle;
        }
        match register(hold) {
            Some(held) => {
                self.held = Some(held);
                self.standing = Standing::Got;
                if std::mem::take(&mut self.warned) { Try::GotAtLast } else { Try::Got }
            }
            None => {
                self.standing = Standing::Refused(now);
                if std::mem::replace(&mut self.warned, true) { Try::RefusedAgain } else { Try::Refused }
            }
        }
    }

    /// What became of the shortcut, in the words of the report. A game does not change that: while it has the display the chord
    /// is as it was before.
    fn became(&self) -> &'static str {
        match self.standing {
            Standing::Got => became_of(&self.chord, true),
            // Not asked for yet, since a game has the display: it is as it will be, as far as can be told.
            Standing::Untried if Chord::parse(&self.chord).is_some() => "on",
            Standing::Untried | Standing::Refused(_) => became_of(&self.chord, false),
        }
    }

    /// Whether a valid chord is refused, and so worth asking for again.
    fn is_taken(&self) -> bool {
        matches!(self.standing, Standing::Refused(_)) && Chord::parse(&self.chord).is_some()
    }
}

/// The shortcuts of `SHORTCUTS`, as far as Windows has given them to us. `H` stands for the registration of one, so that this
/// can be tried without Windows.
struct Shortcuts<H>([Slot<H>; SHORTCUTS.len()]);

impl<H> Shortcuts<H> {
    fn new() -> Shortcuts<H> {
        Shortcuts(std::array::from_fn(|_| Slot::new()))
    }

    /// Makes what is held match `hold`, from the chords the settings `asked` for (`chords_wanted`): those that changed are let go of,
    /// those that are not held and are wanted are asked for, when they are new, when a game has gone, or when a refusal is
    /// old enough (`retry_due`). `register` is told the place of the shortcut and its chord. Returns what came of each one.
    fn bind(
        &mut self,
        asked: [&str; SHORTCUTS.len()],
        hold: [&str; SHORTCUTS.len()],
        now: Instant,
        mut register: impl FnMut(usize, &str) -> Option<H>,
        mut release: impl FnMut(H),
    ) -> [Try; SHORTCUTS.len()] {
        // Those that change are let go of first, so that a chord can go from one of them to another.
        for (slot, asked) in self.0.iter_mut().zip(asked) {
            slot.follow(asked, &mut release);
        }
        let mut index = 0;
        self.0.each_mut().map(|slot| {
            let (place, chord) = (index, hold[index]);
            index += 1;
            slot.go(chord, now, |chord| register(place, chord), &mut release)
        })
    }

    fn became(&self) -> [&'static str; SHORTCUTS.len()] {
        self.0.each_ref().map(Slot::became)
    }

    /// Whether some valid chord is refused: then it is asked for again from time to time.
    fn any_taken(&self) -> bool {
        self.0.iter().any(Slot::is_taken)
    }

    /// Gives back everything that is held and forgets all of it.
    fn release_all(&mut self, mut release: impl FnMut(H)) {
        for slot in &mut self.0 {
            if let Some(old) = slot.held.take() {
                release(old);
            }
            *slot = Slot::new();
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Runs `f` on the thread's state. Returns `None` when the state is busy: Windows can deliver
/// a message in the middle of one of our own calls to Explorer.
fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|cell| cell.try_borrow_mut().ok().and_then(|mut state| state.as_mut().map(f)))
}

fn hidden_window() -> Option<HWND> {
    // SAFETY: standard window creation; the class was registered by `run`.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        // Top-level, never shown: broadcasts and reservations do not reach message-only windows.
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)
            .ok()
    }
}

impl Hands for State {
    fn is_hidden(&self) -> bool {
        self.takeover.is_some()
    }

    fn hide(&mut self) {
        if may_try(self.refused, self.is_patient(), || guard::is_watching(std::process::id())) {
            self.take_over();
        }
    }

    fn bring_back(&mut self) {
        self.give_back(true);
    }

    fn watch_over(&mut self) {
        self.keep();
    }

    fn finish(&mut self) {
        self.settle_up();
    }

    fn clock(&self) -> Instant {
        Instant::now()
    }
}

impl State {
    /// Makes what is in place match what the settings ask for.
    fn sync(&mut self) {
        if self.stopping {
            return;
        }
        let (trying, asked, settings) = look_at_wish(&self.shared.desk.trial, Instant::now(), || self.shared.settings());
        self.say_dry(&settings.general);

        // Once the program is ending, nothing new is taken, even if the stop arrives while the
        // first look is under way.
        let leaving = self.ending || self.shared.desk.is_closing();
        let mode = self.shared.options.mode;
        let wanted = taskbar_wanted(mode, &settings.general, trying, dry::is_on(), leaving) && !self.shared.desk.is_shown_for_now();
        if trying && !wanted {
            lock(&self.shared.desk.trial).end();
        }
        let deliberate = std::mem::take(&mut self.deliberate);
        let newly = !std::mem::replace(&mut self.wished, wanted);
        let rested = self.refused_at.is_none_or(|at| at.elapsed() >= REST);
        if forgets_reason(mode, wanted, newly || asked, deliberate, rested) {
            self.refused = None;
        }
        let shared = self.shared.clone();
        let until = see_to(self, &shared.desk.trial, wanted);
        self.reserve(&settings);

        self.watch_keys(&settings);
        self.bind_shortcuts(&settings);
        let waiting = wanted && self.takeover.is_none() && matches!(self.refused, Some("no-taskbar" | "no-guard")) && self.is_patient();
        self.keep_time(ticks_wanted(self.takeover.is_some(), until.is_some(), self.owing, waiting), until);
        self.publish(asked);
    }

    /// Says once, in a dry run, that a taskbar which the settings want away is not hidden (the trial says so itself, in its command).
    fn say_dry(&mut self, general: &GeneralSettings) {
        if dry::is_on() && taskbar_wanted(self.shared.options.mode, general, false, false, false) && !std::mem::replace(&mut self.said_dry, true) {
            dry::would("hide the taskbar");
        }
    }

    /// Puts the keyboard hook there while it is wanted for either of its tasks, and takes it away when it is for neither, so that
    /// whoever has neither switched on has no hook at all.
    fn watch_keys(&mut self, settings: &Settings) {
        let (taps, switching) = hook_tasks(settings, self.takeover.is_some(), self.ending || self.shared.desk.is_closing());
        if (taps || switching) && self.keys.is_none() {
            let window = util::hwnd_id(self.window);
            let shared = self.shared.clone();
            self.keys = KeyHook::install(
                move || {
                    // SAFETY: posting to a window handle; fails harmlessly if the window has gone.
                    let _ = unsafe { PostMessageW(Some(util::hwnd(window)), WM_TAP, WPARAM(0), LPARAM(0)) };
                },
                move |step| shared.switcher.step(&shared, step),
            );
            if self.keys.is_none() {
                log::warn!("Windows refused the keyboard hook; the Windows key and Alt+Tab stay as they were");
            }
        } else if !taps && !switching && let Some(keys) = self.keys.take() {
            keys.remove();
        }
        self.taps = taps && self.keys.is_some();
        // A game has its keys to itself, and so has everything until the first look is taken (the page is not there to draw before).
        let free = !self.shared.desk.playing.load(Ordering::SeqCst) && shell::looked();
        KeyHook::want(self.taps, switching && self.keys.is_some() && free);
    }

    fn is_patient(&self) -> bool {
        Instant::now() < self.patient_until
    }

    fn refuse(&mut self, reason: &'static str) {
        if self.refused != Some(reason) {
            log::warn!("leaving the taskbar alone: {reason}");
        }
        self.refused = Some(reason);
        self.refused_at = Some(Instant::now());
    }

    /// Whether something is watching that can bring the taskbar back if we die. Starts it if
    /// not.
    fn guarded(&self) -> bool {
        guard::is_watching(std::process::id()) || guard::start(&self.exe)
    }

    /// Finishes a hand-back that could not be finished when it was asked for: Explorer was
    /// restarting, or a hiding failed half way. The record on disk says whether one is owed. Whose it is does not matter: only one copy runs in a session (`instance::claim`), the record is the
    /// person's and not a profile's (`settings::machine_dir`), and this runs only while this thread holds nothing, so a record that is
    /// there is one that a copy that has ended left, or this one's own unfinished hand-back.
    fn settle_up(&mut self) {
        if !hand_back_owed(self.shared.options.mode, taskbar::marker_path().exists()) {
            self.owing = false;
            return;
        }
        match taskbar::restore(Whose::Anyone) {
            Outcome::Incomplete => {
                if !self.owing {
                    log::warn!("the taskbar is not fully back yet; trying again every second");
                }
                self.owing = true;
            }
            outcome => {
                log::info!("taskbar hand-back finished: {outcome:?}");
                self.owing = false;
            }
        }
    }

    fn take_over(&mut self) {
        let reasons = why_not_hidden(self.shared.desk.forbidden(), || self.guarded(), || watchdog::start_heartbeat(&self.shared));
        if let Some(reason) = reasons {
            return self.refuse(reason);
        }
        match taskbar::hide(&self.exe) {
            Ok(takeover) => {
                self.takeover = Some(takeover);
                self.refused = None;
                // Strips held beside the taskbar lie above it: ask again, now that it is out of the way.
                self.ask_again();
                self.shared.desk.owned.store(true, Ordering::Relaxed);
                self.shared.desk.taken.store(true, Ordering::Relaxed);
                // The dock can now stand on the bottom edge.
                self.rearrange();
            }
            Err(refusal) => self.refuse(refusal.name()),
        }
    }

    fn keep(&mut self) {
        if !guard::is_watching(std::process::id()) {
            log::warn!("the guard has gone; starting another");
            if !guard::start(&self.exe) {
                // Nothing stays hidden without something watching that can bring it back.
                self.give_back(true);
                return self.refuse("no-guard");
            }
        }
        if let Some(takeover) = &self.takeover {
            let fixed = takeover.keep();
            if fixed > 0 {
                log::info!("the taskbar came back; hid it again ({fixed} fixes)");
            }
        }
    }

    /// Puts the taskbar back. With `rearrange`, the dock then moves up to stand on it. Not on
    /// the way out of the program: moving a surface waits for the main thread, which at that
    /// moment is waiting for us.
    fn give_back(&mut self, rearrange: bool) {
        self.release_strips();
        if let Some(takeover) = self.takeover.take() {
            log::info!("taskbar handed back: {:?}", takeover.give_back());
        }
        self.shared.desk.owned.store(false, Ordering::Relaxed);
        if rearrange {
            self.rearrange();
        }
    }

    /// Asks for a look at the desktop, which also moves the surfaces to where they now belong. The look
    /// thread does that, since it is the only one that lays the surfaces out; moving them waits for the
    /// main thread, which this thread must not do once the main thread is waiting for it, and asking
    /// never waits.
    fn rearrange(&self) {
        if !self.shared.desk.is_closing() {
            self.shared.nudge.poke();
        }
    }

    /// Has Explorer asked about every strip again the next time room is kept.
    fn ask_again(&mut self) {
        for strip in self.tops.iter_mut().chain(&mut self.dock) {
            strip.reservation.invalidate();
        }
    }

    fn strip(side: Side, display: &Display) -> Option<Strip> {
        let window = hidden_window()?;
        match Reservation::register(window, side) {
            Some(reservation) => Some(Strip { window, reservation, display: display.id.clone() }),
            None => {
                // SAFETY: destroying the window we just made.
                let _ = unsafe { DestroyWindow(window) };
                None
            }
        }
    }

    fn release(strips: impl IntoIterator<Item = Strip>) {
        for strip in strips {
            strip.reservation.release();
            // SAFETY: our own window, on the thread that made it.
            let _ = unsafe { DestroyWindow(strip.window) };
        }
    }

    fn release_strips(&mut self) {
        if !self.tops.is_empty() || self.dock.is_some() {
            // With no strip, nobody tells us when an app stops using the whole display, so a
            // Windows key switched off for one would stay off.
            KeyHook::set_enabled(true);
        }
        State::release(std::mem::take(&mut self.tops));
        State::release(self.dock.take());
        self.shared.desk.note_strip(None);
    }

    /// Keeps other apps' windows out from under the bars and the dock, so that a maximised one has its
    /// title and buttons in reach and its last lines in sight. In the taskbar's place and beside it:
    /// there Explorer moves the dock's strip inwards until it clears the taskbar.
    ///
    /// Which displays have a bar or the dock is asked where the look thread asks it too (`screens::arrangement`), and not
    /// of that thread, so that neither has to be the first to notice a change.
    fn reserve(&mut self, settings: &Settings) {
        if !keeps_room(self.stopping, self.ending, self.shared.desk.is_closing()) {
            return self.release_strips();
        }
        let displays = displays::all();
        if displays.is_empty() {
            // Windows is changing them, and says so once more when it has done.
            return;
        }
        let home = lock(&self.shared.dock_home).clone();
        let (bars, dock) = screens::arrangement(&displays, settings, home.as_deref());
        // For how thick the strips are. Where the dock's one ends up is Explorer's to say.
        let wanted = |display: &Display| layout(display.bounds, display.bounds, true, display.scale, settings);

        let with_bar: Vec<&Display> = displays[..bars].iter().filter(|display| !display.is_pretend()).collect();
        let on_one = |strip: &mut Strip| !with_bar.iter().any(|display| display.id == strip.display);
        State::release(self.tops.extract_if(.., on_one));
        for display in with_bar {
            let held = self.tops.iter().position(|strip| strip.display == display.id);
            let index = held.or_else(|| {
                self.tops.push(State::strip(Side::Top, display)?);
                Some(self.tops.len() - 1)
            });
            if let Some(index) = index {
                self.tops[index].reservation.reserve(display.bounds, wanted(display).bar.height(), taskbar::in_sight, |_| {});
            }
        }

        // A dock that hides itself keeps no room.
        let with_dock = (settings.dock.auto_hide == DockAutoHide::Never).then(|| &displays[dock]).filter(|display| !display.is_pretend());
        let side = Side::from(settings.dock.position);
        let desk = &self.shared.desk;
        let mut moved = false;
        let stays = |strip: &Strip| strip.reservation.side() == side && with_dock.is_some_and(|display| display.id == strip.display);
        if !self.dock.as_ref().is_some_and(stays) {
            State::release(self.dock.take());
            moved = desk.note_strip(None);
        }
        if let Some(display) = with_dock {
            if self.dock.is_none() {
                self.dock = State::strip(side, display);
            }
            if let Some(dock) = &mut self.dock {
                let reserved = wanted(display).dock_reserved;
                let thickness = if side.is_upright() { reserved.width() } else { reserved.height() };
                // Told before the strip is set: a look at that very moment must not take the usable area,
                // which our strip is about to shorten, for what the dock may use.
                let offered = |strip: PxRect| moved |= desk.note_strip(Some((display.bounds, side, strip)));
                let strip = dock.reservation.reserve(display.bounds, thickness, taskbar::in_sight, offered);
                moved |= desk.note_strip(Some((display.bounds, side, strip)));
            }
        }
        if moved {
            self.rearrange();
        }
    }

    /// Holds the shortcuts, but not while a game has the display: it is not a program to take Alt+Space from. A refused shortcut is asked for
    /// again every few seconds (`TIMER_RETRY`), and once for a game that has gone.
    fn bind_shortcuts(&mut self, settings: &Settings) {
        // The flag is read here and not told by a message, so that a message that was missed does no harm.
        let paused = self.shared.desk.playing.load(Ordering::SeqCst);
        let asked = chords_wanted(settings, false);
        let window = self.window;
        let register = |index: usize, chord: &str| Hotkey::register(window, index as i32 + 1, chord);
        let tried = self.shortcuts.bind(asked, chords_wanted(settings, paused), Instant::now(), register, Hotkey::release);
        for (index, (said, chord)) in tried.into_iter().zip(asked).enumerate() {
            let action = SHORTCUTS[index].0;
            match said {
                Try::Refused => log::warn!("the shortcut {chord} ({action}) is not available; another program may hold it"),
                Try::GotAtLast => log::info!("the shortcut {chord} ({action}) is available now"),
                Try::Idle | Try::Got | Try::RefusedAgain => {}
            }
        }
        self.keep_retrying(!paused && self.shortcuts.any_taken());
    }

    /// Sets the timer that asks again for a refused shortcut, or stops it.
    fn keep_retrying(&mut self, wanted: bool) {
        if wanted == self.retrying {
            return;
        }
        // SAFETY: the timer belongs to our own window, and this runs on its thread.
        unsafe {
            if wanted {
                self.retrying = SetTimer(Some(self.window), TIMER_RETRY, RETRY_EVERY_MS, None) != 0;
            } else {
                let _ = KillTimer(Some(self.window), TIMER_RETRY);
                self.retrying = false;
            }
        }
    }

    /// Sets the timers that only some looks need, or clears them: the look each second (`TIMER_KEEP`) while the taskbar is hidden or something
    /// about it is still to be seen to, and the one moment at which a trial's time is out (`TIMER_TRIAL`).
    fn keep_time(&mut self, ticks: bool, until: Option<Instant>) {
        // SAFETY: the timers belong to our own window, and this runs on its thread.
        unsafe {
            if ticks != self.ticking {
                if ticks {
                    self.ticking = SetTimer(Some(self.window), TIMER_KEEP, KEEP_EVERY_MS, None) != 0;
                } else {
                    let _ = KillTimer(Some(self.window), TIMER_KEEP);
                    self.ticking = false;
                }
            }
            match until {
                Some(until) if !self.trial_timer => {
                    let wait = until.saturating_duration_since(Instant::now()) + TRIAL_SLACK;
                    let millis = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX);
                    self.trial_timer = SetTimer(Some(self.window), TIMER_TRIAL, millis, None) != 0;
                }
                None if self.trial_timer => {
                    let _ = KillTimer(Some(self.window), TIMER_TRIAL);
                    self.trial_timer = false;
                }
                _ => {}
            }
        }
    }

    /// The moment a trial's time is out has come, or a little before it: one look, which ends the trial if its time is out, and sets the
    /// timer again if it is not.
    fn trial_timer_fired(&mut self) {
        // SAFETY: our own timer, on the thread that made it.
        let _ = unsafe { KillTimer(Some(self.window), TIMER_TRIAL) };
        self.trial_timer = false;
        self.sync();
    }

    /// A game came or went, or a refused shortcut is due for another try: only the shortcuts are looked at.
    fn shortcuts_changed(&mut self) {
        if self.stopping || self.shared.desk.is_closing() {
            return;
        }
        let settings = self.shared.settings();
        self.bind_shortcuts(&settings);
        // Alt+Tab is left alone while a game has the display, and taken again when it is gone.
        self.watch_keys(&settings);
        self.publish(false);
    }

    /// Writes down how things stand, and has the pages ask when there is something to hear (`to_tell`). `asked`: a trial was asked for, and this is the
    /// look that dealt with it.
    fn publish(&self, asked: bool) {
        let [shortcut, overview_shortcut, app_shortcut] = self.shortcuts.became();
        let report = Report {
            taskbar: taskbar_word(self.takeover.is_some(), self.shared.desk.is_shown_for_now(), self.refused),
            shortcut,
            overview_shortcut,
            app_shortcut,
            win_key: self.taps,
            trial: self.shared.desk.trial_runs(Instant::now()),
        };
        if to_tell(&mut lock(&self.shared.desk.report), report, asked) {
            let _ = self.shared.app.emit("info://changed", ());
        }
    }

    /// Gives back everything we hold. After this the desktop is as Windows had it.
    fn release_everything(&mut self) {
        if let Some(keys) = self.keys.take() {
            keys.remove();
        }
        // The hook's worker says so too when it goes, but this does not wait for it.
        self.shared.switcher.close(&self.shared);
        self.shortcuts.release_all(Hotkey::release);
        self.keep_retrying(false);
        // Nothing that is told of a trial may go on saying that one runs.
        lock(&self.shared.desk.trial).end();
        self.keep_time(false, None);
        if self.takeover.is_some() {
            self.give_back(false);
        } else {
            self.release_strips();
        }
        // One more try at anything an earlier hand-back left unfinished. What is still owed
        // after this is the guard's to finish, and the record on disk says so.
        if hand_back_owed(self.shared.options.mode, taskbar::marker_path().exists()) {
            log::info!("taskbar hand-back on the way out: {:?}", taskbar::restore(Whose::Anyone));
        }
        self.publish(false);
    }

    /// Gives everything back for good: nothing that arrives afterwards starts anything again.
    fn stop(&mut self) {
        self.stopping = true;
        self.release_everything();
    }
}

/// What the keyboard hook is wanted for: the Windows key's lone press (only where the Start menu's own button is out of sight, which is
/// while the taskbar is hidden), and the App Switcher (when it is switched on and the program is not leaving, beside the taskbar as well as
/// in place of it; safe mode has no desk and so no hook).
fn hook_tasks(settings: &Settings, taken_over: bool, leaving: bool) -> (bool, bool) {
    (taken_over && settings.search.win_key, !leaving && settings.overview.app_switcher)
}

/// Whether the taskbar is to be hidden now. A plain start (full mode) follows `general.hideTaskbar`, which is on by default, and has no trial.
/// With `--beside` the taskbar stays, whatever `general.hideTaskbar` says, unless the person has kept it away (`general.inPlace`) or is trying it
/// (`trial`). Never in safe mode, never in a dry run, never once the program is leaving.
fn taskbar_wanted(mode: Mode, general: &GeneralSettings, trial: bool, dry: bool, leaving: bool) -> bool {
    if leaving || dry {
        return false;
    }
    match mode {
        Mode::Safe => false,
        Mode::Full => general.hide_taskbar,
        Mode::Beside => general.in_place || trial,
    }
}

/// Whether the taskbar may be tried now, after what came of the last try. One that was left alone for a reason is not tried again at every look. For
/// a while (`patient`) two are: one that is not there, since Explorer may simply not be up yet, and one that had no guard, once a guard is `watching`.
/// That one was slow to start, while a virus scanner looked at it say. It is only looked for and no other is started: a try that has to wait for one
/// holds this thread for five seconds.
fn may_try(refused: Option<&'static str>, patient: bool, watching: impl FnOnce() -> bool) -> bool {
    match refused {
        None => true,
        Some("no-taskbar") => patient,
        Some("no-guard") => patient && watching(),
        Some(_) => false,
    }
}

/// Whether a look forgets why the taskbar was left alone, and so tries it again if it is `wanted`.
/// - A wish that is new, by the switch or by a trial that was asked for (`newly`): always.
/// - Any other change of a setting (`deliberate`) too, since what stood in the way may have gone, but only once some time has passed (`rested`).
/// - In full mode a wish that is taken back: nothing is to be said any more. Beside the taskbar the reason is the answer to a trial, and stands until
///   the next one, so that the person who looks at the page afterwards can read why nothing happened.
fn forgets_reason(mode: Mode, wanted: bool, newly: bool, deliberate: bool, rested: bool) -> bool {
    if wanted { newly || (deliberate && rested) } else { mode == Mode::Full && deliberate }
}

/// Why the taskbar is not to be hidden now, or None when everything is there that must be there first. In this order, and each only when the
/// one before it let it: nothing is told from outside to leave it alone (`forbidden`: the pages' failures cannot be listened for, see
/// `shell::start`); something watches that can bring it back if the program ends (`guarded`); and something notices a program that stops
/// answering, which the guard does not (it hears only of a process that ends), the heartbeat (`watchdog::start_heartbeat`, which starts it
/// once for whatever hides the taskbar, in any mode). A program that cannot have these takes nothing.
fn why_not_hidden(
    forbidden: Option<&'static str>,
    guarded: impl FnOnce() -> bool,
    heartbeat: impl FnOnce() -> bool,
) -> Option<&'static str> {
    if forbidden.is_some() {
        return forbidden;
    }
    if !guarded() || !heartbeat() {
        return Some("no-guard");
    }
    None
}

/// Whether a hand-back is owed that this thread is to finish: a record of a hidden taskbar is on disk (`record`). In every mode that runs the
/// desk, since the taskbar can go in both (beside the taskbar when it is kept away, or for a trial): a hand-back that Explorer's restart or a
/// failure half way left unfinished must be finished, or the taskbar would stay gone.
fn hand_back_owed(mode: Mode, record: bool) -> bool {
    mode != Mode::Safe && record
}

/// Whether the look each second (`TIMER_KEEP`) is wanted, in any mode: only while there is something to see to. The taskbar is hidden (and
/// Explorer may show it again), a trial runs, a hand-back is owed, or a taskbar that is to go waits for Explorer to have one or for a guard that is slow (`waiting`). A
/// person who has the taskbar back has no such look, and neither has one whose taskbar was left alone for a reason that only a change ends.
fn ticks_wanted(hidden: bool, trial: bool, owing: bool, waiting: bool) -> bool {
    hidden || trial || owing || waiting
}

/// The trial as one look finds it: out of time, it ends. Returns whether it wants the taskbar hidden, and whether it was only just asked for.
fn look_at_trial(trial: &Mutex<Trial>, now: Instant) -> (bool, bool) {
    let mut trial = lock(trial);
    trial.run_out(now);
    (trial.wants(now), trial.is_asked())
}

/// What one look is told of the wish, in the order that matters: the trial first, then the settings (`settings` reads them). Keep writes the
/// setting first and ends the trial after it (`Desk::keep_trial`), so a look that finds the trial over finds the setting on, and the taskbar is
/// not given back for a moment between the two; the other way round it could be.
fn look_at_wish<S>(trial: &Mutex<Trial>, now: Instant, settings: impl FnOnce() -> S) -> (bool, bool, S) {
    let (trying, asked) = look_at_trial(trial, now);
    (trying, asked, settings())
}

/// What a look can do with the taskbar. The desk does it with the real one, and the tests with a make-believe one, so that what they try is the
/// order in which it is really done (`see_to`).
trait Hands {
    fn is_hidden(&self) -> bool;
    /// Hides it, if that may be tried now. Windows or the core may refuse, and it may take seconds: a guard has to start, and Explorer to answer.
    fn hide(&mut self);
    fn bring_back(&mut self);
    /// Sees to one that is hidden. Brings it back when nothing is there any more that would do so if the program ended.
    fn watch_over(&mut self);
    /// Finishes a hand-back that is still owed.
    fn finish(&mut self);
    fn clock(&self) -> Instant;
}

/// What one look does with the taskbar: hides it or brings it back, as it is `wanted`; sees to one that is hidden, or to what is left of a
/// hand-back; and has the trial follow what came of it. Returns when a trial that runs ends.
fn see_to(hands: &mut impl Hands, trial: &Mutex<Trial>, wanted: bool) -> Option<Instant> {
    if wanted && !hands.is_hidden() {
        hands.hide();
    } else if !wanted && hands.is_hidden() {
        hands.bring_back();
    }
    if hands.is_hidden() {
        hands.watch_over();
    }
    // No `else`: what was brought back just now, because the guard had gone, may not be all the way back.
    if !hands.is_hidden() {
        hands.finish();
    }
    // The time is read only now. Since the wish was read a guard may have had to start and Explorer to be waited for, and the 20 seconds are for
    // looking at the desktop without its taskbar.
    follow_trial(trial, hands.is_hidden(), hands.clock())
}

/// What the look has made of the taskbar, for the trial: hidden, and the time begins if it was asked for; not hidden, whatever the reason
/// (refused, given back, the guard gone), and there is no trial. Returns when a trial that runs ends.
fn follow_trial(trial: &Mutex<Trial>, hidden: bool, now: Instant) -> Option<Instant> {
    let mut trial = lock(trial);
    if hidden {
        trial.begin(now);
    } else {
        trial.end();
    }
    trial.until()
}

/// How the taskbar stands, in the words of `Report::taskbar`.
fn taskbar_word(hidden: bool, for_now: bool, refused: Option<&'static str>) -> &'static str {
    match refused {
        _ if hidden => "hidden",
        _ if for_now => "for-now",
        Some(reason) => reason,
        None => "shown",
    }
}

/// Puts `now` in the place of what was last reported, and says whether the pages are to be told: when it is something else, and when a trial has just
/// been `asked` for, whatever came of it. A trial that is turned down for the same reason as the last one changes nothing, and the page that asked
/// shows its switch on until it hears.
fn to_tell(report: &mut Report, now: Report, asked: bool) -> bool {
    let changed = *report != now;
    *report = now;
    changed || asked
}

/// Whether room is kept for the bar and the dock: from the start of this thread until it has begun to
/// stop (`stopping`), a stop was asked for (`closing`) or the session is ending. Explorer may still send
/// word about the strips after they were given back, and that must not make new ones.
fn keeps_room(stopping: bool, ending: bool, closing: bool) -> bool {
    !stopping && !ending && !closing
}

/// What became of a shortcut, in the words of the report, from its chord and whether Windows gave it to us.
fn became_of(chord: &str, held: bool) -> &'static str {
    match chord {
        _ if held => "on",
        "" => "off",
        _ if Chord::parse(chord).is_none() => "invalid",
        _ => "taken",
    }
}

/// Whether what was asked for with a key or a corner may be done now: not when the desk has begun to stop, whether
/// its thread has seen the stop yet (`stopping`) or only `Desk::stop` has (`closing`).
fn may_act(stopping: bool, closing: bool) -> bool {
    !stopping && !closing
}

/// What became of something that was to be handed to the main thread.
#[derive(Debug, PartialEq, Eq)]
enum Handover {
    /// The desk is being stopped: nothing was done.
    Refused,
    /// The main thread has it, and does it when it gets to it.
    Handed,
    /// The main thread takes no more work, which is the case once the program is closing: nothing was done.
    NotHanded,
}

/// Has the main thread do one of the actions (`commands::act`), asked for with a key that works in every program or
/// with a corner of a display. It is done on the display `on`, or on the one the person is working on when none is named.
///
/// Most of them place and show a window, and from any thread but the main one that is a wait on the main thread. When
/// the program is ending the main thread is waiting for the desk thread to finish (`stop`), so the two would wait for
/// each other until the stop's time ran out, and the taskbar would be given back by the guard and not by this program;
/// and a check made before the opening cannot help one that is already under way. So the thread that hears the key never
/// opens anything: it hands the action to the main thread and goes on, which is also why a key that comes once the stop
/// has begun (`stopping`) is simply dropped.
pub(crate) fn act_from_anywhere(shared: &Arc<Shared>, stopping: bool, id: &'static str, on: Option<String>) {
    let closing = shared.clone();
    let acting = shared.clone();
    let handed = hand_to_main(
        stopping,
        move || closing.desk.is_closing(),
        move || {
            let on = || on.or_else(|| acting.screen_in_use().map(|screen| screen.display.id));
            if let Err(error) = commands::act(&acting, id, on) {
                log::warn!("{id}: {error}");
            }
        },
        |job| shared.app.run_on_main_thread(job),
    );
    if handed != Handover::Handed {
        // The program is closing, and nobody is waited for.
        log::debug!("{id}: not done ({handed:?})");
    }
}

/// Hands `act` to the main thread through `post`, and returns without waiting for it. Never runs `act` itself, so that
/// the thread that calls this is never held up by a wait on the main thread. Whether the desk is being stopped is asked
/// twice, here and on the main thread when the job comes to be run, because the stop can begin in between. `post` fails
/// when the main thread's queue is gone; a job that is posted and never run, because the loop has ended, is lost
/// harmlessly.
fn hand_to_main<E>(
    stopping: bool,
    closing: impl Fn() -> bool + Send + 'static,
    act: impl FnOnce() + Send + 'static,
    post: impl FnOnce(Box<dyn FnOnce() + Send>) -> Result<(), E>,
) -> Handover {
    if !may_act(stopping, closing()) {
        return Handover::Refused;
    }
    let job = move || {
        if may_act(false, closing()) {
            act();
        }
    };
    match post(Box::new(job)) {
        Ok(()) => Handover::Handed,
        Err(_) => Handover::NotHanded,
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let post = |message: u32, wparam: WPARAM, lparam: LPARAM| {
        // SAFETY: posting to our own window.
        let _ = unsafe { PostMessageW(Some(window), message, wparam, lparam) };
    };
    let handled = with_state(|state| {
        match message {
            WM_TIMER if wparam.0 == TIMER_KEEP => state.sync(),
            WM_TIMER if wparam.0 == TIMER_TRIAL => state.trial_timer_fired(),
            WM_TIMER if wparam.0 == TIMER_RETRY => state.shortcuts_changed(),
            WM_GAME => state.shortcuts_changed(),
            WM_REFRESH => {
                // A deliberate change may earn the taskbar another try (`forgets_reason`).
                state.deliberate = true;
                state.patient_until = Instant::now() + PATIENCE;
                state.sync();
            }
            WM_LATER | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                // One that was left alone because it stood elsewhere, and has been moved to the bottom since, as Settings asks for.
                if state.refused == Some("not-at-bottom") && taskbar::position().is_some_and(|(edge, _)| edge == Edge::Bottom) {
                    state.refused = None;
                }
                state.sync();
                // A new theme, wallpaper or display shows at once, and not with the next look.
                state.rearrange();
            }
            WM_TAP => act_from_anywhere(&state.shared, state.stopping, "open-search", None),
            WM_HOTKEY => {
                if let Some((action, _)) = wparam.0.checked_sub(1).and_then(|index| SHORTCUTS.get(index)) {
                    act_from_anywhere(&state.shared, state.stopping, action, None);
                }
            }
            WM_POWERBROADCAST if wparam.0 as u32 == PBT_APMRESUMEAUTOMATIC => {
                if let Some(keys) = &state.keys {
                    keys.reinstall();
                }
                state.sync();
            }
            WM_QUERYENDSESSION => {
                // Put the taskbar back while there is certainly still time. If the sign-out is
                // called off, WM_ENDSESSION says so and we hide it again.
                state.ending = true;
                state.sync();
                return Some(LRESULT(1));
            }
            WM_ENDSESSION => {
                if wparam.0 != 0 {
                    state.stop();
                } else {
                    state.ending = false;
                    state.sync();
                }
            }
            WM_STOP => {
                state.stop();
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
            }
            // Nothing is given back here: the ending does that, and waits for this thread. Asking for it
            // does not wait for anything, and its clock starts now, as with Quit in the menu.
            WM_LEAVE if !state.shared.desk.is_closing() => {
                log::info!("desk: asked to quit from the command line");
                crate::watchdog::ending();
                state.shared.app.exit(0);
            }
            _ if message == state.taskbar_created => {
                // Explorer started again: every reservation is gone and the taskbar is new.
                log::info!("Explorer made a new taskbar");
                state.release_strips();
                state.refused = None;
                state.patient_until = Instant::now() + PATIENCE;
                if let Some(takeover) = &state.takeover {
                    takeover.renew();
                }
                state.sync();
            }
            _ if message == state.appbar_message => match wparam.0 {
                appbar::POSITION_CHANGED => {
                    state.ask_again();
                    let settings = state.shared.settings();
                    state.reserve(&settings);
                }
                // While an app has the whole display the Windows key is that app's to use. With several displays
                // this may be one on another display than the person is working on: see `shell.rs`.
                appbar::FULL_SCREEN_APP if !lock(&state.shared.screens).several() => KeyHook::set_enabled(lparam.0 == 0),
                _ => {}
            },
            _ => return None,
        }
        Some(LRESULT(0))
    });
    match handled {
        Some(Some(result)) => result,
        Some(None) => {
            // SAFETY: forwarding the unmodified arguments of this call.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        None => {
            // We are in the middle of something: Windows delivered this inside one of our own
            // calls to Explorer. Nothing here is urgent enough to interrupt that, but none of
            // it may be lost either, so it goes to the back of the queue and is handled once
            // we are free.
            if message == WM_DISPLAYCHANGE || message == WM_SETTINGCHANGE {
                // These carry a pointer that is only good for this call; what matters is that
                // the desktop changed.
                post(WM_LATER, WPARAM(0), LPARAM(0));
            } else if message >= WM_APP {
                // Our own messages, a new taskbar, and Explorer's word that a reserved strip
                // must be asked for again: all carry plain numbers and mean the same later.
                post(message, wparam, lparam);
            }
            // SAFETY: as above.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
    }
}

fn run(shared: &Arc<Shared>) {
    // SAFETY: standard window-class registration; the class name and procedure live for the
    // whole program.
    unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            return;
        };
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
    }
    let Some(window) = hidden_window() else {
        log::error!("cannot create the desk window; running beside the taskbar");
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let state = State {
        shared: shared.clone(),
        window,
        exe,
        takeover: None,
        refused: None,
        refused_at: None,
        wished: false,
        patient_until: Instant::now() + PATIENCE,
        ending: false,
        stopping: false,
        owing: false,
        deliberate: false,
        ticking: false,
        trial_timer: false,
        said_dry: false,
        tops: Vec::new(),
        dock: None,
        shortcuts: Shortcuts::new(),
        retrying: false,
        keys: None,
        taps: false,
        // SAFETY: the name is a literal.
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        appbar_message: appbar::callback_message(),
    };
    // The window can be told to stop from the moment it is known, and is known before anything
    // is taken: a quit that arrives during the first look waits its turn and is then obeyed.
    STATE.with(|cell| *cell.borrow_mut() = Some(state));
    // Sequentially consistent, as is the flag that `stop` sets before it looks for this window:
    // `stop` does "closing := true, then read the window", this does "window := known, then read
    // closing", so at least one of them sees the other. A stop that finds no window to post to
    // therefore always meets a thread that sees `closing` and takes nothing.
    shared.desk.window.store(util::hwnd_id(window), Ordering::SeqCst);
    if shared.desk.is_closing() {
        log::info!("desk: stopped before the first look; nothing was taken");
    } else {
        with_state(State::sync);
        shared.desk.settle();
        runloop::run(None);
    }

    // The loop ends only after WM_STOP gave everything back. This covers the other ways out.
    if let Some(mut state) = STATE.with(|cell| cell.borrow_mut().take()) {
        state.stop();
    }
    shared.desk.window.store(0, Ordering::Relaxed);
    // SAFETY: our own timer and window, on the thread that made them.
    unsafe {
        let _ = KillTimer(Some(window), TIMER_KEEP);
        let _ = KillTimer(Some(window), TIMER_RETRY);
        let _ = KillTimer(Some(window), TIMER_TRIAL);
        let _ = DestroyWindow(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::sync::atomic::AtomicU32;
    use std::time::Instant;

    const SHORT: Duration = Duration::from_millis(40);

    #[test]
    fn room_is_kept_until_the_first_sign_of_an_end() {
        assert!(keeps_room(false, false, false));
        for signs in 1u8..8 {
            assert!(!keeps_room(signs & 1 != 0, signs & 2 != 0, signs & 4 != 0), "{signs:03b}");
        }
    }

    #[test]
    fn the_keyboard_hook_is_wanted_for_the_switcher_only_when_it_is_switched_on_and_the_program_is_not_leaving() {
        let mut settings = Settings::default();
        assert!(!settings.overview.app_switcher, "off to begin with");
        assert_eq!(hook_tasks(&settings, true, false), (true, false), "only the Windows key, as before");
        assert_eq!(hook_tasks(&settings, false, false), (false, false), "no hook at all while the taskbar is not hidden");
        settings.overview.app_switcher = true;
        assert_eq!(hook_tasks(&settings, false, false), (false, true), "the switcher needs no hidden taskbar: it works beside the taskbar too");
        assert_eq!(hook_tasks(&settings, true, false), (true, true));
        assert_eq!(hook_tasks(&settings, true, true), (true, false), "not once the program is leaving");
    }

    fn general(hide_taskbar: bool, in_place: bool) -> GeneralSettings {
        GeneralSettings { hide_taskbar, in_place, ..GeneralSettings::default() }
    }

    #[test]
    fn a_program_started_beside_the_taskbar_hides_it_only_for_a_person_who_kept_it_away_or_is_trying() {
        // The switch of a plain start is on by default, and says nothing here.
        assert!(GeneralSettings::default().hide_taskbar);
        assert!(!taskbar_wanted(Mode::Beside, &GeneralSettings::default(), false, false, false), "a start with the settings as they come");
        assert!(!taskbar_wanted(Mode::Beside, &general(false, false), false, false, false));
        assert!(taskbar_wanted(Mode::Beside, &general(false, true), false, false, false), "kept");
        assert!(taskbar_wanted(Mode::Beside, &general(true, true), false, false, false));
        assert!(taskbar_wanted(Mode::Beside, &GeneralSettings::default(), true, false, false), "a trial runs");
        assert!(taskbar_wanted(Mode::Beside, &general(false, true), true, false, false));
    }

    #[test]
    fn full_mode_follows_its_own_switch_and_knows_neither_the_kept_setting_nor_a_trial() {
        assert!(taskbar_wanted(Mode::Full, &general(true, false), false, false, false));
        assert!(!taskbar_wanted(Mode::Full, &general(false, false), false, false, false));
        assert!(!taskbar_wanted(Mode::Full, &general(false, true), false, false, false), "kept is for a start beside the taskbar");
        assert!(taskbar_wanted(Mode::default(), &GeneralSettings::default(), false, false, false), "a plain start, with nothing ever changed: one bar at the foot");
        assert!(!taskbar_wanted(Mode::Full, &general(false, false), true, false, false), "no trial of its own");
    }

    #[test]
    fn nothing_is_hidden_in_safe_mode_in_a_dry_run_or_once_the_program_is_leaving() {
        for (hide_taskbar, in_place, trial) in [(false, false, false), (true, false, false), (false, true, false), (false, false, true), (true, true, true)] {
            let settings = general(hide_taskbar, in_place);
            assert!(!taskbar_wanted(Mode::Safe, &settings, trial, false, false), "safe: {hide_taskbar} {in_place} {trial}");
            for mode in [Mode::Safe, Mode::Beside, Mode::Full] {
                assert!(!taskbar_wanted(mode, &settings, trial, true, false), "dry: {mode:?} {hide_taskbar} {in_place} {trial}");
                assert!(!taskbar_wanted(mode, &settings, trial, false, true), "leaving: {mode:?} {hide_taskbar} {in_place} {trial}");
            }
        }
    }

    #[test]
    fn beside_the_taskbar_it_is_never_wanted_away_without_the_kept_setting_or_a_trial() {
        // The rule that matters most to who starts with `--beside`, over every combination: no one has pressed Keep and none is trying, and it stays.
        for bits in 0u8..32 {
            let (hide_taskbar, in_place, trial, dry, leaving) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0, bits & 16 != 0);
            let wanted = taskbar_wanted(Mode::Beside, &general(hide_taskbar, in_place), trial, dry, leaving);
            assert!(!wanted || in_place || trial, "{bits:05b}");
        }
    }

    #[test]
    fn the_taskbar_goes_only_when_nothing_forbids_it_a_guard_watches_and_the_heartbeat_runs_in_that_order() {
        use std::cell::Cell;
        let (guard_asked, beat_asked) = (Cell::new(0), Cell::new(0));
        let ask = |forbidden, guarded: bool, beats: bool| {
            guard_asked.set(0);
            beat_asked.set(0);
            let why = why_not_hidden(
                forbidden,
                || {
                    guard_asked.set(guard_asked.get() + 1);
                    guarded
                },
                || {
                    assert_eq!(guard_asked.get(), 1, "the heartbeat is started once the guard is there, and not before");
                    beat_asked.set(beat_asked.get() + 1);
                    beats
                },
            );
            (why, guard_asked.get(), beat_asked.get())
        };
        assert_eq!(ask(None, true, true), (None, 1, 1), "everything is there");
        assert_eq!(ask(None, false, true), (Some("no-guard"), 1, 0), "no guard: no heartbeat is started for a taskbar that stays");
        assert_eq!(ask(None, true, false), (Some("no-guard"), 1, 1), "a heartbeat that cannot be started: nothing is hidden");
        assert_eq!(ask(Some("unwatched"), true, true), (Some("unwatched"), 0, 0), "forbidden: neither is started, and the reason is told as it is");
    }

    #[test]
    fn a_taskbar_that_is_not_there_yet_is_waited_for_and_one_left_alone_for_a_reason_is_not_tried_at_every_look() {
        let nobody = || -> bool { unreachable!("nobody asks for the guard here") };
        assert!(may_try(None, false, nobody) && may_try(None, true, nobody));
        assert!(may_try(Some("no-taskbar"), true, nobody), "Explorer may simply not be up yet");
        assert!(!may_try(Some("no-taskbar"), false, nobody), "but not for ever");
        for reason in ["not-at-bottom", "no-record", "unwatched", "auto-hide", "ghost"] {
            assert!(!may_try(Some(reason), true, nobody), "{reason}");
        }
    }

    #[test]
    fn a_guard_that_was_slow_to_start_is_looked_for_and_not_started_again() {
        assert!(!may_try(Some("no-guard"), true, || false), "not there yet");
        assert!(may_try(Some("no-guard"), true, || true), "it has come after all: the taskbar goes");
        assert!(!may_try(Some("no-guard"), false, || unreachable!("later nobody looks for it")));
        assert!(ticks_wanted(false, false, false, true), "and there are looks to find it");
    }

    #[test]
    fn a_taskbar_that_is_shown_for_now_stays_until_the_settings_are_followed_again_and_ends_a_trial() {
        let desk = Desk::default();
        assert!(!desk.is_shown_for_now(), "a start is in the taskbar's place, whatever the run before ended with");
        assert!(lock(&desk.trial).ask());
        desk.show_for_now();
        assert!(desk.is_shown_for_now() && !lock(&desk.trial).is_asked());
        desk.follow_settings();
        assert!(!desk.is_shown_for_now());
        desk.follow_settings();
        assert!(!desk.is_shown_for_now(), "with nothing shown for now it is nothing");
    }

    #[test]
    fn the_word_for_the_taskbar_says_hidden_first_then_for_now_then_the_reason() {
        assert_eq!(taskbar_word(true, true, Some("ghost")), "hidden", "what is true counts, also in the moment before it comes back");
        assert_eq!(taskbar_word(false, true, None), "for-now");
        assert_eq!(taskbar_word(false, true, Some("no-guard")), "for-now");
        assert_eq!(taskbar_word(false, false, Some("no-guard")), "no-guard");
        assert_eq!(taskbar_word(false, false, None), "shown");
    }

    #[test]
    fn a_refused_taskbar_is_tried_again_for_a_new_wish_at_once_and_for_another_change_only_after_a_rest() {
        for mode in [Mode::Full, Mode::Beside] {
            assert!(forgets_reason(mode, true, true, false, false), "{mode:?}: the switch, or a trial that was asked for");
            assert!(forgets_reason(mode, true, false, true, true), "{mode:?}: another setting, a while later");
            assert!(!forgets_reason(mode, true, false, true, false), "{mode:?}: each step of a slider would hold the desk for five seconds");
            assert!(!forgets_reason(mode, true, false, false, true), "{mode:?}: and the look each second is no wish at all");
        }
        // Taken back, a plain start has nothing more to say. Beside the taskbar the reason stays to be read.
        assert!(forgets_reason(Mode::Full, false, false, true, false));
        assert!(!forgets_reason(Mode::Beside, false, false, true, true));
        assert!(!forgets_reason(Mode::Full, false, true, false, true), "a look is no change");
    }

    #[test]
    fn an_unfinished_hand_back_is_finished_in_every_mode_that_can_owe_one() {
        for mode in [Mode::Beside, Mode::Full] {
            assert!(hand_back_owed(mode, true), "{mode:?}: a record is a taskbar that is owed");
            assert!(!hand_back_owed(mode, false), "{mode:?}: and no record is none");
        }
        assert!(!hand_back_owed(Mode::Safe, true), "safe mode touches nothing, whatever it finds");
        // It is looked at each second while it is owed, or a taskbar that Explorer's restart interrupted would wait for something else to wake
        // the thread.
        assert!(ticks_wanted(false, false, true, false));
    }

    #[test]
    fn the_look_each_second_runs_only_while_there_is_something_to_see_to() {
        // None for a person who has the taskbar back, or never gave it away.
        assert!(!ticks_wanted(false, false, false, false));
        // And one while the taskbar is hidden, a trial runs, a hand-back is owed or Explorer is waited for.
        assert!(ticks_wanted(true, false, false, false));
        assert!(ticks_wanted(false, true, false, false));
        assert!(ticks_wanted(false, false, true, false));
        assert!(ticks_wanted(false, false, false, true));
    }

    /// A desk with a make-believe taskbar, on which a look does what it does on the real one (`see_to`).
    struct Pretend {
        desk: Desk,
        clock: Cell<Instant>,
        hidden: Cell<bool>,
        /// Whether Windows lets it be hidden.
        takes: Cell<bool>,
        /// How long it is until the taskbar has gone: the guard starts first, and Explorer has to answer.
        slow: Cell<Duration>,
        /// The guard has gone and no other can be started; what is left of the hand-back is then owed.
        unguarded: Cell<bool>,
        owed: Cell<bool>,
    }

    impl Hands for &Pretend {
        fn is_hidden(&self) -> bool {
            self.hidden.get()
        }

        fn hide(&mut self) {
            self.clock.set(self.clock.get() + self.slow.take());
            self.hidden.set(self.takes.get());
        }

        fn bring_back(&mut self) {
            self.hidden.set(false);
        }

        fn watch_over(&mut self) {
            if self.unguarded.get() {
                self.hidden.set(false);
                self.owed.set(true);
            }
        }

        fn finish(&mut self) {
            self.owed.set(false);
        }

        fn clock(&self) -> Instant {
            self.clock.get()
        }
    }

    impl Pretend {
        fn new() -> Pretend {
            let desk = Desk::default();
            assert!(desk.life.begin(), "a thread that runs");
            Pretend {
                desk,
                clock: Cell::new(Instant::now()),
                hidden: Cell::new(false),
                takes: Cell::new(true),
                slow: Cell::new(Duration::ZERO),
                unguarded: Cell::new(false),
                owed: Cell::new(false),
            }
        }

        fn look(&self, now: Instant, in_place: bool) -> Option<Instant> {
            let (trying, _, settings) = look_at_wish(&self.desk.trial, now, || general(false, in_place));
            let wanted = taskbar_wanted(Mode::Beside, &settings, trying, false, false);
            if trying && !wanted {
                lock(&self.desk.trial).end();
            }
            self.clock.set(now);
            see_to(&mut &*self, &self.desk.trial, wanted)
        }
    }

    #[test]
    fn a_trial_hides_the_taskbar_for_twenty_seconds_and_then_gives_it_back_by_itself() {
        let start = Instant::now();
        let rig = Pretend::new();
        assert!(!rig.hidden.get());
        rig.desk.ask_trial().unwrap();
        assert_eq!(rig.look(start, false), Some(start + crate::trial::LENGTH), "the time runs from the moment it is hidden");
        assert!(rig.hidden.get());
        assert_eq!(rig.desk.trial_left(start + Duration::from_secs(3)), Some(17));
        assert!(rig.look(start + Duration::from_secs(19), false).is_some() && rig.hidden.get(), "still there in the last second");
        assert_eq!(rig.look(start + Duration::from_secs(20), false), None);
        assert!(!rig.hidden.get(), "back at the very moment, and nothing was written into the settings");
        assert_eq!(rig.desk.trial_left(start + Duration::from_secs(20)), None);
        assert!(rig.desk.ask_trial().is_ok(), "and another can be tried");
    }

    #[test]
    fn the_twenty_seconds_begin_when_the_taskbar_is_gone_however_long_that_took() {
        let start = Instant::now();
        let rig = Pretend::new();
        rig.slow.set(Duration::from_secs(25));
        rig.desk.ask_trial().unwrap();
        let gone = start + Duration::from_secs(25);
        assert_eq!(rig.look(start, false), Some(gone + crate::trial::LENGTH));
        assert_eq!(rig.desk.trial_left(gone), Some(20), "all of them, though hiding it took longer than a trial lasts");
        assert_eq!(rig.look(gone + Duration::from_secs(1), false), Some(gone + crate::trial::LENGTH), "and a later look adds nothing");
    }

    #[test]
    fn a_taskbar_brought_back_because_its_guard_has_gone_is_all_the_way_back_in_the_same_look() {
        let start = Instant::now();
        let rig = Pretend::new();
        rig.desk.ask_trial().unwrap();
        assert!(rig.look(start, false).is_some() && rig.hidden.get());
        rig.unguarded.set(true);
        assert_eq!(rig.look(start + Duration::from_secs(1), false), None, "and the trial is over with it");
        assert!(!rig.hidden.get());
        assert!(!rig.owed.get(), "what was left of the hand-back does not wait for the next look");
    }

    #[test]
    fn whoever_asks_for_a_trial_is_answered_also_when_it_changed_nothing() {
        let refused = Report { taskbar: "not-at-bottom", ..Report::default() };
        let mut report = Report::default();
        assert!(to_tell(&mut report, refused.clone(), true), "turned down for the first time");
        assert_eq!(report.taskbar, "not-at-bottom");
        assert!(to_tell(&mut report, refused.clone(), true), "and for the same reason again: the page waits for an answer");
        assert!(!to_tell(&mut report, refused, false), "the look each second tells nothing new");
        assert!(to_tell(&mut report, Report::default(), false), "a change is always told");
        assert_eq!(report.taskbar, "shown");
    }

    #[test]
    fn a_trial_that_windows_refuses_is_over_at_once_and_does_not_try_again() {
        let start = Instant::now();
        let rig = Pretend::new();
        rig.takes.set(false);
        rig.desk.ask_trial().unwrap();
        assert_eq!(rig.look(start, false), None);
        assert!(!rig.hidden.get());
        assert!(!lock(&rig.desk.trial).wants(start), "nothing waits for a taskbar that cannot go");
        assert_eq!(rig.look(start + Duration::from_secs(1), false), None);
        assert!(!rig.hidden.get(), "the next look does not hide it");
    }

    #[test]
    fn put_it_back_is_heard_whenever_it_comes() {
        let start = Instant::now();
        let rig = Pretend::new();
        rig.desk.ask_trial().unwrap();
        rig.look(start, false);
        assert!(rig.hidden.get());
        assert!(rig.desk.end_trial());
        rig.look(start + Duration::from_secs(1), false);
        assert!(!rig.hidden.get(), "back at the next look");
        assert!(!rig.desk.end_trial(), "and a second answer is nothing");

        // Said while the taskbar is still being hidden: the thread that did not hear does not begin a trial that nobody wants.
        rig.desk.ask_trial().unwrap();
        let (_, asked) = look_at_trial(&rig.desk.trial, start + Duration::from_secs(2));
        assert!(asked);
        rig.desk.end_trial();
        // The taskbar went just after, since the thread had not heard: no trial begins for it.
        rig.hidden.set(true);
        assert_eq!(follow_trial(&rig.desk.trial, true, start + Duration::from_secs(2)), None);
        rig.look(start + Duration::from_secs(3), false);
        assert!(!rig.hidden.get(), "what was hidden meanwhile is given back at the next look");
    }

    #[test]
    fn a_trial_is_not_started_twice_and_not_before_the_desk_runs_or_once_it_is_stopping() {
        let idle = Desk::default();
        assert_eq!(idle.ask_trial(), Err(TrialRefusal::NotRunning), "the desk has not started");
        let rig = Pretend::new();
        assert_eq!(rig.desk.ask_trial(), Ok(()));
        assert_eq!(rig.desk.ask_trial(), Err(TrialRefusal::Busy));
        rig.desk.life.closing.store(true, Ordering::SeqCst);
        assert_eq!(rig.desk.ask_trial(), Err(TrialRefusal::NotRunning), "nothing is begun once the program is ending");
    }

    #[test]
    fn a_trial_asked_for_while_the_program_is_leaving_is_dropped_and_never_hides_anything() {
        let start = Instant::now();
        let rig = Pretend::new();
        rig.desk.ask_trial().unwrap();
        let (trying, _) = look_at_trial(&rig.desk.trial, start);
        assert!(trying);
        assert!(!taskbar_wanted(Mode::Beside, &general(false, false), trying, false, true));
        lock(&rig.desk.trial).end();
        assert_eq!(follow_trial(&rig.desk.trial, false, start), None);
        assert!(!lock(&rig.desk.trial).wants(start));
    }

    #[test]
    fn keep_writes_the_setting_while_the_trial_still_runs_and_ends_the_trial_after() {
        let start = Instant::now();
        let rig = Pretend::new();
        rig.desk.ask_trial().unwrap();
        rig.look(start, false);
        let kept_at = start + Duration::from_secs(5);
        let mut said = Vec::new();
        let desk = &rig.desk;
        assert!(desk.keep_trial(kept_at, || said.push(desk.trial_runs(kept_at))));
        assert_eq!(said, [true], "the setting is written while the trial is still there");
        assert_eq!(desk.trial_left(kept_at), None, "and the trial is over after");
        // A look that finds the trial over finds the setting on: the taskbar stays.
        rig.look(start + Duration::from_secs(6), true);
        assert!(rig.hidden.get());
        // Switched off: it is back at the next look, without a question.
        rig.look(start + Duration::from_secs(7), false);
        assert!(!rig.hidden.get());
    }

    #[test]
    fn a_trial_that_runs_out_between_the_check_of_keep_and_its_write_is_kept_all_the_same() {
        // `keep_trial` checks the time, writes the setting and ends the trial without a lock over the three, and the thread that counts can find
        // the time out in between. The person answered in time by the clock that was read when the answer came, so it is kept: the thread's look
        // gives the taskbar back (the setting is not on yet), and the write, which wakes the thread, has the next look hide it again.
        let start = Instant::now();
        let rig = Pretend::new();
        rig.desk.ask_trial().unwrap();
        rig.look(start, false);
        let in_place = Cell::new(false);
        let kept = rig.desk.keep_trial(start + crate::trial::LENGTH - Duration::from_millis(1), || {
            rig.look(start + crate::trial::LENGTH, in_place.get());
            assert!(!rig.hidden.get(), "the thread found the time out before the setting was written, and gave the taskbar back");
            in_place.set(true);
        });
        assert!(kept, "the page is told Keep was heard");
        assert_eq!(rig.desk.trial_left(start + crate::trial::LENGTH), None);
        rig.look(start + crate::trial::LENGTH + Duration::from_millis(20), in_place.get());
        assert!(rig.hidden.get(), "the next look finds the setting on and hides it again");
        for second in 1..5 {
            rig.look(start + crate::trial::LENGTH + Duration::from_secs(second), in_place.get());
            assert!(rig.hidden.get(), "and it stays, as a kept taskbar does");
        }
    }

    #[test]
    fn a_look_reads_the_trial_before_the_settings() {
        // Keep writes the setting and ends the trial after it, so a look that finds the trial over must find the setting on, and that needs the
        // trial to be read first. A look that is told of the settings is shown here to have looked at the trial already.
        let start = Instant::now();
        let rig = Pretend::new();
        rig.desk.ask_trial().unwrap();
        rig.look(start, false);
        let seen = Cell::new(None);
        look_at_wish(&rig.desk.trial, start + crate::trial::LENGTH, || seen.set(Some(lock(&rig.desk.trial).until())));
        assert_eq!(seen.get(), Some(None), "when the settings were read, the trial was out of time and had ended");
    }

    #[test]
    fn keep_is_for_a_trial_that_runs_with_time_left_and_by_the_cores_clock() {
        let start = Instant::now();
        let rig = Pretend::new();
        let mut written = 0;
        assert!(!rig.desk.keep_trial(start, || written += 1), "no trial");
        rig.desk.ask_trial().unwrap();
        assert!(!rig.desk.keep_trial(start, || written += 1), "asked for and not hidden yet: there is no question to answer");
        rig.look(start, false);
        assert!(!rig.desk.keep_trial(start + crate::trial::LENGTH, || written += 1), "at the moment it is over, it is over");
        assert!(rig.desk.keep_trial(start + crate::trial::LENGTH - Duration::from_millis(1), || written += 1), "in the last moment it is kept");
        assert_eq!(written, 1);
        assert!(!rig.desk.keep_trial(start + Duration::from_secs(1), || written += 1), "the second Keep finds nothing to keep");
        assert_eq!(written, 1);
    }

    #[test]
    fn a_trial_that_nobody_answers_runs_out_whatever_the_page_does() {
        // The core counts: nothing here is told by a page, and nothing is written.
        let start = Instant::now();
        let rig = Pretend::new();
        rig.desk.ask_trial().unwrap();
        rig.look(start, false);
        for second in 1..20 {
            assert!(rig.look(start + Duration::from_secs(second), false).is_some() && rig.hidden.get(), "second {second}");
        }
        assert_eq!(rig.look(start + Duration::from_millis(20_001), false), None);
        assert!(!rig.hidden.get());
    }

    #[test]
    fn the_report_says_when_a_trial_begins_and_ends_and_not_how_many_seconds_are_left() {
        let mut report = Report::default();
        let before = serde_json::to_value(&report).unwrap();
        report.trial = true;
        assert_ne!(report, Report::default(), "so that the pages hear of it");
        assert_eq!(serde_json::to_value(&report).unwrap(), before, "and the page asks for the seconds");
    }

    #[test]
    fn the_strip_of_the_dock_counts_on_its_display_only() {
        let desk = Desk::default();
        let display = PxRect::new(0, 0, 1920, 1200);
        let (below, beside) = (PxRect::new(0, 1046, 1920, 1140), PxRect::new(0, 35, 94, 1140));
        assert_eq!(desk.dock_strip(display), None, "no strip is held");
        assert!(desk.note_strip(Some((display, Side::Bottom, below))));
        assert_eq!(desk.dock_strip(display), Some((Side::Bottom, below)));
        assert!(!desk.note_strip(Some((display, Side::Bottom, below))), "the same again is no change");
        // Another display, or the same one with another shape: what is held says nothing about it.
        assert_eq!(desk.dock_strip(PxRect::new(0, 0, 2560, 1440)), None);
        assert!(desk.note_strip(Some((display, Side::Left, beside))));
        assert!(desk.note_strip(None) && !desk.note_strip(None));
        assert_eq!(desk.dock_strip(display), None);
    }

    #[test]
    fn what_became_of_a_shortcut_is_said_in_one_word() {
        assert_eq!(became_of("Alt+Space", true), "on");
        assert_eq!(became_of("Alt+Space", false), "taken");
        assert_eq!(became_of("", false), "off");
        assert_eq!(became_of("Alt+Banana", false), "invalid");
        assert_eq!(serde_json::to_value(Report::default()).unwrap()["overviewShortcut"], "off");
    }

    #[test]
    fn each_shortcut_has_its_own_setting() {
        let settings = Settings::default();
        let chords = SHORTCUTS.map(|(action, chord)| (action, chord(&settings)));
        assert_eq!(chords, [("open-search", "Alt+Space"), ("open-overview", "Win+Ctrl+Up"), ("open-app-overview", "Win+Ctrl+Down")]);
    }

    /// The shortcuts with a make-believe Windows: the chords in `others` are held by other programs, and a chord that is held
    /// already (by us too) is refused, as Windows does.
    struct Keys {
        settings: Settings,
        slots: Shortcuts<u32>,
        others: Vec<&'static str>,
        /// What we hold: the registration and its chord.
        held: RefCell<Vec<(u32, String)>>,
        /// The chord of each ask to Windows.
        asks: RefCell<Vec<String>>,
        next: std::cell::Cell<u32>,
        now: Instant,
    }

    impl Keys {
        fn new() -> Keys {
            Keys {
                settings: Settings::default(),
                slots: Shortcuts::new(),
                others: Vec::new(),
                held: RefCell::default(),
                asks: RefCell::default(),
                next: std::cell::Cell::new(0),
                now: Instant::now(),
            }
        }

        /// One go at `bind_shortcuts`, while a game has the display or not.
        fn bind(&mut self, paused: bool) -> [Try; SHORTCUTS.len()] {
            let (asked, hold) = (chords_wanted(&self.settings, false), chords_wanted(&self.settings, paused));
            let (others, held, asks, next) = (&self.others, &self.held, &self.asks, &self.next);
            let register = |_: usize, chord: &str| {
                asks.borrow_mut().push(chord.to_owned());
                let held_already = held.borrow().iter().any(|(_, held)| held == chord);
                if Chord::parse(chord).is_none() || others.contains(&chord) || held_already {
                    return None;
                }
                next.set(next.get() + 1);
                held.borrow_mut().push((next.get(), chord.to_owned()));
                Some(next.get())
            };
            let release = |registration: u32| held.borrow_mut().retain(|(held, _)| *held != registration);
            self.slots.bind(asked, hold, self.now, register, release)
        }

        fn later(&mut self, seconds: u64) {
            self.now += Duration::from_secs(seconds);
        }

        fn held(&self) -> Vec<String> {
            let mut chords: Vec<String> = self.held.borrow().iter().map(|(_, chord)| chord.clone()).collect();
            chords.sort();
            chords
        }

        fn asks(&self) -> usize {
            self.asks.borrow().len()
        }
    }

    const ALL: [&str; 3] = ["Alt+Space", "Win+Ctrl+Down", "Win+Ctrl+Up"];

    #[test]
    fn shortcuts_chords_wanted_are_none_while_a_game_has_the_display() {
        let mut settings = Settings::default();
        assert_eq!(chords_wanted(&settings, false), ["Alt+Space", "Win+Ctrl+Up", "Win+Ctrl+Down"]);
        assert_eq!(chords_wanted(&settings, true), ["", "", ""]);
        settings.search.shortcut = "  Alt+F1 ".to_owned();
        assert_eq!(chords_wanted(&settings, false)[0], "Alt+F1", "trimmed");
        settings.search.shortcut.clear();
        assert_eq!(chords_wanted(&settings, false)[0], "");
    }

    #[test]
    fn shortcuts_a_refused_one_is_asked_for_again_about_five_seconds_later() {
        let at = Instant::now();
        let later = |millis: u64| at + Duration::from_millis(millis);
        assert!(!retry_due(at, at));
        assert!(!retry_due(at, later(1000)));
        assert!(!retry_due(at, later(4400)));
        assert!(retry_due(at, later(4600)), "a timer that comes a little early is not wasted");
        assert!(retry_due(at, later(5000)));
        assert!(retry_due(at, later(60_000)));
        assert!(!retry_due(later(1000), at), "a clock that went back is not a reason to ask");
    }

    #[test]
    fn shortcuts_are_let_go_of_while_a_game_has_the_display_and_taken_again_after() {
        let mut keys = Keys::new();
        keys.bind(false);
        assert_eq!(keys.held(), ALL);
        assert_eq!(keys.asks(), 3);

        assert_eq!(keys.bind(true), [Try::Idle; 3]);
        assert!(keys.held().is_empty(), "a game has Alt+Space and the others to itself");
        keys.later(1);
        keys.bind(true);
        assert_eq!((keys.held().len(), keys.asks()), (0, 3), "nothing is asked for while the game goes on");

        keys.later(1);
        assert_eq!(keys.bind(false), [Try::Got; 3]);
        assert_eq!(keys.held(), ALL);
        assert_eq!(keys.asks(), 6);
        assert_eq!(keys.bind(false), [Try::Idle; 3], "and then they are left alone");
    }

    #[test]
    fn shortcuts_are_reported_as_before_while_a_game_has_the_display() {
        let mut keys = Keys::new();
        keys.others.push("Win+Ctrl+Up");
        keys.bind(false);
        let before = keys.slots.became();
        assert_eq!(before, ["on", "taken", "on"]);
        keys.later(1);
        keys.bind(true);
        assert_eq!(keys.slots.became(), before, "not off, and not taken: the settings are not told of the game");
        keys.later(1);
        keys.bind(false);
        assert_eq!(keys.slots.became(), before);
    }

    #[test]
    fn shortcuts_a_refused_one_is_asked_for_again_when_due_and_said_once() {
        let mut keys = Keys::new();
        keys.others.push("Alt+Space");
        assert_eq!(keys.bind(false), [Try::Refused, Try::Got, Try::Got], "the first refusal is said");
        assert!(keys.slots.any_taken());
        assert_eq!(keys.asks(), 3);

        keys.later(1);
        assert_eq!(keys.bind(false), [Try::Idle; 3]);
        keys.later(1);
        assert_eq!(keys.bind(false), [Try::Idle; 3], "the look of the desk each second is no reason to ask");
        assert_eq!(keys.asks(), 3);

        keys.later(3);
        assert_eq!(keys.bind(false)[0], Try::RefusedAgain, "asked again once five seconds are over, and not said again");
        assert_eq!(keys.asks(), 4);
        keys.later(5);
        assert_eq!(keys.bind(false)[0], Try::RefusedAgain);

        keys.others.clear();
        keys.later(1);
        assert_eq!(keys.bind(false)[0], Try::Idle, "not before it is due");
        keys.later(4);
        assert_eq!(keys.bind(false)[0], Try::GotAtLast, "got at last, and said");
        assert_eq!(keys.held(), ALL);
        assert_eq!(keys.slots.became(), ["on"; 3]);
        assert!(!keys.slots.any_taken(), "the timer is not needed any more");
        keys.later(30);
        assert_eq!(keys.bind(false), [Try::Idle; 3]);
    }

    #[test]
    fn shortcuts_that_a_program_took_again_after_a_game_are_said_again() {
        let mut keys = Keys::new();
        keys.bind(false);
        keys.later(1);
        keys.bind(true);
        // While the game goes on, another program takes the chord that we let go of.
        keys.others.push("Alt+Space");
        keys.later(1);
        assert_eq!(keys.bind(false)[0], Try::Refused);
        assert_eq!(keys.slots.became()[0], "taken");
    }

    #[test]
    fn shortcuts_a_refused_one_is_not_asked_for_while_a_game_has_the_display() {
        let mut keys = Keys::new();
        keys.others.push("Alt+Space");
        keys.bind(false);
        assert_eq!(keys.asks(), 3);
        keys.later(20);
        keys.bind(true);
        keys.later(20);
        keys.bind(true);
        assert_eq!(keys.asks(), 3, "the retries wait for the game");
        keys.bind(false);
        assert_eq!(keys.asks(), 6, "and once it is gone, all that are wanted are asked for, the refused one too as it is long due");
    }

    #[test]
    fn shortcuts_an_invalid_chord_is_not_asked_for_again() {
        let mut keys = Keys::new();
        keys.settings.search.shortcut = "Alt+Banana".to_owned();
        assert_eq!(keys.bind(false)[0], Try::Refused);
        assert_eq!(keys.slots.became()[0], "invalid");
        assert!(!keys.slots.any_taken(), "waiting for it would never end");
        keys.later(60);
        keys.bind(false);
        assert_eq!(keys.asks(), 3);
    }

    #[test]
    fn shortcuts_a_changed_chord_starts_over_without_waiting() {
        let mut keys = Keys::new();
        keys.others.push("Alt+Space");
        keys.bind(false);
        keys.settings.search.shortcut = "Alt+F1".to_owned();
        keys.later(1);
        assert_eq!(keys.bind(false)[0], Try::Got, "the new chord has nothing to do with the refusal of the old one");
        assert_eq!(keys.held(), ["Alt+F1", "Win+Ctrl+Down", "Win+Ctrl+Up"]);
        keys.settings.search.shortcut = "Alt+F2".to_owned();
        keys.bind(false);
        assert_eq!(keys.held(), ["Alt+F2", "Win+Ctrl+Down", "Win+Ctrl+Up"], "the old one is let go of");
    }

    #[test]
    fn shortcuts_can_swap_their_chords() {
        let mut keys = Keys::new();
        keys.bind(false);
        keys.settings.search.shortcut = "Win+Ctrl+Up".to_owned();
        keys.settings.overview.shortcut = "Alt+Space".to_owned();
        assert_eq!(keys.bind(false)[..2], [Try::Got; 2], "each is let go of before either is asked for");
        assert_eq!(keys.held(), ALL);
    }

    #[test]
    fn shortcuts_a_chord_set_during_a_game_is_taken_when_it_is_gone() {
        let mut keys = Keys::new();
        keys.bind(false);
        keys.bind(true);
        keys.settings.search.shortcut = "Alt+F1".to_owned();
        keys.bind(true);
        assert!(keys.held().is_empty());
        assert_eq!(keys.slots.became()[0], "on");
        keys.bind(false);
        assert_eq!(keys.held(), ["Alt+F1", "Win+Ctrl+Down", "Win+Ctrl+Up"]);
    }

    #[test]
    fn shortcuts_without_a_chord_are_off_and_never_asked_for() {
        let mut keys = Keys::new();
        keys.settings.search.shortcut.clear();
        keys.bind(false);
        assert_eq!((keys.slots.became()[0], keys.asks()), ("off", 2));
        assert!(!keys.slots.any_taken());
        keys.bind(true);
        keys.bind(false);
        assert_eq!(keys.slots.became()[0], "off");
    }

    #[test]
    fn shortcuts_are_all_given_back_and_forgotten_at_the_end() {
        let mut keys = Keys::new();
        keys.others.push("Win+Ctrl+Up");
        keys.bind(false);
        let (held, mut released) = (&keys.held, 0);
        keys.slots.release_all(|registration| {
            released += 1;
            held.borrow_mut().retain(|(held, _)| *held != registration);
        });
        assert_eq!(released, 2);
        assert!(keys.held().is_empty());
        assert_eq!(keys.slots.became(), ["off"; 3]);
        assert!(!keys.slots.any_taken());
    }

    #[test]
    fn shortcuts_the_desk_is_told_of_a_game_only_when_that_changes() {
        let desk = Desk::default();
        assert!(!desk.game(false));
        assert!(desk.game(true));
        assert!(!desk.game(true));
        assert!(desk.playing.load(Ordering::SeqCst));
        assert!(desk.game(false));
        assert!(!desk.game(false));
    }

    #[test]
    fn nothing_is_done_once_the_desk_is_being_stopped() {
        assert!(may_act(false, false));
        assert!(!may_act(true, false), "this thread has seen the stop");
        assert!(!may_act(false, true), "the stop has been asked for and this thread has not seen it yet");
        assert!(!may_act(true, true));
    }

    /// What a test needs to watch `hand_to_main`: the job that was posted, how often `post` was asked,
    /// how often the opening ran, and the desk's `closing` flag.
    struct Rig {
        posted: RefCell<Option<Box<dyn FnOnce() + Send>>>,
        asked: std::cell::Cell<u32>,
        opened: Arc<AtomicU32>,
        closing: Arc<AtomicBool>,
    }

    impl Rig {
        fn new() -> Rig {
            Rig { posted: RefCell::new(None), asked: std::cell::Cell::new(0), opened: Arc::new(AtomicU32::new(0)), closing: Arc::new(AtomicBool::new(false)) }
        }

        fn tap(&self, stopping: bool, post_works: bool) -> Handover {
            let (seen, count) = (self.closing.clone(), self.opened.clone());
            hand_to_main(
                stopping,
                move || seen.load(Ordering::SeqCst),
                move || {
                    count.fetch_add(1, Ordering::SeqCst);
                },
                |job| {
                    self.asked.set(self.asked.get() + 1);
                    if post_works {
                        *self.posted.borrow_mut() = Some(job);
                        Ok(())
                    } else {
                        Err("the main thread's queue is gone")
                    }
                },
            )
        }

        fn run_the_job_on_the_main_thread(&self) {
            let job = self.posted.borrow_mut().take().expect("a job was posted");
            job();
        }
    }

    #[test]
    fn an_action_is_handed_to_the_main_thread_and_never_done_by_the_thread_that_asks() {
        let rig = Rig::new();
        assert_eq!(rig.tap(false, true), Handover::Handed);
        assert_eq!(rig.asked.get(), 1);
        assert_eq!(rig.opened.load(Ordering::SeqCst), 0, "the desk thread did not open it, so it did not wait for the main thread");
        rig.run_the_job_on_the_main_thread();
        assert_eq!(rig.opened.load(Ordering::SeqCst), 1, "the main thread opened it, once");
    }

    #[test]
    fn nothing_is_handed_over_once_the_desk_is_being_stopped() {
        let rig = Rig::new();
        assert_eq!(rig.tap(true, true), Handover::Refused, "this thread has seen the stop");
        rig.closing.store(true, Ordering::SeqCst);
        assert_eq!(rig.tap(false, true), Handover::Refused, "the stop has begun and this thread has not seen it yet");
        assert_eq!((rig.asked.get(), rig.opened.load(Ordering::SeqCst)), (0, 0));
    }

    #[test]
    fn a_stop_that_begins_after_the_hand_over_cancels_the_opening_on_the_main_thread() {
        let rig = Rig::new();
        assert_eq!(rig.tap(false, true), Handover::Handed);
        rig.closing.store(true, Ordering::SeqCst);
        rig.run_the_job_on_the_main_thread();
        assert_eq!(rig.opened.load(Ordering::SeqCst), 0, "asked again when the job runs");
    }

    #[test]
    fn a_main_thread_that_takes_no_more_work_is_not_waited_for() {
        let rig = Rig::new();
        assert_eq!(rig.tap(false, false), Handover::NotHanded);
        assert_eq!((rig.asked.get(), rig.opened.load(Ordering::SeqCst)), (1, 0), "asked once, nothing run, nothing waited for");
    }

    #[test]
    fn taps_are_opened_in_the_order_they_were_made() {
        // The queue to the main thread is first in, first out; two taps are two jobs that run in turn.
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut jobs: Vec<Box<dyn FnOnce() + Send>> = Vec::new();
        for n in 1..=2 {
            let seen = order.clone();
            let handed = hand_to_main(false, || false, move || seen.lock().unwrap().push(n), |job| {
                jobs.push(job);
                Ok::<(), ()>(())
            });
            assert_eq!(handed, Handover::Handed);
        }
        for job in jobs {
            job();
        }
        assert_eq!(*order.lock().unwrap(), [1, 2]);
    }

    #[test]
    fn a_stop_before_any_start_returns_true_and_no_start_follows_it() {
        let life = Life::default();
        let woken = AtomicU32::new(0);
        assert!(life.stop(Duration::from_secs(5), || { woken.fetch_add(1, Ordering::SeqCst); }));
        assert_eq!(woken.load(Ordering::SeqCst), 0, "nothing is running, so nobody is woken");
        assert!(life.is_closing());
        assert!(!life.begin(), "a start after a stop is refused");
        assert_eq!(life.phase(), Phase::NotStarted);
    }

    #[test]
    fn a_start_is_taken_once() {
        let life = Life::default();
        assert!(life.begin());
        assert_eq!(life.phase(), Phase::Running);
        assert!(!life.begin());
        life.end();
        assert_eq!(life.phase(), Phase::Ended);
        assert!(!life.begin(), "a thread that has ended is not started again");
    }

    #[test]
    fn a_stop_waits_for_the_thread_and_says_it_ended() {
        let life = Arc::new(Life::default());
        assert!(life.begin());
        let thread_life = life.clone();
        let worker = thread::spawn(move || {
            thread::sleep(SHORT);
            thread_life.end();
        });
        let woken = AtomicU32::new(0);
        assert!(life.stop(Duration::from_secs(10), || { woken.fetch_add(1, Ordering::SeqCst); }));
        assert_eq!(woken.load(Ordering::SeqCst), 1);
        assert_eq!(life.phase(), Phase::Ended);
        worker.join().unwrap();
    }

    #[test]
    fn a_stop_that_times_out_says_so_and_so_does_the_next_one() {
        let life = Life::default();
        assert!(life.begin());
        let started = Instant::now();
        assert!(!life.stop(SHORT, || {}));
        assert!(started.elapsed() >= SHORT);
        // The thread is still wedged. A second asker must not be told all is well.
        assert!(!life.stop(SHORT, || {}));
        assert!(!life.stop(Duration::ZERO, || {}));
        assert_eq!(life.phase(), Phase::Running);
        // Once it does end, every asker is told so.
        life.end();
        assert!(life.stop(Duration::ZERO, || {}));
    }

    #[test]
    fn two_stops_at_once_both_see_the_end() {
        let life = Arc::new(Life::default());
        assert!(life.begin());
        let askers: Vec<_> = (0..2)
            .map(|_| {
                let life = life.clone();
                thread::spawn(move || life.stop(Duration::from_secs(10), || {}))
            })
            .collect();
        thread::sleep(SHORT);
        life.end();
        for asker in askers {
            assert!(asker.join().unwrap());
        }
    }

    #[test]
    fn a_thread_that_leaves_any_way_ends_its_life() {
        let life = Life::default();
        assert!(life.begin());
        {
            let _end = EndOnDrop(&life);
            assert_eq!(life.phase(), Phase::Running);
        }
        assert_eq!(life.phase(), Phase::Ended);
        assert!(life.stop(Duration::ZERO, || {}));
    }

    #[test]
    fn a_start_and_a_stop_racing_never_leave_a_running_thread_unasked() {
        // Whichever wins, either the start is refused, or the stop saw the thread running and
        // woke it. Never "started, and nobody told it to stop".
        for _ in 0..200 {
            let life = Arc::new(Life::default());
            let woken = Arc::new(AtomicU32::new(0));
            let starter = {
                let life = life.clone();
                thread::spawn(move || life.begin())
            };
            let stopper = {
                let (life, woken) = (life.clone(), woken.clone());
                thread::spawn(move || {
                    life.stop(Duration::ZERO, || { woken.fetch_add(1, Ordering::SeqCst); });
                })
            };
            let started = starter.join().unwrap();
            stopper.join().unwrap();
            assert!(!started || woken.load(Ordering::SeqCst) == 1, "started={started}");
            assert!(started || woken.load(Ordering::SeqCst) == 0);
        }
    }

    #[test]
    fn the_phase_has_a_name_for_the_report() {
        assert_eq!(Phase::default().name(), "not-started");
        assert_eq!(Phase::Running.name(), "running");
        assert_eq!(Phase::Ended.name(), "ended");
    }
}
