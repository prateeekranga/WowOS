//! The watchdog: the one thread that never waits for the rest of the program.
//!
//! The program starts a web engine, and the engine can fail to come up (the computer is out of
//! memory, a leftover engine process is stuck, the runtime is missing). A start that waits for it
//! waits for ever, on the one thread that every other part of the program is waiting for, and a
//! person whose taskbar is hidden then has no bar either. So this thread is started first,
//! before anything that can wait, and it owns every limit:
//!
//! - how long the start-up may take, and how long the bar and the dock pages may take to report
//!   in after that;
//! - `--quit-after`, counted from the start of the process;
//! - a clock on every ending, so that no wait on the way out can hold the process for ever.
//!
//! It also keeps the gate: the taskbar is not touched until the bar page and the dock page have
//! both reported in and the first look has put them on screen. A limit that is missed before that
//! therefore ends the program having taken nothing, and says so.
//!
//! It does not depend on the event loop for anything it must do. The one exception is the polite
//! request at `--quit-after` (the same as the menu's Quit), which is only made when the loop has
//! started; the exit clock backs it up. Every other ending is the thread ending the process
//! itself, with `TerminateProcess`, because a thread that asks the loop to end the program gets
//! its answer only after the very call that is stuck returns.
//!
//! Everything it decides is in [`decide`], which is pure.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::taskbar::{self, Outcome, Whose};
use wowos_shell::util;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, IsHungAppWindow, IsWindow, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW, SM_SHUTTINGDOWN,
};
use windows::core::HSTRING;

use crate::desk;
use crate::options::Options;
use crate::store::{Shared, lock};

// The limits. Every one is a number with a reason; none of the design depends on the number.

/// How long the start may take before the web engine is even asked for. Covers the restore of a
/// taskbar left hidden by a run that died, which can wait on Explorer for up to 30 seconds.
const PRE_SETUP_BY: Duration = Duration::from_secs(120);
/// How long the setup may take, from the moment it begins. Observed: under two seconds. A false
/// alarm costs a relaunch; a miss leaves a process with no window that never ends.
const SETUP_BY: Duration = Duration::from_secs(45);
/// How long the bar and dock pages may take to report in, and the first look to put them on
/// screen, once the setup has returned. They normally do within a second or two. A development
/// build may be asked to compile the page first, and a first start on a slow disk, or with a virus
/// scanner reading the new web data folder, can take far longer than usual. Nothing is taken from
/// the person until the pages are up, so a long limit costs only patience, while a short one gives
/// a false alarm to a computer that is merely slow: the same number for every build.
const PAGES_BY: Duration = Duration::from_secs(45);
/// How long an ending may take, from the first sign of it. The desk is given at most 8 seconds,
/// the settings file 2 and the status thread 2, so this is their sum with a margin.
const EXIT_GRACE: Duration = Duration::from_secs(15);
/// How long the hand-back of the taskbar may take in all when the program gives up.
const GIVE_BACK_BUDGET: Duration = Duration::from_secs(15);
/// How long the desk thread is given to hand the desktop back when giving up. Eight seconds, as
/// at a normal exit.
const DESK_WAIT_FIRST: Duration = desk::STOP_WAIT;
/// How long a second look at the desk waits, for an ending that was already asked for: the desk
/// has had its time by now, and the budget must not be spent twice.
const DESK_WAIT_AGAIN: Duration = Duration::from_secs(3);
/// How long hiding the bar and dock may take when giving up while the program still runs.
const RETIRE_BUDGET: Duration = Duration::from_secs(2);
/// How long the explanation may keep the process alive before it ends anyway.
const EXPLAIN_WAIT: Duration = Duration::from_secs(120);
/// How often the bar window is looked at, once the taskbar is hidden. Windows itself calls a window
/// "not responding" after five seconds without a message being taken, so looking more often than
/// this finds nothing more.
const HEARTBEAT_EVERY: Duration = Duration::from_secs(5);
/// How many looks in a row must find the bar window not responding before the program gives up:
/// about thirty seconds. Looks are counted, not seconds, so that a computer that sleeps between two
/// looks cannot add up to a long freeze out of two short ones.
const HEARTBEAT_MISSES: u32 = 6;

/// Everything the thread needs to know about the limits of this run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Limits {
    pub pre_setup_by: Duration,
    pub setup_by: Duration,
    pub pages_by: Duration,
    pub exit_grace: Duration,
    /// From the start of the process.
    pub quit_after: Option<Duration>,
}

impl Limits {
    fn standard(quit_after: Option<u64>) -> Limits {
        Limits {
            pre_setup_by: PRE_SETUP_BY,
            setup_by: SETUP_BY,
            pages_by: PAGES_BY,
            exit_grace: EXIT_GRACE,
            quit_after: quit_after.map(Duration::from_secs),
        }
    }
}

/// What has happened so far, as offsets from the start of the thread's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Progress {
    /// Just before the toolkit is built.
    setup_began: Option<Duration>,
    /// The last line of the setup was reached.
    setup_done: Option<Duration>,
    bar: bool,
    dock: bool,
    /// The first look has put the bar and dock on screen.
    looked: bool,
    /// The program was told it is ending: a quit, or the loop's request to exit.
    ending: Option<Duration>,
    /// The watchdog itself asked for the program to quit, for `--quit-after`.
    quit_asked: Option<Duration>,
    /// Someone has taken on the job of giving up. Exactly one ever does.
    giving_up: bool,
}

impl Progress {
    const fn new() -> Progress {
        Progress { setup_began: None, setup_done: None, bar: false, dock: false, looked: false, ending: None, quit_asked: None, giving_up: false }
    }

    fn pages_in(&self) -> bool {
        self.bar && self.dock
    }

    /// The bar and the dock are alive and on screen: the desk may start.
    fn ready(&self) -> bool {
        self.pages_in() && self.looked
    }
}

/// Why the program gives up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// Something before the web engine's start did not finish: the restore of a taskbar that a
    /// run before this one left hidden.
    StartStuck,
    /// The web engine did not finish starting.
    SetupStuck,
    /// A window could not be created at all.
    SetupFailed(String),
    /// The bar and the dock did not report in.
    PagesMissing,
    /// They reported in, but the first look did not put them on screen.
    LookStuck,
    /// The web engine died while the program was running. Built by the engine's own handler.
    EngineDied(String),
    /// The program stopped answering while the taskbar was hidden: its windows did not take a
    /// message for half a minute, so there was no working bar either.
    Frozen,
}

impl Why {
    /// Whether the main thread can be relied on to answer, so that the bar and dock can be hidden
    /// from here before the explanation is given. Not for a frozen program, which is the main
    /// thread not answering; and not where the bar and dock were never shown.
    fn main_thread_is_free(&self) -> bool {
        matches!(self, Why::EngineDied(_))
    }
}

/// What the watchdog should do next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Move {
    /// Nothing yet; look again at this time, or when something changes if there is no time.
    Wait(Option<Duration>),
    GiveUp(Why),
    /// Quit the way the menu does, because `--quit-after` has been reached.
    AskToQuit,
    /// End the process now, after handing back what can be.
    ForceExit,
    /// Someone else is ending the process.
    Done,
}

fn earliest(a: Option<Duration>, b: Duration) -> Option<Duration> {
    Some(a.map_or(b, |a| a.min(b)))
}

/// What to do at time `now`, given what has happened. Pure; the thread only carries it out.
///
/// In this order of precedence: someone else is already giving up; an ending is under way and its
/// clock is the only one that counts; `--quit-after`; the start-up limits.
pub(crate) fn decide(p: &Progress, now: Duration, limits: &Limits) -> Move {
    if p.giving_up {
        return Move::Done;
    }

    let ending = match (p.ending, p.quit_asked) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    if let Some(since) = ending {
        let by = since.saturating_add(limits.exit_grace);
        return if now >= by { Move::ForceExit } else { Move::Wait(Some(by)) };
    }

    let mut wake = None;

    if let Some(at) = limits.quit_after {
        // Before the web engine's start has begun, the main thread is putting back a taskbar that
        // an earlier run left hidden. Ending the process in the middle of that would leave it
        // hidden, so the request waits for the restore. The start limit still bounds the wait, and
        // the request is served the moment the start begins (that notifies this thread).
        let restoring = p.setup_began.is_none() && now < limits.pre_setup_by;
        if now >= at && !restoring {
            // A polite request is only served by a loop that has started. Before that, there is
            // nobody to ask, and asking would only queue a request behind the call that is stuck.
            return if p.setup_done.is_some() { Move::AskToQuit } else { Move::ForceExit };
        }
        if now < at {
            wake = earliest(wake, at);
        }
    }

    // Both limits stay in force until what they guard has happened: the setup limit until the
    // setup has returned, even if the pages have already reported in (a later window may still
    // be stuck), and the pages limit until both pages are in and the first look has shown them.
    match (p.setup_done, p.setup_began) {
        (None, Some(began)) => {
            let by = began.saturating_add(limits.setup_by);
            if now >= by {
                return Move::GiveUp(Why::SetupStuck);
            }
            wake = earliest(wake, by);
        }
        (None, None) => {
            if now >= limits.pre_setup_by {
                return Move::GiveUp(Why::StartStuck);
            }
            wake = earliest(wake, limits.pre_setup_by);
        }
        (Some(done), _) if !p.ready() => {
            let by = done.saturating_add(limits.pages_by);
            if now >= by {
                return Move::GiveUp(if p.pages_in() { Why::LookStuck } else { Why::PagesMissing });
            }
            wake = earliest(wake, by);
        }
        (Some(_), _) => {}
    }

    Move::Wait(wake)
}

/// Where the start has got to, in a word. For the report.
fn phase_name(p: &Progress) -> &'static str {
    if p.giving_up {
        "giving-up"
    } else if p.ending.is_some() || p.quit_asked.is_some() {
        "ending"
    } else if p.setup_done.is_none() {
        if p.setup_began.is_some() { "setup" } else { "starting" }
    } else if !p.pages_in() {
        "waiting-for-pages"
    } else if !p.looked {
        "waiting-for-look"
    } else {
        "running"
    }
}

/// What a page that reported in changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageIn {
    /// Not one of the two pages the gate waits for, or too late.
    Ignored,
    /// Noted; the other one is still missing.
    Noted,
    /// With this one both are in, and the gate has opened.
    Opened,
}

/// The shared state and the signal that changes in it wake: one lock for the limits, the gate and
/// the exit clock, so that "the gate opened" and "the program gave up" cannot both happen.
struct Gate {
    state: Mutex<Progress>,
    signal: Condvar,
    /// `bar && dock`, for readers that must not take the lock.
    pages: AtomicBool,
}

impl Gate {
    const fn new() -> Gate {
        Gate { state: Mutex::new(Progress::new()), signal: Condvar::new(), pages: AtomicBool::new(false) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Progress> {
        lock(&self.state)
    }

    fn progress(&self) -> Progress {
        *self.lock()
    }

    fn begin_setup(&self, now: Duration) {
        self.lock().setup_began.get_or_insert(now);
        self.signal.notify_all();
    }

    fn setup_done(&self, now: Duration) {
        self.lock().setup_done.get_or_insert(now);
        self.signal.notify_all();
    }

    fn page_in(&self, label: &str) -> PageIn {
        let mut p = self.lock();
        if p.giving_up {
            return PageIn::Ignored;
        }
        let was = p.pages_in();
        match label {
            "bar" => p.bar = true,
            "dock" => p.dock = true,
            _ => return PageIn::Ignored,
        }
        if was || !p.pages_in() {
            return PageIn::Noted;
        }
        self.pages.store(true, Ordering::SeqCst);
        self.signal.notify_all();
        PageIn::Opened
    }

    /// Waits until both pages have reported in. False if the program gave up or is ending first.
    fn wait_for_pages(&self) -> bool {
        let p = self.lock();
        let p = self
            .signal
            .wait_while(p, |p| !p.pages_in() && !p.giving_up && p.ending.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        p.pages_in() && !p.giving_up && p.ending.is_none()
    }

    /// The first look has put the bar and dock on screen. Says whether the desk may start now:
    /// not if the program gave up or is ending in the meantime. Under the same lock that decides
    /// to give up, so the two cannot both happen.
    fn first_look_done(&self) -> bool {
        let mut p = self.lock();
        if p.giving_up || p.ending.is_some() || p.quit_asked.is_some() {
            return false;
        }
        p.looked = true;
        drop(p);
        self.signal.notify_all();
        true
    }

    /// Notes that the program is ending. True the first time only.
    fn ending(&self, now: Duration) -> bool {
        let mut p = self.lock();
        let first = p.ending.is_none();
        p.ending.get_or_insert(now);
        drop(p);
        self.signal.notify_all();
        first
    }

    /// Takes on the job of giving up, if nobody has. With `respect_ending`, not while the program
    /// is already ending on its own.
    fn claim_giving_up(&self, respect_ending: bool) -> bool {
        let mut p = self.lock();
        if p.giving_up || (respect_ending && (p.ending.is_some() || p.quit_asked.is_some())) {
            return false;
        }
        p.giving_up = true;
        drop(p);
        self.signal.notify_all();
        true
    }
}

static GATE: Gate = Gate::new();
static START: OnceLock<Instant> = OnceLock::new();
static LIMITS: OnceLock<Limits> = OnceLock::new();
static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

/// Time since the watchdog's clock started, which is just after this copy claimed the right to run.
fn elapsed() -> Duration {
    START.get().map_or(Duration::ZERO, Instant::elapsed)
}

fn limits() -> Limits {
    LIMITS.get().copied().unwrap_or_else(|| Limits::standard(None))
}

/// Waits for the next thing the watchdog must do. Returns `GiveUp` having already claimed the job
/// (under the lock that saw the pages missing, so the gate cannot open after), `ForceExit`, or
/// `Done`. A request to quit is made from here, without the lock.
fn wait_for_move(gate: &Gate, limits: &Limits, clock: impl Fn() -> Duration, ask_to_quit: impl Fn()) -> Move {
    let mut p = gate.lock();
    loop {
        let now = clock();
        match decide(&p, now, limits) {
            Move::Done => return Move::Done,
            Move::Wait(None) => p = gate.signal.wait(p).unwrap_or_else(PoisonError::into_inner),
            Move::Wait(Some(at)) => {
                p = gate
                    .signal
                    .wait_timeout(p, at.saturating_sub(now))
                    .map(|(guard, _)| guard)
                    .unwrap_or_else(|poisoned| poisoned.into_inner().0);
            }
            Move::AskToQuit => {
                p.quit_asked = Some(now);
                drop(p);
                ask_to_quit();
                p = gate.lock();
            }
            Move::ForceExit => return Move::ForceExit,
            Move::GiveUp(why) => {
                p.giving_up = true;
                gate.signal.notify_all();
                return Move::GiveUp(why);
            }
        }
    }
}

// The public surface ----------------------------------------------------------------------------

/// Starts the watchdog. Called once, right after this copy has claimed the right to run and
/// before anything that can wait (the restore of an old taskbar, the web engine).
pub fn start(options: &Options) {
    #[cfg(debug_assertions)]
    let (start_by, setup_by, pages_by, exit_by) = (hooks().start_by, hooks().setup_by, hooks().pages_by, hooks().exit_by);
    #[cfg(not(debug_assertions))]
    let (start_by, setup_by, pages_by, exit_by): (Option<Duration>, Option<Duration>, Option<Duration>, Option<Duration>) =
        (None, None, None, None);

    let mut wanted = Limits::standard(options.quit_after);
    wanted.pre_setup_by = start_by.unwrap_or(wanted.pre_setup_by);
    wanted.setup_by = setup_by.unwrap_or(wanted.setup_by);
    wanted.pages_by = pages_by.unwrap_or(wanted.pages_by);
    wanted.exit_grace = exit_by.unwrap_or(wanted.exit_grace);
    let _ = START.set(Instant::now());
    let _ = LIMITS.set(wanted);
    log::info!(
        "watchdog: setup within {} s, pages within {} s of that, an ending within {} s, quit after {}",
        wanted.setup_by.as_secs_f64(),
        wanted.pages_by.as_secs_f64(),
        wanted.exit_grace.as_secs_f64(),
        wanted.quit_after.map_or("never".to_owned(), |q| format!("{} s", q.as_secs())),
    );
    #[cfg(debug_assertions)]
    if hooks().any() {
        log::warn!("debug hooks are on: {:?}", hooks());
    }
    if let Err(error) = thread::Builder::new().name("wowos-watchdog".into()).spawn(watch) {
        log::error!("watchdog: cannot start ({error}); a start that never finishes would not be noticed");
    }
}

fn watch() {
    let limits = limits();
    match wait_for_move(&GATE, &limits, elapsed, ask_to_quit) {
        Move::ForceExit => force_exit(),
        Move::GiveUp(why) => give_up_now(why),
        Move::Done | Move::Wait(_) | Move::AskToQuit => {}
    }
}

/// The restore of an old taskbar is over, and the web engine's start is next.
pub fn begin_setup() {
    GATE.begin_setup(elapsed());
}

/// The state is built; the windows are next. Gives the watchdog what the finished setup needs it
/// to reach: the program, for `--quit-after` and for giving back the desktop.
pub fn publish(shared: Arc<Shared>) {
    let _ = SHARED.set(shared);
}

/// The last line of the setup was reached.
pub fn setup_done() {
    GATE.setup_done(elapsed());
}

/// A page has loaded and is listening. Only the bar and the dock count. Opens the gate when the
/// second of them reports in.
pub fn page_in(label: &str) {
    #[cfg(debug_assertions)]
    if hooks().stall_pages && (label == "bar" || label == "dock") {
        log::warn!("debug hook: the {label} page's report is ignored");
        return;
    }
    match GATE.page_in(label) {
        PageIn::Ignored => {}
        PageIn::Noted => log::info!("the {label} page reported in after {} ms", elapsed().as_millis()),
        PageIn::Opened => log::info!("the {label} page reported in; bar and dock are up after {} ms", elapsed().as_millis()),
    }
}

/// The first look has put the bar and dock on screen. Says whether the desk may start: the
/// taskbar is taken only when the person has a bar and a dock to use instead. False if the
/// program gave up or is ending, in which case nothing is to be started.
pub fn first_look_done() -> bool {
    let open = GATE.first_look_done();
    if open {
        log::info!("the first look put the bar and dock on screen, {} ms after the start; the desk may start", elapsed().as_millis());
    }
    open
}

/// Whether both pages have reported in. No lock.
pub fn pages_in() -> bool {
    GATE.pages.load(Ordering::SeqCst)
}

/// Waits until the bar and the dock are both up. False if the program gave up or is ending first,
/// in which case nothing is to be started.
pub fn wait_for_pages() -> bool {
    GATE.wait_for_pages()
}

/// The program is ending, however that was asked for. Starts the clock that makes sure it does.
/// Safe to call any number of times, from any thread.
pub fn ending() {
    if GATE.ending(elapsed()) {
        log::info!("the program is ending");
    }
}

/// The ending has done everything that the clock on it is there for, and the process stays on purpose for as long as it takes to
/// finish something (`shell::stay_for_files`). From now on this thread leaves it alone.
pub fn let_be() {
    let _ = GATE.claim_giving_up(false);
}

/// Whether the program is going away, because it is ending or because it has given up. A handler
/// that would only make noise in the middle of that should leave.
pub fn is_ending() -> bool {
    let p = GATE.progress();
    p.ending.is_some() || p.quit_asked.is_some() || p.giving_up
}

/// Whether the program has taken on giving up (and is about to end the process). The bar and dock
/// are not shown from then on: a late look must not put them up under the message.
pub fn is_giving_up() -> bool {
    GATE.progress().giving_up
}

/// Gives up, for a stated reason, from any thread. Returns at once; another thread then hides the
/// bar and dock if the program is still running, hands back what was taken, tells the person, and
/// ends the process. Only the first call in a run does anything, and none does while the program
/// is already ending.
pub fn give_up(why: Why) {
    if !GATE.claim_giving_up(true) {
        return;
    }
    let spawned = thread::Builder::new().name("wowos-giveup".into()).spawn(move || {
        give_up_now(why);
    });
    if spawned.is_err() {
        // No thread to do it on, which is what running out of memory looks like. Whatever was
        // taken, the guard finishes the hand-back once this process is gone.
        hard_exit(1);
    }
}

/// The start-up failed: a surface could not be created. For the main thread, in the setup. Tells
/// the person, in plain words, and ends the process. Never returns.
pub fn fail_start(error: &str) -> ! {
    log::error!("the start failed: {error}");
    if !GATE.claim_giving_up(false) {
        // The watchdog reached its limit at the same moment and is already ending the process.
        loop {
            thread::sleep(Duration::from_secs(3600));
        }
    }
    give_up_now(Why::SetupFailed(error.to_owned()))
}

/// A copy of what the watchdog knows, for the report.
#[derive(Clone, Debug)]
pub struct Status {
    pub phase: &'static str,
    pub setup_done: bool,
    pub bar: bool,
    pub dock: bool,
    /// The look thread has told the watchdog that the first look is done and the desk may start.
    pub desk_may_start: bool,
    pub ending: bool,
    pub giving_up: bool,
    pub quit_after: Option<Duration>,
    /// How long until the watchdog next has something to do, if anything is pending.
    pub next: Option<Duration>,
    pub setup_by: Duration,
    pub pages_by: Duration,
    pub elapsed: Duration,
}

pub fn status() -> Status {
    let (p, limits, now) = (GATE.progress(), limits(), elapsed());
    let next = match decide(&p, now, &limits) {
        Move::Wait(Some(at)) => Some(at.saturating_sub(now)),
        _ => None,
    };
    Status {
        phase: phase_name(&p),
        setup_done: p.setup_done.is_some(),
        bar: p.bar,
        dock: p.dock,
        desk_may_start: p.ready(),
        ending: p.ending.is_some() || p.quit_asked.is_some(),
        giving_up: p.giving_up,
        quit_after: limits.quit_after,
        next,
        setup_by: limits.setup_by,
        pages_by: limits.pages_by,
        elapsed: now,
    }
}

// The ways the process ends -----------------------------------------------------------------------

/// What became of the taskbar, as far as the person needs to be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Given {
    /// It was never touched.
    Nothing,
    /// It had been hidden and is back.
    Restored,
    /// It may not be back yet: the record is still there, the desk thread is still busy, or the
    /// time ran out. The guard and the record on disk finish the job.
    Pending,
}

/// What to say about the taskbar. Pure. `clean`: the desk thread was never started or has
/// finished. `took`: the taskbar was hidden at some time in this run. `record`: the note of a
/// hidden taskbar is still on disk. `retry` tries the hand-back once more.
fn given_after(clean: bool, took: bool, record: bool, retry: impl FnOnce() -> Outcome) -> Given {
    // While the desk thread may still hide the taskbar again, restoring it from here would only
    // be undone, and would delete the record that the guard needs.
    if !clean {
        return Given::Pending;
    }
    let restored = if took { Given::Restored } else { Given::Nothing };
    if !record {
        return restored;
    }
    match retry() {
        Outcome::Restored => Given::Restored,
        Outcome::Nothing => restored,
        Outcome::Incomplete => Given::Pending,
    }
}

/// Gives back whatever was taken. Everything that can wait is bounded by `wait` or by the caller.
fn give_back(shared: Option<&Shared>, wait: Duration) -> Given {
    let clean = shared.is_none_or(|shared| shared.desk.stop(wait));
    let took = shared.is_some_and(|shared| shared.desk.took_over());
    // Before the state exists nothing of this run was taken, and a record on disk is an older
    // run's, which the start is already trying to put back: a second attempt from here would only
    // get in its way. It is reported as still owed.
    let retry = || if shared.is_some() { taskbar::restore_patiently(Whose::Anyone, 3) } else { Outcome::Incomplete };
    let given = given_after(clean, took, taskbar::marker_path().exists(), retry);
    log::info!("hand-back: {given:?}");
    given
}

/// How long the desk is given when the hand-back is made from here. The full time if the desk has
/// never been asked to stop (the ending is stuck before it got that far, so this is the first
/// request); less if it has been asked already, because it has had its time by now.
fn desk_wait(already_asked: bool) -> Duration {
    if already_asked { DESK_WAIT_AGAIN } else { DESK_WAIT_FIRST }
}

/// Runs `job` on a thread of its own and waits at most `budget` for its answer. `None` if it took
/// longer, or if no thread could be made. The thread is left to finish by itself.
fn run_bounded<R: Send + 'static>(budget: Duration, job: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    let (send, receive) = mpsc::channel();
    thread::Builder::new()
        .name("wowos-bounded".into())
        .spawn(move || {
            let _ = send.send(job());
        })
        .ok()?;
    receive.recv_timeout(budget).ok()
}

fn hard_exit(code: u32) -> ! {
    log::info!("ending the process (code {code})");
    util::terminate_self(code)
}

/// The polite request for `--quit-after`: the same as choosing Quit in the menu.
fn ask_to_quit() {
    match SHARED.get() {
        Some(shared) => {
            log::info!("--quit-after: asking the program to quit");
            shared.app.exit(0);
        }
        None => force_exit(),
    }
}

/// An ending that did not finish, or `--quit-after` with a start that never did. Hands back what
/// can be handed back, within the budget, and ends the process.
fn force_exit() -> ! {
    let started = GATE.progress().setup_done.is_some();
    if started {
        log::warn!("the ending did not finish in time; ending the process now");
    } else {
        log::warn!("--quit-after reached before the start was finished; ending the process now");
    }
    let shared = SHARED.get().cloned();
    let wait = desk_wait(shared.as_deref().is_some_and(|shared| shared.desk.is_closing()));
    let _ = run_bounded(GIVE_BACK_BUDGET, move || give_back(shared.as_deref(), wait));
    hard_exit(0)
}

/// Gives up for `why`: hides the surfaces if the program still runs, hands back what was taken,
/// tells the person, and ends the process. Never returns; every step that can wait is bounded.
fn give_up_now(why: Why) -> ! {
    log::error!("giving up: {why:?}");
    let shared = SHARED.get().cloned();
    if why.main_thread_is_free()
        && let Some(shared) = shared.clone()
    {
        // Blank bar and dock must not stay up under a message, nor the dock's empty regions keep
        // swallowing clicks.
        let _ = run_bounded(RETIRE_BUDGET, move || crate::shell::retire(&shared));
    }
    let given = {
        let shared = shared.clone();
        run_bounded(GIVE_BACK_BUDGET, move || give_back(shared.as_deref(), DESK_WAIT_FIRST)).unwrap_or(Given::Pending)
    };
    explain(&why, given);
    hard_exit(1)
}

// A program that is alive but frozen -------------------------------------------------------------

/// The count of looks in a row that found the bar window not responding. Pure, so the rule is
/// tested without a window.
#[derive(Debug, Default)]
struct Heartbeat {
    missed: u32,
}

impl Heartbeat {
    /// One look. `hidden`: the taskbar is hidden, so a program that does not answer leaves the
    /// person with neither it nor a bar; while it is not, nothing is at stake and the count starts
    /// again. `hung`: Windows calls the bar window not responding. True when `misses` looks in a
    /// row have found it so, which is when to give up.
    fn look(&mut self, hidden: bool, hung: bool, misses: u32) -> bool {
        if hidden && hung {
            self.missed = self.missed.saturating_add(1);
            self.missed >= misses
        } else {
            self.missed = 0;
            false
        }
    }
}

/// Whether Windows considers the window not responding: its thread has not taken a message for
/// about five seconds. A plain query that never waits for the window's thread, so this thread
/// cannot be held up by the very freeze it is looking for.
fn is_hung(window: HWND) -> bool {
    // SAFETY: plain queries; both tolerate a handle that is no longer a window.
    unsafe { IsWindow(Some(window)).as_bool() && IsHungAppWindow(window).as_bool() }
}

/// Whether the heartbeat has been started: it is, once, however often and from wherever it is asked for.
static HEARTBEAT: AtomicBool = AtomicBool::new(false);

/// Takes the right to start the heartbeat: true for the first who asks and for no other.
fn first_to_start(started: &AtomicBool) -> bool {
    !started.swap(true, Ordering::SeqCst)
}

/// Starts the heartbeat, unless it runs already, and says whether it does. Called by the desk each time it is about to hide the taskbar, in
/// whatever mode and for whatever reason (a setting, a trial): it is there for the case where the taskbar is hidden and the
/// program then stops answering, which nothing else would notice (the guard waits for the process to end, and the engine's own listener
/// hears only of processes that fail). It looks at the bar window, which belongs to the main thread, every few seconds, and gives up when
/// that thread has not answered for about half a minute: the taskbar comes back, and the person is told. A program that cannot start it
/// does not hide the taskbar.
///
/// It is its own thread and takes no lock and makes no call that waits for the main thread, so a frozen main thread cannot hold it, and
/// neither can the desk thread that starts it. It looks only while the taskbar is hidden; a program that never hides it never starts it.
pub fn start_heartbeat(shared: &Arc<Shared>) -> bool {
    if !first_to_start(&HEARTBEAT) {
        return true;
    }
    let every = heartbeat_every();
    let shared = shared.clone();
    let spawned = thread::Builder::new().name("wowos-heartbeat".into()).spawn(move || {
        let mut beat = Heartbeat::default();
        loop {
            thread::sleep(every);
            if is_ending() {
                return;
            }
            let hung = shared.windows.bar.get().is_some_and(is_hung);
            if beat.look(shared.desk.owns_screen(), hung, HEARTBEAT_MISSES) {
                log::error!("the bar did not answer for {HEARTBEAT_MISSES} looks in a row while the taskbar is hidden");
                give_up(Why::Frozen);
                return;
            }
        }
    });
    if let Err(error) = spawned {
        log::warn!("heartbeat: cannot start ({error}); the taskbar is not hidden without it");
        HEARTBEAT.store(false, Ordering::SeqCst);
        return false;
    }
    true
}

// Telling the person ------------------------------------------------------------------------------

/// How long the explanation may hold the process: the usual wait, or less for a run that has
/// `--quit-after`, so that a test left with a dialog on screen still ends on time.
fn explain_budget(quit_after: Option<Duration>, now: Duration) -> Duration {
    match quit_after {
        Some(at) => EXPLAIN_WAIT.min(at.saturating_sub(now)),
        None => EXPLAIN_WAIT,
    }
}

/// The title and the text of the message for a given-up run. In plain words: what happened, what
/// became of the desktop, what to do. Kept here and not in the interface's strings because the
/// interface is not running when this is needed.
fn words(why: &Why, given: Given) -> (String, String) {
    let desktop = match given {
        Given::Nothing => "Nothing on your desktop was changed.",
        Given::Restored => "The Windows taskbar is back.",
        Given::Pending => {
            "Windows is still putting your taskbar back. If it is missing in a minute, sign out and in again, or run wowos.exe --restore-taskbar."
        }
    };
    let again = "Close this message, wait a few seconds, then start WowOS again.";
    let (title, text) = match why {
        Why::StartStuck => (
            "WowOS could not start",
            format!(
                "Windows' own desktop did not answer while WowOS was starting.\n\n{desktop}\n\n{again} If it keeps happening, restart the computer."
            ),
        ),
        Why::SetupStuck => (
            "WowOS could not start",
            format!(
                "WowOS's web engine did not finish starting, so the menu bar and dock could not be shown.\n\nThis usually means the computer is very short of memory, or a leftover web engine process is stuck.\n\n{desktop}\n\nClose some programs. {again} If it keeps happening, restart the computer."
            ),
        ),
        Why::SetupFailed(error) => {
            let error: String = error.chars().take(300).collect();
            (
                "WowOS could not start",
                format!(
                    "WowOS could not start its web engine (WebView2).\n\n{error}\n\n{desktop}\n\nCheck that the Microsoft Edge WebView2 Runtime is installed. {again}"
                ),
            )
        }
        Why::PagesMissing => (
            "WowOS could not start",
            format!(
                "WowOS started, but its menu bar and dock did not load in time.\n\n{desktop}\n\nClose some programs. {again}{}",
                if cfg!(debug_assertions) { "\n\nThis is a development build: start the interface first with npm run dev." } else { "" }
            ),
        ),
        Why::LookStuck => (
            "WowOS could not start",
            format!(
                "WowOS started, but could not put its menu bar and dock on screen in time.\n\n{desktop}\n\nClose some programs. {again}"
            ),
        ),
        Why::EngineDied(_) => (
            "WowOS stopped",
            format!(
                "WowOS's web engine stopped working, so WowOS is closing.\n\n{desktop}\n\n{again} If it keeps happening, the computer may be short of memory."
            ),
        ),
        Why::Frozen => (
            "WowOS stopped",
            format!(
                "WowOS stopped responding, so WowOS is closing.\n\n{desktop}\n\n{again} If it keeps happening, the computer may be short of memory."
            ),
        ),
    };
    (title.to_owned(), text)
}

/// Whether the message is put on screen. Not for a run that nobody watches (the hook, or no time
/// left under `--quit-after`), and not while the session is ending: the engine's processes end
/// with the session, which is no failure to tell anyone about, and a message flashed over a
/// closing session helps nobody. What is given back is given back all the same.
fn dialog_shown(silent: bool, wait: Duration, session_ending: bool) -> bool {
    !silent && !wait.is_zero() && !session_ending
}

/// Whether the person is signing out or the computer is shutting down.
pub fn session_is_ending() -> bool {
    // SAFETY: plain query.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// Shows the message and waits for it to be dismissed, but never longer than the budget allows.
/// The message is on a thread of its own, so that this one is not stuck behind it.
fn explain(why: &Why, given: Given) {
    let (title, text) = words(why, given);
    let wait = explain_budget(limits().quit_after, elapsed());
    #[cfg(debug_assertions)]
    let silent = hooks().silent;
    #[cfg(not(debug_assertions))]
    let silent = false;
    if !dialog_shown(silent, wait, session_is_ending()) {
        // The log is where a run that nobody watches is read.
        log::error!("dialog not shown: {title}: {}", text.replace("\n\n", " | "));
        return;
    }
    let (done, finished) = mpsc::channel();
    let spawned = thread::Builder::new().name("wowos-explain".into()).spawn(move || {
        let (title, text) = (HSTRING::from(title), HSTRING::from(text));
        // SAFETY: the strings outlive the call.
        let _ = unsafe { MessageBoxW(None, &text, &title, MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND) };
        let _ = done.send(());
    });
    if spawned.is_ok() {
        let _ = finished.recv_timeout(wait);
    }
}

// Test hooks. Development builds only ----------------------------------------------------------------

/// Ways to put the start-up in trouble on purpose, read once at start, so that every path above
/// can be walked in a real run without starving the machine. Not compiled into release builds.
#[cfg(debug_assertions)]
#[derive(Clone, Debug, Default, PartialEq)]
struct Hooks {
    /// `WOWOS_STALL=start:<seconds>`: the start sleeps that long where it would otherwise be
    /// putting back an old taskbar, before the web engine is asked for.
    stall_start: Option<Duration>,
    /// `WOWOS_STALL=setup:<seconds>`: the setup sleeps that long before the first surface.
    stall_setup: Option<Duration>,
    /// `WOWOS_STALL=pages`: a page's report that it is up is ignored.
    stall_pages: bool,
    /// `WOWOS_STALL=exit:<seconds>`: the ending sleeps that long, on the main thread, before it
    /// gives the desktop back, so that the clock on the ending is what ends the process.
    stall_exit: Option<Duration>,
    /// `WOWOS_STALL=main:<after>:<for>`: `after` seconds after the desk has been started the main
    /// thread is blocked for `for` seconds, as a hung program would be.
    stall_main: Option<(Duration, Duration)>,
    /// `WOWOS_FAIL=setup`: the setup behaves as if a surface could not be created.
    fail_setup: bool,
    /// `WOWOS_START_BY`, `WOWOS_SETUP_BY`, `WOWOS_PAGES_BY`, `WOWOS_EXIT_BY` (seconds): replace the
    /// limits on the start, the setup, the pages and an ending.
    start_by: Option<Duration>,
    setup_by: Option<Duration>,
    pages_by: Option<Duration>,
    exit_by: Option<Duration>,
    /// `WOWOS_HEARTBEAT=<seconds>`: how often the bar window is looked at.
    heartbeat: Option<Duration>,
    /// `WOWOS_SILENT=1`: the message is written to the log and not shown.
    silent: bool,
}

#[cfg(debug_assertions)]
impl Hooks {
    fn parse(var: impl Fn(&str) -> Option<String>) -> Hooks {
        let seconds = |text: &str| text.trim().parse::<f64>().ok().and_then(|s| Duration::try_from_secs_f64(s).ok());
        let mut hooks = Hooks::default();
        for word in var("WOWOS_STALL").unwrap_or_default().split(',').map(str::trim) {
            match word.split_once(':') {
                Some(("start", amount)) => hooks.stall_start = seconds(amount),
                Some(("setup", amount)) => hooks.stall_setup = seconds(amount),
                Some(("exit", amount)) => hooks.stall_exit = seconds(amount),
                Some(("main", both)) => {
                    hooks.stall_main = both.split_once(':').and_then(|(after, how_long)| Some((seconds(after)?, seconds(how_long)?)));
                }
                None if word == "pages" => hooks.stall_pages = true,
                _ => {}
            }
        }
        hooks.fail_setup = var("WOWOS_FAIL").is_some_and(|v| v.split(',').any(|w| w.trim() == "setup"));
        hooks.start_by = var("WOWOS_START_BY").and_then(|v| seconds(&v));
        hooks.setup_by = var("WOWOS_SETUP_BY").and_then(|v| seconds(&v));
        hooks.pages_by = var("WOWOS_PAGES_BY").and_then(|v| seconds(&v));
        hooks.exit_by = var("WOWOS_EXIT_BY").and_then(|v| seconds(&v));
        hooks.heartbeat = var("WOWOS_HEARTBEAT").and_then(|v| seconds(&v)).filter(|every| !every.is_zero());
        hooks.silent = var("WOWOS_SILENT").is_some_and(|v| v.trim() == "1");
        hooks
    }

    fn any(&self) -> bool {
        *self != Hooks::default()
    }
}

#[cfg(debug_assertions)]
fn hooks() -> &'static Hooks {
    static HOOKS: OnceLock<Hooks> = OnceLock::new();
    HOOKS.get_or_init(|| Hooks::parse(|name| std::env::var(name).ok()))
}

/// `WOWOS_STALL=setup:<seconds>`: sleeps on the calling thread, which is the main one, in place of
/// a web engine that never finishes starting.
#[cfg(debug_assertions)]
pub fn debug_stall_setup() {
    if let Some(how_long) = hooks().stall_setup {
        log::warn!("debug hook: the setup stalls for {} s", how_long.as_secs_f64());
        thread::sleep(how_long);
        log::warn!("debug hook: the setup stall is over");
    }
}

#[cfg(not(debug_assertions))]
pub fn debug_stall_setup() {}

/// `WOWOS_STALL=start:<seconds>`: sleeps on the main thread where the restore of an old taskbar
/// would be, before the web engine is asked for. Lets the limit on the start, `--quit-after`
/// during a restore, and the hand-back before any state exists be walked without an old record.
#[cfg(debug_assertions)]
pub fn debug_stall_start() {
    if let Some(how_long) = hooks().stall_start {
        log::warn!("debug hook: the start stalls for {} s", how_long.as_secs_f64());
        thread::sleep(how_long);
        log::warn!("debug hook: the start stall is over");
    }
}

#[cfg(not(debug_assertions))]
pub fn debug_stall_start() {}

/// `WOWOS_STALL=exit:<seconds>`: sleeps on the main thread at the start of the ending, before the
/// desktop is given back, in place of a wait that never ends. The clock on the ending then has to
/// be what ends the process.
#[cfg(debug_assertions)]
pub fn debug_stall_exit() {
    if let Some(how_long) = hooks().stall_exit {
        log::warn!("debug hook: the ending stalls for {} s", how_long.as_secs_f64());
        thread::sleep(how_long);
        log::warn!("debug hook: the ending stall is over");
    }
}

#[cfg(not(debug_assertions))]
pub fn debug_stall_exit() {}

/// `WOWOS_STALL=main:<after>:<for>`: blocks the main thread for `for` seconds, `after` seconds
/// from now, in place of a program that freezes. Called once, when the desk has been started.
#[cfg(debug_assertions)]
pub fn debug_stall_main(shared: &Arc<Shared>) {
    let Some((after, how_long)) = hooks().stall_main else {
        return;
    };
    let shared = shared.clone();
    let spawned = thread::Builder::new().name("wowos-stall-main".into()).spawn(move || {
        thread::sleep(after);
        log::warn!("debug hook: the main thread is blocked for {} s", how_long.as_secs_f64());
        if shared.app.run_on_main_thread(move || thread::sleep(how_long)).is_err() {
            log::warn!("debug hook: the main thread could not be blocked");
        }
    });
    if spawned.is_err() {
        log::warn!("debug hook: WOWOS_STALL=main could not start its thread");
    }
}

#[cfg(not(debug_assertions))]
pub fn debug_stall_main(_shared: &Arc<Shared>) {}

/// How often the bar window is looked at.
#[cfg(debug_assertions)]
fn heartbeat_every() -> Duration {
    hooks().heartbeat.unwrap_or(HEARTBEAT_EVERY)
}

#[cfg(not(debug_assertions))]
fn heartbeat_every() -> Duration {
    HEARTBEAT_EVERY
}

/// `WOWOS_FAIL=setup`: whether the setup should behave as if a surface could not be created.
#[cfg(debug_assertions)]
pub fn debug_fail_setup() -> bool {
    hooks().fail_setup
}

#[cfg(not(debug_assertions))]
pub fn debug_fail_setup() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn limits(quit_after: Option<u64>) -> Limits {
        Limits { pre_setup_by: secs(120), setup_by: secs(45), pages_by: secs(30), exit_grace: secs(15), quit_after: quit_after.map(secs) }
    }

    fn began(at: u64) -> Progress {
        Progress { setup_began: Some(secs(at)), ..Progress::new() }
    }

    fn done(began_at: u64, done_at: u64) -> Progress {
        Progress { setup_done: Some(secs(done_at)), ..began(began_at) }
    }

    /// Everything up: both pages in and the first look taken.
    fn up(began_at: u64, done_at: u64) -> Progress {
        Progress { bar: true, dock: true, looked: true, ..done(began_at, done_at) }
    }

    // decide -----------------------------------------------------------------------------------

    #[test]
    fn a_setup_that_does_not_return_is_given_up_on_at_the_limit() {
        let p = began(1);
        let l = limits(None);
        assert_eq!(decide(&p, secs(2), &l), Move::Wait(Some(secs(46))));
        assert_eq!(decide(&p, secs(45), &l), Move::Wait(Some(secs(46))));
        assert_eq!(decide(&p, secs(46), &l), Move::GiveUp(Why::SetupStuck));
        assert_eq!(decide(&p, secs(500), &l), Move::GiveUp(Why::SetupStuck));
    }

    #[test]
    fn before_the_setup_begins_the_longer_limit_for_the_restore_applies() {
        let p = Progress::new();
        let l = limits(None);
        assert_eq!(decide(&p, secs(60), &l), Move::Wait(Some(secs(120))));
        assert_eq!(decide(&p, secs(120), &l), Move::GiveUp(Why::StartStuck));
    }

    #[test]
    fn pages_that_do_not_report_in_are_given_up_on_after_the_setup_returned() {
        let l = limits(None);
        let p = done(0, 2);
        assert_eq!(decide(&p, secs(3), &l), Move::Wait(Some(secs(32))));
        assert_eq!(decide(&p, secs(32), &l), Move::GiveUp(Why::PagesMissing));
        // One page is not enough.
        let bar_only = Progress { bar: true, ..p };
        assert_eq!(decide(&bar_only, secs(32), &l), Move::GiveUp(Why::PagesMissing));
        let dock_only = Progress { dock: true, ..p };
        assert_eq!(decide(&dock_only, secs(32), &l), Move::GiveUp(Why::PagesMissing));
    }

    #[test]
    fn with_everything_up_and_nothing_else_pending_the_watchdog_sleeps() {
        assert_eq!(decide(&up(0, 2), secs(1000), &limits(None)), Move::Wait(None));
    }

    #[test]
    fn pages_that_are_in_but_not_yet_on_screen_have_the_same_limit() {
        let l = limits(None);
        let p = Progress { bar: true, dock: true, ..done(0, 2) };
        assert_eq!(decide(&p, secs(3), &l), Move::Wait(Some(secs(32))));
        assert_eq!(decide(&p, secs(32), &l), Move::GiveUp(Why::LookStuck));
        // The look being done is what ends the wait, whatever the pages did.
        assert_eq!(decide(&Progress { looked: true, ..p }, secs(32), &l), Move::Wait(None));
    }

    #[test]
    fn the_setup_limit_still_holds_when_the_pages_were_quicker_than_the_setup() {
        // The pages can report while a later window is still being made; that window may hang.
        let p = Progress { bar: true, dock: true, ..began(0) };
        assert_eq!(decide(&p, secs(44), &limits(None)), Move::Wait(Some(secs(45))));
        assert_eq!(decide(&p, secs(45), &limits(None)), Move::GiveUp(Why::SetupStuck));
    }

    #[test]
    fn quit_after_asks_politely_once_the_setup_has_returned() {
        let l = limits(Some(5));
        let p = up(0, 2);
        assert_eq!(decide(&p, secs(4), &l), Move::Wait(Some(secs(5))));
        assert_eq!(decide(&p, secs(5), &l), Move::AskToQuit);
        // Once asked, the exit clock counts from the request.
        let asked = Progress { quit_asked: Some(secs(5)), ..p };
        assert_eq!(decide(&asked, secs(6), &l), Move::Wait(Some(secs(20))));
        assert_eq!(decide(&asked, secs(20), &l), Move::ForceExit);
    }

    #[test]
    fn quit_after_ends_a_start_that_never_finished_at_once_and_without_asking() {
        let l = limits(Some(5));
        assert_eq!(decide(&began(0), secs(4), &l), Move::Wait(Some(secs(5))));
        assert_eq!(decide(&began(0), secs(5), &l), Move::ForceExit);
        assert_eq!(decide(&began(0), secs(500), &l), Move::ForceExit);
    }

    #[test]
    fn quit_after_zero_acts_as_soon_as_the_start_has_begun() {
        let l = limits(Some(0));
        // The start has begun, the setup has not returned: forced, nothing to ask.
        assert_eq!(decide(&began(0), secs(0), &l), Move::ForceExit);
        // Were the setup somehow already over, it would be a polite request.
        assert_eq!(decide(&done(0, 0), secs(0), &l), Move::AskToQuit);
    }

    #[test]
    fn quit_after_waits_while_an_old_taskbar_is_being_put_back() {
        // Before the start has begun the main thread is in the restore of a taskbar that an earlier
        // run left hidden: the process is not ended in the middle of that.
        let l = limits(Some(5));
        assert_eq!(decide(&Progress::new(), secs(4), &l), Move::Wait(Some(secs(5))));
        // Due, but the restore is under way: wait for the start to begin, or for its own limit.
        assert_eq!(decide(&Progress::new(), secs(5), &l), Move::Wait(Some(secs(120))));
        assert_eq!(decide(&Progress::new(), secs(100), &l), Move::Wait(Some(secs(120))));
        let l0 = limits(Some(0));
        assert_eq!(decide(&Progress::new(), secs(0), &l0), Move::Wait(Some(secs(120))));
        // The moment the start begins (that wakes the thread) the request is served.
        assert_eq!(decide(&began(6), secs(6), &l), Move::ForceExit);
        assert_eq!(decide(&began(1), secs(1), &l0), Move::ForceExit);
        // A restore that never ends is bounded by the start limit; at that moment `--quit-after`
        // is long due and wins (code 0, no message).
        assert_eq!(decide(&Progress::new(), secs(120), &l), Move::ForceExit);
        // Without `--quit-after` the start limit is what it always was.
        assert_eq!(decide(&Progress::new(), secs(120), &limits(None)), Move::GiveUp(Why::StartStuck));
    }

    #[test]
    fn quit_after_one_and_two_are_before_any_page_could_be_in() {
        for n in [1, 2] {
            let l = limits(Some(n));
            assert_eq!(decide(&began(0), secs(n - 1), &l), Move::Wait(Some(secs(n))));
            assert_eq!(decide(&began(0), secs(n), &l), Move::ForceExit);
        }
    }

    #[test]
    fn an_ending_has_a_clock_and_nothing_else_counts() {
        let l = limits(Some(1));
        // Deadlines that would have fired are not looked at once the program is ending.
        let p = Progress { ending: Some(secs(10)), ..began(0) };
        assert_eq!(decide(&p, secs(12), &l), Move::Wait(Some(secs(25))));
        assert_eq!(decide(&p, secs(24), &l), Move::Wait(Some(secs(25))));
        assert_eq!(decide(&p, secs(25), &l), Move::ForceExit);
        assert_eq!(decide(&p, secs(400), &l), Move::ForceExit);
    }

    #[test]
    fn the_earlier_of_two_signs_of_an_ending_starts_the_clock() {
        let l = limits(None);
        let p = Progress { ending: Some(secs(10)), quit_asked: Some(secs(7)), ..done(0, 1) };
        assert_eq!(decide(&p, secs(8), &l), Move::Wait(Some(secs(22))));
        let p = Progress { ending: Some(secs(7)), quit_asked: Some(secs(10)), ..done(0, 1) };
        assert_eq!(decide(&p, secs(8), &l), Move::Wait(Some(secs(22))));
    }

    #[test]
    fn once_someone_is_giving_up_the_watchdog_leaves_it_to_them() {
        let l = limits(Some(0));
        let p = Progress { giving_up: true, ending: Some(secs(1)), ..began(0) };
        assert_eq!(decide(&p, secs(1000), &l), Move::Done);
    }

    #[test]
    fn the_next_wake_up_is_the_earliest_of_quit_after_and_the_start_limit() {
        let p = began(0);
        assert_eq!(decide(&p, secs(1), &limits(Some(10))), Move::Wait(Some(secs(10))));
        assert_eq!(decide(&p, secs(1), &limits(Some(100))), Move::Wait(Some(secs(45))));
        let waiting = done(0, 2);
        assert_eq!(decide(&waiting, secs(3), &limits(Some(20))), Move::Wait(Some(secs(20))));
        assert_eq!(decide(&waiting, secs(3), &limits(Some(60))), Move::Wait(Some(secs(32))));
    }

    #[test]
    fn the_phase_has_a_word_for_the_report() {
        assert_eq!(phase_name(&Progress::new()), "starting");
        assert_eq!(phase_name(&began(0)), "setup");
        assert_eq!(phase_name(&done(0, 1)), "waiting-for-pages");
        assert_eq!(phase_name(&Progress { bar: true, dock: true, ..done(0, 1) }), "waiting-for-look");
        assert_eq!(phase_name(&up(0, 1)), "running");
        assert_eq!(phase_name(&Progress { ending: Some(secs(1)), ..done(0, 1) }), "ending");
        assert_eq!(phase_name(&Progress { giving_up: true, ..done(0, 1) }), "giving-up");
    }

    // The gate -----------------------------------------------------------------------------------

    #[test]
    fn the_gate_opens_only_when_both_pages_are_in() {
        let gate = Gate::new();
        assert_eq!(gate.page_in("bar"), PageIn::Noted);
        assert!(!gate.pages.load(Ordering::SeqCst));
        // The same page twice is still one page.
        assert_eq!(gate.page_in("bar"), PageIn::Noted);
        assert!(!gate.pages.load(Ordering::SeqCst));
        assert_eq!(gate.page_in("dock"), PageIn::Opened);
        assert!(gate.pages.load(Ordering::SeqCst));
        // Opening is announced once.
        assert_eq!(gate.page_in("dock"), PageIn::Noted);
    }

    #[test]
    fn only_the_bar_and_the_dock_count() {
        let gate = Gate::new();
        for label in ["panel", "search", "grid", "overview", "settings", "", "Bar"] {
            assert_eq!(gate.page_in(label), PageIn::Ignored, "{label}");
        }
        assert!(!gate.progress().bar && !gate.progress().dock);
    }

    #[test]
    fn a_page_that_reports_after_the_program_gave_up_changes_nothing() {
        let gate = Gate::new();
        assert!(gate.claim_giving_up(true));
        assert_eq!(gate.page_in("bar"), PageIn::Ignored);
        assert_eq!(gate.page_in("dock"), PageIn::Ignored);
        assert!(!gate.pages.load(Ordering::SeqCst));
        assert!(!gate.wait_for_pages());
    }

    #[test]
    fn exactly_one_caller_gives_up() {
        let gate = Gate::new();
        assert!(gate.claim_giving_up(true));
        assert!(!gate.claim_giving_up(true));
        assert!(!gate.claim_giving_up(false));
    }

    #[test]
    fn nobody_gives_up_on_a_program_that_is_already_ending_unless_it_must() {
        let gate = Gate::new();
        assert!(gate.ending(secs(1)));
        assert!(!gate.ending(secs(2)), "the first sign of the ending is the one that counts");
        assert_eq!(gate.progress().ending, Some(secs(1)));
        assert!(!gate.claim_giving_up(true));
        // A start that failed on the main thread has no choice but to say so.
        assert!(gate.claim_giving_up(false));
    }

    #[test]
    fn the_desk_may_start_once_the_first_look_is_done() {
        let gate = Gate::new();
        assert!(!gate.progress().ready());
        assert!(gate.first_look_done());
        // Pages and look are two halves of one gate.
        assert!(!gate.progress().ready());
        gate.page_in("bar");
        gate.page_in("dock");
        assert!(gate.progress().ready());
    }

    #[test]
    fn the_desk_may_not_start_for_a_program_that_gave_up_or_is_ending() {
        let gate = Gate::new();
        assert!(gate.claim_giving_up(true));
        assert!(!gate.first_look_done());
        assert!(!gate.progress().looked, "a look that finishes after the program gave up opens nothing");

        let gate = Gate::new();
        gate.ending(secs(0));
        assert!(!gate.first_look_done());
        let gate = Gate::new();
        gate.progress();
        gate.lock().quit_asked = Some(secs(0));
        assert!(!gate.first_look_done());
    }

    #[test]
    fn a_program_that_gave_up_before_the_look_finished_cannot_have_started_its_desk() {
        // The two decisions share a lock: either the look was told the desk may start and the
        // limit sees `ready`, or the limit claimed the job and the look is told no.
        let gate = Arc::new(Gate::new());
        gate.begin_setup(Duration::ZERO);
        gate.setup_done(Duration::ZERO);
        gate.page_in("bar");
        gate.page_in("dock");
        let (outcome, _) = watch_for(&gate, tiny(), Duration::from_secs(5));
        assert_eq!(outcome, Some(Move::GiveUp(Why::LookStuck)));
        assert!(!gate.first_look_done());
    }

    #[test]
    fn waiting_for_the_pages_returns_when_the_second_one_arrives() {
        let gate = Arc::new(Gate::new());
        let waiter = {
            let gate = gate.clone();
            thread::spawn(move || gate.wait_for_pages())
        };
        thread::sleep(Duration::from_millis(30));
        gate.page_in("dock");
        thread::sleep(Duration::from_millis(30));
        assert!(!waiter.is_finished(), "one page is not enough");
        gate.page_in("bar");
        assert!(waiter.join().unwrap());
    }

    #[test]
    fn waiting_for_the_pages_returns_false_when_the_program_gives_up_or_ends_first() {
        for end in [0, 1] {
            let gate = Arc::new(Gate::new());
            let waiter = {
                let gate = gate.clone();
                thread::spawn(move || gate.wait_for_pages())
            };
            thread::sleep(Duration::from_millis(30));
            if end == 0 {
                gate.claim_giving_up(true);
            } else {
                gate.ending(secs(0));
            }
            assert!(!waiter.join().unwrap(), "end={end}");
        }
    }

    #[test]
    fn a_gate_that_opened_stays_open_for_a_late_waiter_unless_the_program_is_ending() {
        let gate = Gate::new();
        gate.page_in("bar");
        gate.page_in("dock");
        assert!(gate.wait_for_pages());
        gate.ending(secs(0));
        assert!(!gate.wait_for_pages(), "no desk is started for a program that is ending");
    }

    // The thread -------------------------------------------------------------------------------------

    fn tiny() -> Limits {
        Limits {
            pre_setup_by: Duration::from_millis(400),
            setup_by: Duration::from_millis(120),
            pages_by: Duration::from_millis(120),
            exit_grace: Duration::from_millis(120),
            quit_after: None,
        }
    }

    /// Runs the waiting loop on a thread and returns what it ended with, or `None` if it was
    /// still waiting after `within`.
    fn watch_for(gate: &Arc<Gate>, limits: Limits, within: Duration) -> (Option<Move>, Duration) {
        let started = Instant::now();
        let (send, receive) = mpsc::channel();
        let gate = gate.clone();
        thread::spawn(move || {
            let _ = send.send(wait_for_move(&gate, &limits, || started.elapsed(), || {}));
        });
        let outcome = receive.recv_timeout(within).ok();
        (outcome, started.elapsed())
    }

    #[test]
    fn the_loop_gives_up_on_a_setup_that_never_returns_and_claims_the_job() {
        let gate = Arc::new(Gate::new());
        gate.begin_setup(Duration::ZERO);
        let (outcome, took) = watch_for(&gate, tiny(), Duration::from_secs(5));
        assert_eq!(outcome, Some(Move::GiveUp(Why::SetupStuck)));
        assert!(took >= Duration::from_millis(110), "{took:?}");
        assert!(gate.progress().giving_up);
        // The gate cannot open after that.
        assert_eq!(gate.page_in("bar"), PageIn::Ignored);
    }

    #[test]
    fn the_loop_gives_up_on_pages_that_never_report_and_the_gate_stays_shut() {
        let gate = Arc::new(Gate::new());
        gate.begin_setup(Duration::ZERO);
        gate.setup_done(Duration::from_millis(5));
        gate.page_in("bar");
        let started_at = Instant::now();
        let waiter = {
            let gate = gate.clone();
            thread::spawn(move || gate.wait_for_pages())
        };
        // `done` was noted at 5 ms on a clock that the loop reads from its own start, so the limit
        // is reached 125 ms after that start.
        let (outcome, _) = watch_for(&gate, tiny(), Duration::from_secs(5));
        assert_eq!(outcome, Some(Move::GiveUp(Why::PagesMissing)));
        assert!(!waiter.join().unwrap(), "the desk is never started by a gate that did not open");
        assert!(started_at.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn the_loop_sleeps_while_everything_is_in_and_wakes_for_an_ending() {
        let gate = Arc::new(Gate::new());
        gate.begin_setup(Duration::ZERO);
        gate.setup_done(Duration::ZERO);
        gate.page_in("bar");
        gate.page_in("dock");
        gate.first_look_done();
        let (outcome, _) = watch_for(&gate, tiny(), Duration::from_millis(400));
        assert_eq!(outcome, None, "nothing is due, so it keeps waiting");

        let started = Instant::now();
        let (send, receive) = mpsc::channel();
        let looping = {
            let gate = gate.clone();
            thread::spawn(move || {
                let _ = send.send(wait_for_move(&gate, &tiny(), || started.elapsed(), || {}));
            })
        };
        thread::sleep(Duration::from_millis(50));
        gate.ending(started.elapsed());
        let outcome = receive.recv_timeout(Duration::from_secs(5)).ok();
        assert_eq!(outcome, Some(Move::ForceExit));
        assert!(started.elapsed() >= Duration::from_millis(160), "{:?}", started.elapsed());
        looping.join().unwrap();
    }

    #[test]
    fn the_loop_asks_politely_at_quit_after_and_forces_if_nobody_answers() {
        let gate = Arc::new(Gate::new());
        gate.begin_setup(Duration::ZERO);
        gate.setup_done(Duration::ZERO);
        gate.page_in("bar");
        gate.page_in("dock");
        gate.first_look_done();
        let limits = Limits { quit_after: Some(Duration::from_millis(60)), ..tiny() };
        let asked = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        let outcome = {
            let asked = asked.clone();
            wait_for_move(&gate, &limits, || started.elapsed(), move || asked.store(true, Ordering::SeqCst))
        };
        assert!(asked.load(Ordering::SeqCst));
        assert_eq!(outcome, Move::ForceExit);
        assert!(started.elapsed() >= Duration::from_millis(180), "{:?}", started.elapsed());
    }

    #[test]
    fn quit_after_zero_forces_a_start_that_has_not_finished_without_asking() {
        let gate = Arc::new(Gate::new());
        gate.begin_setup(Duration::ZERO);
        let limits = Limits { quit_after: Some(Duration::ZERO), ..tiny() };
        let asked = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        let outcome = {
            let asked = asked.clone();
            wait_for_move(&gate, &limits, || started.elapsed(), move || asked.store(true, Ordering::SeqCst))
        };
        assert_eq!(outcome, Move::ForceExit);
        assert!(!asked.load(Ordering::SeqCst));
        assert!(started.elapsed() < Duration::from_millis(100));
    }

    // Giving up ---------------------------------------------------------------------------------------

    #[test]
    fn what_the_person_is_told_about_the_taskbar_follows_what_happened() {
        let never = || -> Outcome { panic!("no retry expected") };
        // Never touched.
        assert_eq!(given_after(true, false, false, never), Given::Nothing);
        // Hidden and handed back by the desk itself.
        assert_eq!(given_after(true, true, false, never), Given::Restored);
        // A record is left: try again, and report what that did.
        assert_eq!(given_after(true, true, true, || Outcome::Restored), Given::Restored);
        assert_eq!(given_after(true, true, true, || Outcome::Incomplete), Given::Pending);
        assert_eq!(given_after(true, false, true, || Outcome::Restored), Given::Restored, "an old record put back");
        assert_eq!(given_after(true, false, true, || Outcome::Nothing), Given::Nothing);
        // The desk thread is wedged: not ours to restore from here, whatever the record says.
        assert_eq!(given_after(false, true, true, never), Given::Pending);
        assert_eq!(given_after(false, false, false, never), Given::Pending);
    }

    #[test]
    fn the_words_say_what_became_of_the_desktop_and_never_claim_more() {
        let all = [
            Why::StartStuck,
            Why::SetupStuck,
            Why::SetupFailed("a detail".into()),
            Why::PagesMissing,
            Why::LookStuck,
            Why::EngineDied("x".into()),
            Why::Frozen,
        ];
        for why in &all {
            let (title, nothing) = words(why, Given::Nothing);
            assert!(!title.is_empty());
            assert!(nothing.contains("Nothing on your desktop was changed."), "{why:?}");
            assert!(!nothing.contains("taskbar is back"), "{why:?}");
            let (_, restored) = words(why, Given::Restored);
            assert!(restored.contains("The Windows taskbar is back."), "{why:?}");
            assert!(!restored.contains("Nothing on your desktop"), "{why:?}");
            let (_, pending) = words(why, Given::Pending);
            assert!(pending.contains("wowos.exe --restore-taskbar"), "{why:?}");
            assert!(!pending.contains("Nothing on your desktop") && !pending.contains("taskbar is back"), "{why:?}");
            // Every message says what to do next, and that the next start must wait a moment.
            assert!(nothing.contains("start WowOS again") || nothing.contains("restart the computer"), "{why:?}");
        }
    }

    #[test]
    fn each_reason_has_its_own_account() {
        let (title, text) = words(&Why::SetupFailed("the data folder was refused".into()), Given::Nothing);
        assert_eq!(title, "WowOS could not start");
        assert!(text.contains("the data folder was refused") && text.contains("WebView2"));
        let (title, text) = words(&Why::EngineDied("kind 0".into()), Given::Restored);
        assert_eq!(title, "WowOS stopped");
        assert!(!text.contains("kind 0"), "the technical detail goes to the log, not the person");
        let (_, text) = words(&Why::StartStuck, Given::Nothing);
        assert!(text.contains("Windows' own desktop did not answer") && !text.contains("web engine"));
        let (_, text) = words(&Why::SetupStuck, Given::Nothing);
        assert!(text.contains("did not finish starting") && text.contains("short of memory"));
        let (_, text) = words(&Why::PagesMissing, Given::Nothing);
        assert!(text.contains("did not load in time"));
        assert_eq!(text.contains("npm run dev"), cfg!(debug_assertions));
        let (_, text) = words(&Why::LookStuck, Given::Nothing);
        assert!(text.contains("on screen in time") && !text.contains("npm run dev"));
        let (title, text) = words(&Why::Frozen, Given::Restored);
        assert_eq!(title, "WowOS stopped");
        assert!(text.contains("stopped responding") && text.contains("The Windows taskbar is back."));
        assert!(!text.contains("web engine"), "a frozen program is not blamed on the engine");
    }

    #[test]
    fn only_a_died_engine_has_a_main_thread_to_hide_the_surfaces_with() {
        assert!(Why::EngineDied("x".into()).main_thread_is_free());
        for why in [Why::StartStuck, Why::SetupStuck, Why::SetupFailed("x".into()), Why::PagesMissing, Why::LookStuck, Why::Frozen] {
            assert!(!why.main_thread_is_free(), "{why:?}");
        }
    }

    #[test]
    fn the_heartbeat_gives_up_only_after_enough_looks_in_a_row_and_only_with_the_taskbar_hidden() {
        let mut beat = Heartbeat::default();
        for look in 1..HEARTBEAT_MISSES {
            assert!(!beat.look(true, true, HEARTBEAT_MISSES), "look {look}");
        }
        assert!(beat.look(true, true, HEARTBEAT_MISSES), "the sixth look in a row");
        // Once past the limit it stays past it until an answer comes.
        assert!(beat.look(true, true, HEARTBEAT_MISSES));

        // One answer in between starts the count again.
        let mut beat = Heartbeat::default();
        for _ in 0..HEARTBEAT_MISSES - 1 {
            assert!(!beat.look(true, true, HEARTBEAT_MISSES));
        }
        assert!(!beat.look(true, false, HEARTBEAT_MISSES));
        for _ in 0..HEARTBEAT_MISSES - 1 {
            assert!(!beat.look(true, true, HEARTBEAT_MISSES));
        }
        assert!(beat.look(true, true, HEARTBEAT_MISSES));

        // With the taskbar in place nothing is at stake, however long the program is frozen, and
        // time spent so does not count when it is hidden later.
        let mut beat = Heartbeat::default();
        for _ in 0..100 {
            assert!(!beat.look(false, true, HEARTBEAT_MISSES));
        }
        assert!(!beat.look(true, true, HEARTBEAT_MISSES));
        assert_eq!(beat.missed, 1);
        // A limit of one is the sharpest setting.
        assert!(Heartbeat::default().look(true, true, 1));
    }

    #[test]
    fn the_heartbeat_is_started_by_the_first_who_asks_and_by_no_other() {
        // The desk asks each time it is about to hide the taskbar, which it does again for each trial and after each restart of Explorer.
        let started = AtomicBool::new(false);
        assert!(first_to_start(&started));
        for _ in 0..3 {
            assert!(!first_to_start(&started), "one heartbeat is enough for every time the taskbar goes");
        }
        // A start that failed gives the right back, so that the next ask can try again.
        started.store(false, Ordering::SeqCst);
        assert!(first_to_start(&started));
    }

    #[test]
    fn the_heartbeat_looks_often_enough_to_end_a_freeze_within_about_a_minute() {
        let longest = HEARTBEAT_EVERY * HEARTBEAT_MISSES;
        assert!(longest >= Duration::from_secs(20) && longest <= Duration::from_secs(60), "{longest:?}");
    }

    #[test]
    fn the_desk_is_given_its_full_time_unless_it_was_already_asked_to_stop() {
        assert_eq!(desk_wait(false), DESK_WAIT_FIRST);
        assert_eq!(desk_wait(true), DESK_WAIT_AGAIN);
        assert!(DESK_WAIT_AGAIN < DESK_WAIT_FIRST);
        // The hand-back that follows (the wait, then a few tries at the restore) fits the budget.
        assert!(DESK_WAIT_FIRST < GIVE_BACK_BUDGET);
    }

    #[test]
    fn the_message_is_not_shown_to_nobody_or_over_a_closing_session() {
        let some = Duration::from_secs(30);
        assert!(dialog_shown(false, some, false));
        assert!(!dialog_shown(true, some, false), "a run that nobody watches");
        assert!(!dialog_shown(false, Duration::ZERO, false), "no time left under --quit-after");
        assert!(!dialog_shown(false, some, true), "signing out or shutting down");
    }

    #[test]
    fn a_very_long_error_is_cut_for_the_dialog() {
        let (_, text) = words(&Why::SetupFailed("e".repeat(5000)), Given::Nothing);
        assert!(text.len() < 1200, "{}", text.len());
    }

    #[test]
    fn a_dialog_never_outlives_the_quit_after_of_its_run() {
        assert_eq!(explain_budget(None, secs(10)), EXPLAIN_WAIT);
        assert_eq!(explain_budget(Some(secs(1000)), secs(10)), EXPLAIN_WAIT);
        assert_eq!(explain_budget(Some(secs(60)), secs(45)), secs(15));
        assert_eq!(explain_budget(Some(secs(60)), secs(60)), Duration::ZERO);
        assert_eq!(explain_budget(Some(secs(60)), secs(90)), Duration::ZERO);
    }

    #[test]
    fn a_job_that_takes_too_long_is_left_behind() {
        assert_eq!(run_bounded(Duration::from_secs(5), || 7), Some(7));
        let started = Instant::now();
        let slow = run_bounded(Duration::from_millis(50), || thread::sleep(Duration::from_millis(600)));
        assert_eq!(slow, None);
        assert!(started.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn the_standard_limits_are_the_documented_ones() {
        let l = Limits::standard(Some(8));
        assert_eq!((l.pre_setup_by, l.setup_by, l.exit_grace), (secs(120), secs(45), secs(15)));
        // The same for every build: nothing is taken until the pages are up, so a long wait costs
        // only patience and a short one is a false alarm on a slow computer.
        assert_eq!(l.pages_by, secs(45));
        assert_eq!(l.quit_after, Some(secs(8)));
        assert_eq!(Limits::standard(Some(0)).quit_after, Some(Duration::ZERO));
        assert_eq!(Limits::standard(None).quit_after, None);
    }

    #[cfg(debug_assertions)]
    mod hooks {
        use super::super::*;
        use std::collections::HashMap;

        fn parse(pairs: &[(&str, &str)]) -> Hooks {
            let map: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
            Hooks::parse(|name| map.get(name).cloned())
        }

        #[test]
        fn nothing_set_means_nothing_happens() {
            assert!(!parse(&[]).any());
        }

        #[test]
        fn each_hook_reads_its_own_name() {
            assert_eq!(parse(&[("WOWOS_STALL", "setup:12")]).stall_setup, Some(Duration::from_secs(12)));
            assert_eq!(parse(&[("WOWOS_STALL", "setup:0.5")]).stall_setup, Some(Duration::from_millis(500)));
            assert!(parse(&[("WOWOS_STALL", "pages")]).stall_pages);
            let both = parse(&[("WOWOS_STALL", "setup:3, pages")]);
            assert!(both.stall_pages && both.stall_setup == Some(Duration::from_secs(3)));
            assert!(parse(&[("WOWOS_FAIL", "setup")]).fail_setup);
            assert_eq!(parse(&[("WOWOS_SETUP_BY", "10")]).setup_by, Some(Duration::from_secs(10)));
            assert_eq!(parse(&[("WOWOS_PAGES_BY", "7")]).pages_by, Some(Duration::from_secs(7)));
            assert!(parse(&[("WOWOS_SILENT", "1")]).silent);
        }

        #[test]
        fn the_stalls_for_the_start_the_ending_and_the_main_thread_read_their_numbers() {
            assert_eq!(parse(&[("WOWOS_STALL", "start:6")]).stall_start, Some(Duration::from_secs(6)));
            assert_eq!(parse(&[("WOWOS_STALL", "exit:60")]).stall_exit, Some(Duration::from_secs(60)));
            assert_eq!(
                parse(&[("WOWOS_STALL", "main:2:90")]).stall_main,
                Some((Duration::from_secs(2), Duration::from_secs(90)))
            );
            let all = parse(&[("WOWOS_STALL", "start:1,setup:2, pages ,exit:3,main:4.5:6")]);
            assert_eq!(all.stall_start, Some(Duration::from_secs(1)));
            assert_eq!(all.stall_setup, Some(Duration::from_secs(2)));
            assert!(all.stall_pages);
            assert_eq!(all.stall_exit, Some(Duration::from_secs(3)));
            assert_eq!(all.stall_main, Some((Duration::from_millis(4500), Duration::from_secs(6))));
        }

        #[test]
        fn the_limits_for_the_start_the_ending_and_the_heartbeat_read_their_numbers() {
            assert_eq!(parse(&[("WOWOS_START_BY", "8")]).start_by, Some(Duration::from_secs(8)));
            assert_eq!(parse(&[("WOWOS_EXIT_BY", "4")]).exit_by, Some(Duration::from_secs(4)));
            assert_eq!(parse(&[("WOWOS_HEARTBEAT", "0.5")]).heartbeat, Some(Duration::from_millis(500)));
            // A look every zero seconds would be a busy loop: not taken.
            assert_eq!(parse(&[("WOWOS_HEARTBEAT", "0")]).heartbeat, None);
        }

        #[test]
        fn anything_else_is_ignored() {
            assert!(!parse(&[("WOWOS_STALL", "setup")]).any(), "a stall needs its seconds");
            assert!(!parse(&[("WOWOS_STALL", "setup:soon")]).any());
            assert!(!parse(&[("WOWOS_STALL", "setup:-4")]).any());
            assert!(!parse(&[("WOWOS_STALL", "everything")]).any());
            assert!(!parse(&[("WOWOS_STALL", "main")]).any(), "a stall of the main thread needs both numbers");
            assert!(!parse(&[("WOWOS_STALL", "main:3")]).any());
            assert!(!parse(&[("WOWOS_STALL", "main:3:soon")]).any());
            assert!(!parse(&[("WOWOS_STALL", "exit")]).any());
            assert!(!parse(&[("WOWOS_STALL", "start:x")]).any());
            assert!(!parse(&[("WOWOS_FAIL", "pages")]).any());
            assert!(!parse(&[("WOWOS_SETUP_BY", "NaN")]).any());
            assert!(!parse(&[("WOWOS_SILENT", "yes")]).any());
            assert!(!parse(&[("WOWOS_SILENT", "0")]).any());
        }
    }
}
