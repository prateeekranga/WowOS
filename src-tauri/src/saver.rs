//! Writing the settings file, on a thread that no one waits for.
//!
//! A settings change used to be written on the thread that made it, which is the main thread for a
//! command from a page: a write is a new file, a flush to disk, a copy and a rename, and a disk
//! that is slow (a roaming profile, a virus scanner) held the whole interface for as long as it
//! took. Now a change is only handed to this thread, which gathers what arrives in a short while
//! and writes the newest, so a slider that sends a value every few milliseconds costs one write.
//!
//! The hand-over happens while `Store` holds the state lock, in the same step that changes the
//! settings: two changes are then handed over in the order they were made, and the last one made
//! is the last one written. The thread itself only ever takes its own lock, and writes with no lock
//! held, so nothing here can hold up the state.
//!
//! A write that fails is not given up on: the settings are kept and written again after a pause (a
//! file held for a moment by a scanner is free a moment later), a few times quickly and after that
//! slowly for as long as the program runs, and again and again while the program ends, for as long as
//! the end can wait. A newer change always goes in place of the one that failed.
//!
//! At the end of the program `hurry` asks for what is waiting to be written now, and `finish` writes
//! what is still waiting at once and stops the thread, and waits for that for a bounded time only: a
//! disk that hangs must not hold up the exit.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::model::Settings;
use wowos_shell::settings;

use crate::store::lock;

/// How long changes are gathered before the newest is written, counted from the first one that
/// waits. A fixed span and not a pause that starts again with every change, so that a stream of
/// changes cannot keep the write away for as long as it lasts.
pub const GATHER: Duration = Duration::from_millis(150);

/// How long to wait before writing again after a write failed, and how many times in a row that is
/// done at this pace. After that the settings are tried again every `SLOW_RETRY`: a disk that keeps
/// refusing is not asked every few seconds for as long as the program runs, but it is asked, so that a
/// folder that comes back is noticed and the settings do not wait for the person's next change.
pub const RETRY_PAUSE: Duration = Duration::from_secs(5);
const MOST_RETRIES: u32 = 6;
/// The pause between tries once the quick ones have been used up, for as long as the program runs.
const SLOW_RETRY: Duration = Duration::from_secs(5 * 60);
/// While the program ends: how long after a write that failed the next try is made, for as long as the
/// patience that `finish` was given allows. A file that another program holds for a moment is free a
/// moment later, and the end is the one time that there is no later.
const END_RETRY: Duration = Duration::from_millis(250);
/// What is kept back of `finish`'s patience: no new try is begun after this much of it is left, so that
/// the thread has said it is done before `finish` stops waiting for it.
const END_MARGIN: Duration = Duration::from_millis(150);

/// How long the saver waits before it writes again after a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pauses {
    /// After a failure, for the first `MOST_RETRIES` in a row.
    quick: Duration,
    /// After that, for as long as the program runs.
    slow: Duration,
    /// While the program ends.
    end: Duration,
}

impl Pauses {
    const USUAL: Pauses = Pauses { quick: RETRY_PAUSE, slow: SLOW_RETRY, end: END_RETRY };
}

/// How a saver is set up. The program uses `Setup::usual()`; tests shorten the times and can leave the
/// thread out.
struct Setup {
    gather: Duration,
    pauses: Pauses,
    /// Make the thread. Without it, a change is written where it is handed over.
    thread: bool,
}

impl Setup {
    fn usual() -> Setup {
        // Development builds can shorten the pauses to watch the tries (`WOWOS_SAVE_HOOK`).
        #[cfg(debug_assertions)]
        let pauses = hook::pauses(Pauses::USUAL);
        #[cfg(not(debug_assertions))]
        let pauses = Pauses::USUAL;
        Setup { gather: GATHER, pauses, thread: true }
    }
}

/// What the thread is to do next, from what is waiting.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Nothing is waiting.
    Idle,
    /// Something is waiting and the gathering time is not over: for this much longer.
    Wait(Duration),
    /// Write what is waiting.
    Write,
    /// Nothing is waiting and the program is ending.
    Done,
}

#[derive(Default)]
struct Slot {
    /// The newest settings handed over and not yet taken, or kept after a write that failed.
    next: Option<Settings>,
    /// When the oldest change still waiting arrived: the gathering time runs from there.
    since: Option<Instant>,
    /// After a failed write: not again before this.
    retry_at: Option<Instant>,
    /// Writes in a row that failed.
    retries: u32,
    /// Something was taken and its write has not come back yet.
    writing: bool,
    /// The program is ending and asked for what waits to be written now (`hurry`), and that was
    /// something: it counts as written at the end, though the writing is done before it.
    hurried: bool,
    /// Write what is waiting now, without the gathering time.
    hurry: bool,
    /// The program is ending: what is waiting is written at once, then the thread stops.
    closing: bool,
    /// While ending: the last moment at which another try of a write that failed may begin.
    give_up_at: Option<Instant>,
    /// The thread has stopped.
    finished: bool,
}

/// What became of settings whose write failed (`Slot::write_failed`).
#[derive(Debug, PartialEq, Eq)]
enum Held {
    /// Kept, to be written again at the time the slot now says.
    Kept,
    /// A newer change is waiting: that one is what is written next, and these are let go.
    Replaced,
    /// The program is ending and there is no time left for another try: these are let go, and they are
    /// the newest there were, so the change is lost.
    Lost,
}

impl Slot {
    fn submit(&mut self, settings: Settings, now: Instant) {
        self.next = Some(settings);
        self.since.get_or_insert(now);
        // A change made at the end is written at once. One made after the quick tries have run out is a
        // fresh chance for a disk that may be back, and is written when it has been gathered, not after
        // the long pause; one made during a quick pause waits for it, so that a failing disk is not
        // asked more often than the pause says.
        if self.closing || self.retries > MOST_RETRIES {
            self.retry_at = None;
        }
    }

    /// The program is ending: what waits is written at once and the thread stops. Tries of a write that
    /// fails are made until `give_up_at`. A pause that was running is over; the short pause between
    /// tries of the end itself is set later, by `write_failed`.
    fn close(&mut self, give_up_at: Instant) {
        self.closing = true;
        self.retry_at = None;
        self.give_up_at = Some(self.give_up_at.map_or(give_up_at, |earlier| earlier.max(give_up_at)));
    }

    /// When what waits is due: the gathering time after the first change that waits, and not before
    /// the pause that follows a failed write. None only for settings that wait for neither.
    fn due(&self, gather: Duration) -> Option<Instant> {
        let gathered = self.since.map(|first| first.checked_add(gather).unwrap_or(first));
        match (gathered, self.retry_at) {
            (Some(gathered), Some(retry)) => Some(gathered.max(retry)),
            (gathered, retry) => gathered.or(retry),
        }
    }

    /// Pure: what to do at `now`. Changes that arrive while the thread waits out the gathering
    /// time replace what waits, they do not make it wait longer.
    fn step(&self, now: Instant, gather: Duration) -> Step {
        if self.next.is_none() {
            return if self.closing { Step::Done } else { Step::Idle };
        }
        if self.closing {
            // The end writes at once. Only the short pause after a try of the end itself is waited out.
            return match self.retry_at {
                Some(again) if now < again => Step::Wait(again.saturating_duration_since(now)),
                _ => Step::Write,
            };
        }
        if self.hurry {
            return Step::Write;
        }
        match self.due(gather) {
            None => Step::Idle,
            Some(due) if now >= due => Step::Write,
            Some(due) => Step::Wait(due.saturating_duration_since(now)),
        }
    }

    fn take(&mut self) -> Option<Settings> {
        self.since = None;
        self.retry_at = None;
        self.hurry = false;
        self.next.take()
    }

    /// The write of `settings` failed. Unless a newer change has come in meanwhile (that one is what is
    /// written next, in its turn), they are kept to be written again: after the quick pause for the first
    /// `MOST_RETRIES` failures in a row, after the slow one for every failure after that, and while the
    /// program is ending after the end's short pause, as long as that try can still begin in time.
    fn write_failed(&mut self, settings: Settings, now: Instant, pauses: Pauses) -> Held {
        if self.next.is_some() {
            return Held::Replaced;
        }
        if self.closing {
            return match (now.checked_add(pauses.end), self.give_up_at) {
                (Some(again), Some(limit)) if again <= limit => {
                    self.next = Some(settings);
                    self.retry_at = Some(again);
                    Held::Kept
                }
                _ => Held::Lost,
            };
        }
        self.next = Some(settings);
        self.retries = self.retries.saturating_add(1);
        let pause = if self.retries <= MOST_RETRIES { pauses.quick } else { pauses.slow };
        // A time too far ahead to be written down is no time: the settings are then held for the next
        // change and for the end.
        self.retry_at = now.checked_add(pause);
        Held::Kept
    }
}

type WriteFn = dyn Fn(&Path, &Settings) -> io::Result<()> + Send + Sync;

pub struct Saver {
    path: PathBuf,
    write: Box<WriteFn>,
    /// Called, from the saving thread with nothing held, when the last write began to fail or
    /// began to succeed again: the interface is told, and asks `failed`.
    on_flip: Box<dyn Fn() + Send + Sync>,
    gather: Duration,
    /// How long after a failed write the settings are written again.
    pauses: Pauses,
    slot: Mutex<Slot>,
    wake: Condvar,
    /// The last write failed.
    failed: AtomicBool,
    /// How many writes have been made, whatever came of them. For the report.
    writes: AtomicU64,
    /// There is a thread. If none could be made, a change is written where it is handed over.
    threaded: AtomicBool,
}

impl Saver {
    /// Starts the thread `wowos-save`, which writes to `path`.
    pub fn start(path: PathBuf, on_flip: impl Fn() + Send + Sync + 'static) -> Arc<Saver> {
        Saver::start_setup(path, Box::new(settings::save), Box::new(on_flip), Setup::usual())
    }

    /// For tests: the usual saver with its own write, and a gathering time and a quick pause of its own.
    #[cfg(test)]
    fn start_with(
        path: PathBuf,
        write: Box<WriteFn>,
        on_flip: Box<dyn Fn() + Send + Sync>,
        gather: Duration,
        retry_pause: Duration,
    ) -> Arc<Saver> {
        let setup = Setup { gather, pauses: Pauses { quick: retry_pause, ..Pauses::USUAL }, thread: true };
        Saver::start_setup(path, write, on_flip, setup)
    }

    fn start_setup(path: PathBuf, write: Box<WriteFn>, on_flip: Box<dyn Fn() + Send + Sync>, setup: Setup) -> Arc<Saver> {
        let saver = Arc::new(Saver {
            path,
            write,
            on_flip,
            gather: setup.gather,
            pauses: setup.pauses,
            slot: Mutex::new(Slot::default()),
            wake: Condvar::new(),
            failed: AtomicBool::new(false),
            writes: AtomicU64::new(0),
            threaded: AtomicBool::new(true),
        });
        let started = setup.thread && {
            let worker = saver.clone();
            match thread::Builder::new().name("wowos-save".into()).spawn(move || worker.run()) {
                Ok(_) => true,
                Err(error) => {
                    // Out of memory or of threads.
                    log::warn!("settings: the saving thread could not be started ({error}); changes are written where they are made");
                    false
                }
            }
        };
        if !started {
            // Slower for the caller, and with none of the pauses: a change is written where it is made,
            // kept if that write fails, and written once more when the program ends (`finish`). The next
            // change is the only other try.
            saver.threaded.store(false, Ordering::SeqCst);
        }
        saver
    }

    /// Hands over the newest settings. Never waits for the disk (unless the thread could not be
    /// started). Meant to be called with the state lock held, in the step that made the change.
    pub fn submit(&self, settings: Settings) {
        if !self.threaded.load(Ordering::SeqCst) {
            // The newest settings are on disk, or are what is kept for the end: an older one that was
            // kept is let go either way.
            let made = self.write_now(&settings);
            lock(&self.slot).next = if made { None } else { Some(settings) };
            return;
        }
        {
            let mut slot = lock(&self.slot);
            if slot.finished {
                // The program is past its last write and about to end.
                log::debug!("settings: a change made after the last write was not saved");
                return;
            }
            slot.submit(settings, Instant::now());
        }
        self.wake.notify_all();
    }

    /// Whether the last write failed (and none has succeeded since).
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::SeqCst)
    }

    /// How many writes have been made. For the report.
    pub fn writes(&self) -> u64 {
        self.writes.load(Ordering::SeqCst)
    }

    /// Whether a change is waiting or being written. For the report.
    pub fn pending(&self) -> bool {
        let slot = lock(&self.slot);
        slot.next.is_some() || slot.writing
    }

    /// Asks for what is waiting to be written now and not when the gathering time is over, and goes on:
    /// nothing is waited for, and the thread keeps running, so that a change made after this is still
    /// written in its turn. For the start of the ending, so that a write that is owed is under way while
    /// the rest of the ending is done, and does not come after all of it.
    pub fn hurry(&self) {
        if !self.threaded.load(Ordering::SeqCst) {
            return;
        }
        {
            let mut slot = lock(&self.slot);
            if slot.next.is_none() {
                return;
            }
            slot.hurry = true;
            slot.hurried = true;
        }
        self.wake.notify_all();
    }

    /// Writes what is waiting at once and stops the thread, waiting for that at most `patience`.
    /// True if it is done; false if the disk is still busy, in which case the caller goes on
    /// without it. A write that fails is tried again every `END_RETRY` while that can still begin
    /// well inside the patience; after that the change is let go, with a line in the log. Safe to call
    /// again.
    pub fn finish(&self, patience: Duration) -> bool {
        if !self.threaded.load(Ordering::SeqCst) {
            return self.finish_without_thread();
        }
        let now = Instant::now();
        // A patience too long to be added to the clock is none: one try, and no more.
        let give_up_at = now.checked_add(patience.saturating_sub(END_MARGIN)).unwrap_or(now);
        let mut slot = lock(&self.slot);
        let owed = slot.next.is_some() || slot.writing || slot.hurried;
        slot.close(give_up_at);
        self.wake.notify_all();
        let (slot, _) = self.wake.wait_timeout_while(slot, patience, |slot| !slot.finished).unwrap_or_else(PoisonError::into_inner);
        let done = slot.finished;
        drop(slot);
        if owed && done && !self.failed() {
            log::info!("settings: written at exit");
        }
        done
    }

    /// The end of a saver that has no thread: what was kept after a write that failed is written once,
    /// here, on the caller's thread. There is no time limit but the write's own, which is why this is
    /// done late in the ending: this mode exists only when the program could not make a thread at all, and
    /// the settings were being written on the thread that changed them all along.
    fn finish_without_thread(&self) -> bool {
        let held = lock(&self.slot).next.take();
        if let Some(settings) = held {
            if self.write_now(&settings) {
                log::info!("settings: written at exit");
            } else {
                log::warn!("settings: the last change could not be written; it is lost");
            }
        }
        true
    }

    fn run(&self) {
        loop {
            let settings = {
                let mut slot = lock(&self.slot);
                loop {
                    match slot.step(Instant::now(), self.gather) {
                        Step::Idle => slot = self.wake.wait(slot).unwrap_or_else(PoisonError::into_inner),
                        Step::Wait(pause) => {
                            slot = self.wake.wait_timeout(slot, pause).unwrap_or_else(PoisonError::into_inner).0;
                        }
                        Step::Write => {
                            slot.writing = true;
                            break slot.take();
                        }
                        Step::Done => {
                            slot.finished = true;
                            drop(slot);
                            self.wake.notify_all();
                            return;
                        }
                    }
                }
            };
            let saved = settings.as_ref().map(|settings| self.write_now(settings));
            let lost = {
                let mut slot = lock(&self.slot);
                slot.writing = false;
                match (saved, settings) {
                    (Some(true), _) => {
                        slot.retries = 0;
                        false
                    }
                    (Some(false), Some(settings)) => slot.write_failed(settings, Instant::now(), self.pauses) == Held::Lost,
                    _ => false,
                }
            };
            // Said once, after the slot is let go and before the thread says it is done.
            if lost {
                log::warn!("settings: the last change could not be written; it is lost");
            }
        }
    }

    /// Writes, with no lock held, and records how it went. True if the write was made.
    fn write_now(&self, settings: &Settings) -> bool {
        #[cfg(debug_assertions)]
        hook::before_write(self.writes());
        let result = self.attempt(settings);
        self.writes.fetch_add(1, Ordering::SeqCst);
        let made = result.is_ok();
        self.settle(result);
        made
    }

    fn attempt(&self, settings: &Settings) -> io::Result<()> {
        #[cfg(debug_assertions)]
        if hook::fails(self.writes()) {
            return Err(io::Error::other("WOWOS_SAVE_HOOK asked for this write to fail"));
        }
        (self.write)(&self.path, settings)
    }

    /// Notes the outcome of a write. A failure is logged every time; the interface is told only when
    /// the answer changes, in either direction.
    fn settle(&self, result: io::Result<()>) {
        let flipped = match result {
            Ok(()) => self.failed.swap(false, Ordering::SeqCst),
            Err(error) => {
                log::warn!("settings not saved: {error}");
                !self.failed.swap(true, Ordering::SeqCst)
            }
        };
        if flipped {
            if !self.failed() {
                log::info!("settings: saved again; the earlier failure is over");
            }
            (self.on_flip)();
        }
    }
}

/// Test hook, development builds only: `WOWOS_SAVE_HOOK` makes the disk misbehave on purpose, so
/// that the failure alert and the bounded wait at exit can be walked. Comma separated:
/// `stall:<seconds>` holds the first write that long (a disk that hangs), `fail:<n>` fails the
/// first n writes (a settings file that cannot be replaced), `pause:<seconds>` replaces the five
/// seconds between the quick tries after a failure, `slow:<seconds>` replaces the five minutes
/// between the slow ones (both at least one second, so that no test makes a loop of them). Release
/// builds have no such thing.
#[cfg(debug_assertions)]
mod hook {
    use std::sync::OnceLock;
    use std::time::Duration;

    use super::Pauses;

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(super) struct Hook {
        pub stall: Option<Duration>,
        pub fail: u64,
        pub pause: Option<Duration>,
        pub slow: Option<Duration>,
    }

    /// Seconds from the hook's text; at least one, and nothing for what is not a whole number.
    fn at_least_a_second(seconds: &str) -> Option<Duration> {
        seconds.trim().parse::<u64>().ok().map(|s| Duration::from_secs(s.max(1)))
    }

    pub(super) fn parse(text: &str) -> Hook {
        let mut hook = Hook::default();
        for part in text.split(',') {
            match part.trim().split_once(':') {
                Some(("stall", seconds)) => hook.stall = seconds.trim().parse::<u64>().ok().map(Duration::from_secs),
                Some(("fail", count)) => hook.fail = count.trim().parse().unwrap_or(0),
                Some(("pause", seconds)) => hook.pause = at_least_a_second(seconds),
                Some(("slow", seconds)) => hook.slow = at_least_a_second(seconds),
                _ => {}
            }
        }
        hook
    }

    /// The pauses the hook asks for in place of the usual ones.
    pub(super) fn shorten(pauses: Pauses, hook: Hook) -> Pauses {
        Pauses { quick: hook.pause.unwrap_or(pauses.quick), slow: hook.slow.unwrap_or(pauses.slow), ..pauses }
    }

    pub(super) fn pauses(usual: Pauses) -> Pauses {
        shorten(usual, current())
    }

    fn current() -> Hook {
        static HOOK: OnceLock<Hook> = OnceLock::new();
        *HOOK.get_or_init(|| std::env::var("WOWOS_SAVE_HOOK").map(|text| parse(&text)).unwrap_or_default())
    }

    /// Called before write number `done` (counting from 0).
    pub(super) fn before_write(done: u64) {
        if done == 0
            && let Some(stall) = current().stall
        {
            log::debug!("settings: the first write is held for {} s by the test hook", stall.as_secs());
            std::thread::sleep(stall);
        }
    }

    pub(super) fn fails(done: u64) -> bool {
        done < current().fail
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn with_size(size: u32) -> Settings {
        let mut settings = Settings::default();
        settings.dock.size = size;
        settings
    }

    const GATHERING: Duration = Duration::from_millis(150);

    // The gathering, with made-up instants ---------------------------------------------------------

    #[test]
    fn with_nothing_waiting_the_thread_is_idle_and_ends_only_when_closing() {
        let t = Instant::now();
        let mut slot = Slot::default();
        assert_eq!(slot.step(t, GATHERING), Step::Idle);
        slot.closing = true;
        assert_eq!(slot.step(t, GATHERING), Step::Done);
    }

    #[test]
    fn a_change_waits_out_the_gathering_time_and_is_then_written() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), t);
        assert_eq!(slot.step(t, GATHERING), Step::Wait(GATHERING));
        assert_eq!(slot.step(t + Duration::from_millis(100), GATHERING), Step::Wait(Duration::from_millis(50)));
        assert_eq!(slot.step(t + Duration::from_millis(149), GATHERING), Step::Wait(Duration::from_millis(1)));
        assert_eq!(slot.step(t + GATHERING, GATHERING), Step::Write);
        assert_eq!(slot.step(t + Duration::from_secs(5), GATHERING), Step::Write);
    }

    #[test]
    fn changes_that_come_while_waiting_replace_what_waits_and_do_not_make_it_wait_longer() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), t);
        slot.submit(with_size(50), t + Duration::from_millis(60));
        slot.submit(with_size(60), t + Duration::from_millis(140));
        // The time runs from the first change, not from the last.
        assert_eq!(slot.step(t + Duration::from_millis(149), GATHERING), Step::Wait(Duration::from_millis(1)));
        assert_eq!(slot.step(t + GATHERING, GATHERING), Step::Write);
        assert_eq!(slot.take(), Some(with_size(60)), "only the newest is written");
        assert_eq!(slot.step(t + GATHERING, GATHERING), Step::Idle, "nothing is left");
    }

    #[test]
    fn a_change_after_a_write_starts_a_new_gathering_time() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), t);
        assert!(slot.take().is_some());
        let later = t + Duration::from_millis(400);
        slot.submit(with_size(50), later);
        assert_eq!(slot.step(later, GATHERING), Step::Wait(GATHERING));
    }

    #[test]
    fn a_stream_of_changes_cannot_keep_the_write_away() {
        let t = Instant::now();
        let mut slot = Slot::default();
        // A change every 20 ms for ten seconds.
        slot.submit(with_size(40), t);
        for n in 1..500u32 {
            let now = t + Duration::from_millis(u64::from(n) * 20);
            if slot.step(now, GATHERING) == Step::Write {
                assert!(n * 20 <= 160, "the write was due at 150 ms and not later than the next change: {n}");
                return;
            }
            slot.submit(with_size(40 + n), now);
        }
        panic!("never written");
    }

    #[test]
    fn closing_writes_what_waits_at_once() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), t);
        slot.close(t + Duration::from_secs(2));
        assert_eq!(slot.step(t, GATHERING), Step::Write);
        assert!(slot.take().is_some());
        assert_eq!(slot.step(t, GATHERING), Step::Done);
    }

    #[test]
    fn closing_does_not_wait_out_a_pause_that_was_running() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), t);
        let taken = slot.take().unwrap();
        assert_eq!(slot.write_failed(taken, t, PAUSES), Held::Kept);
        assert_eq!(slot.step(t, GATHERING), Step::Wait(PAUSE));
        slot.close(t + Duration::from_secs(2));
        assert_eq!(slot.step(t, GATHERING), Step::Write, "the end does not wait for the quick pause");
    }

    // With the thread -------------------------------------------------------------------------------

    /// Short pauses for a test that waits for them: the quick and the slow one are tens of milliseconds,
    /// and the end's is ten.
    const QUICK_PAUSES: Pauses = Pauses { quick: Duration::from_millis(20), slow: Duration::from_millis(40), end: Duration::from_millis(10) };

    /// Pauses that are as good as never in a test (ten minutes) for the quick and the slow tries, and a short
    /// one for the end: only a hurry or the end can then have made a second write.
    const ONLY_THE_END: Pauses = Pauses { quick: Duration::from_secs(600), slow: Duration::from_secs(600), end: Duration::from_millis(10) };

    type Recorded = (Arc<Saver>, Arc<Mutex<Vec<Settings>>>, Arc<AtomicUsize>);

    /// A saver whose writes are noted instead of made, optionally failing at first. A failed write is not
    /// tried again for ten minutes, which is as good as never in a test.
    fn recording(gather: Duration, fail_first: usize) -> Recorded {
        recording_with(Setup { gather, pauses: ONLY_THE_END, thread: true }, fail_first)
    }

    fn recording_retrying(gather: Duration, fail_first: usize, retry: Duration) -> Recorded {
        recording_with(Setup { gather, pauses: Pauses { quick: retry, ..ONLY_THE_END }, thread: true }, fail_first)
    }

    fn recording_with(setup: Setup, fail_first: usize) -> Recorded {
        let written = Arc::new(Mutex::new(Vec::new()));
        let flips = Arc::new(AtomicUsize::new(0));
        let (seen, tries, told) = (written.clone(), Arc::new(AtomicUsize::new(0)), flips.clone());
        let saver = Saver::start_setup(
            PathBuf::from("not-used.json"),
            Box::new(move |_, settings| {
                if tries.fetch_add(1, Ordering::SeqCst) < fail_first {
                    return Err(io::Error::other("the disk said no"));
                }
                lock(&seen).push(settings.clone());
                Ok(())
            }),
            Box::new(move || {
                told.fetch_add(1, Ordering::SeqCst);
            }),
            setup,
        );
        (saver, written, flips)
    }

    /// Waits for the whole outcome of write number `n` (and of whatever the saver did with it, such as keeping
    /// the settings to try again), not only for the count: the count is raised before the flag, the flips and
    /// the keeping are done, and a test that looks in between sees a state that is not there a moment later.
    /// Not writing, under the slot's lock, means the outcome of every write so far has been dealt with.
    fn wait_for_outcome(saver: &Saver, n: u64) {
        wait_for(|| {
            let slot = lock(&saver.slot);
            !slot.writing && saver.writes() >= n
        });
    }

    #[test]
    fn the_newest_change_is_what_ends_up_written() {
        let (saver, written, _) = recording(Duration::from_millis(30), 0);
        for size in 30..60 {
            saver.submit(with_size(size));
        }
        assert!(saver.finish(Duration::from_secs(5)));
        let written = lock(&written);
        assert_eq!(written.last(), Some(&with_size(59)));
        assert!(written.len() <= 3, "thirty changes are a few writes, not thirty: {}", written.len());
        assert_eq!(saver.writes() as usize, written.len());
    }

    #[test]
    fn finish_writes_what_is_waiting_without_waiting_for_the_gathering_time() {
        // A gathering time so long that only closing can have caused the write.
        let (saver, written, _) = recording(Duration::from_secs(600), 0);
        saver.submit(with_size(44));
        assert!(saver.pending());
        let started = Instant::now();
        assert!(saver.finish(Duration::from_secs(5)));
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(*lock(&written), vec![with_size(44)]);
        assert!(!saver.pending());
        // Again, and a change after the end is not written (and does not hang).
        assert!(saver.finish(Duration::from_secs(1)));
        saver.submit(with_size(45));
        assert_eq!(lock(&written).len(), 1);
    }

    #[test]
    fn finish_with_nothing_waiting_just_stops() {
        let (saver, written, _) = recording(Duration::from_secs(600), 0);
        assert!(saver.finish(Duration::from_secs(5)));
        assert!(lock(&written).is_empty());
    }

    #[test]
    fn a_disk_that_hangs_does_not_hold_up_finish_beyond_its_patience() {
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        let gate = release.clone();
        let saver = Saver::start_with(
            PathBuf::from("not-used.json"),
            Box::new(move |_, _| {
                let (open, signal) = &*gate;
                let _ = signal.wait_timeout_while(lock(open), Duration::from_secs(20), |open| !*open);
                Ok(())
            }),
            Box::new(|| {}),
            Duration::from_millis(1),
            RETRY_PAUSE,
        );
        saver.submit(with_size(44));
        thread::sleep(Duration::from_millis(100));
        let started = Instant::now();
        assert!(!saver.finish(Duration::from_millis(200)), "the write is still stuck");
        assert!(started.elapsed() < Duration::from_secs(5), "and the caller was not kept");
        // The disk comes back: the thread ends by itself.
        *lock(&release.0) = true;
        release.1.notify_all();
        assert!(saver.finish(Duration::from_secs(5)));
    }

    #[test]
    fn a_failing_write_flips_the_flag_once_and_a_good_one_flips_it_back() {
        // What happens, in order, is noted by the disk and by the flag's listener in one list, so that
        // the test says what came before what and does not depend on how fast this machine is: the
        // first two writes fail, the third works.
        let events = Arc::new(Mutex::new(Vec::new()));
        let (on_disk, on_flip, tries) = (events.clone(), events.clone(), AtomicUsize::new(0));
        let saver = Saver::start_setup(
            PathBuf::from("not-used.json"),
            Box::new(move |_, _| {
                let result = if tries.fetch_add(1, Ordering::SeqCst) < 2 { Err(io::Error::other("the disk said no")) } else { Ok(()) };
                lock(&on_disk).push(if result.is_ok() { "written" } else { "refused" });
                result
            }),
            Box::new(move || lock(&on_flip).push("told")),
            Setup { gather: Duration::from_millis(1), pauses: QUICK_PAUSES, thread: true },
        );
        saver.submit(with_size(40));
        wait_for_outcome(&saver, 3);
        wait_for(|| !saver.failed());
        assert_eq!(
            *lock(&events),
            ["refused", "told", "refused", "written", "told"],
            "told once for the first failure, not again for the second, and once when a write works"
        );
        assert!(!saver.pending());
        assert!(saver.finish(Duration::from_secs(5)));
    }

    #[test]
    fn a_change_whose_write_failed_is_written_again_without_another_change() {
        let (saver, written, _) = recording_retrying(Duration::from_millis(1), 1, Duration::from_millis(30));
        saver.submit(with_size(40));
        // Nothing else is changed, and the disk is good again: the change still gets there. The second
        // write is the one that works; the outcome is waited for, not only the file.
        wait_for_outcome(&saver, 2);
        assert_eq!(*lock(&written), vec![with_size(40)]);
        assert!(!saver.failed());
        assert!(!saver.pending());
        assert!(saver.finish(Duration::from_secs(5)));
        assert_eq!(lock(&written).len(), 1, "once written it is not written again");
    }

    #[test]
    fn the_end_makes_one_last_try_for_a_change_whose_write_failed() {
        // The pause before another try is ten minutes: only the end can have made the second write.
        let (saver, written, _) = recording(Duration::from_millis(1), 1);
        saver.submit(with_size(41));
        wait_for_outcome(&saver, 1);
        assert!(saver.failed());
        assert!(saver.pending(), "the change is held, not dropped");
        assert!(saver.finish(Duration::from_secs(5)));
        assert_eq!(*lock(&written), vec![with_size(41)]);
        assert!(!saver.failed());
    }

    #[test]
    fn a_write_that_fails_once_at_the_very_end_is_tried_again_and_written() {
        // A gathering time so long that the only write there is happens under the end, and the disk
        // refuses it once (a file that another program holds for a moment).
        let (saver, written, _) = recording(Duration::from_secs(600), 1);
        saver.submit(with_size(43));
        assert!(saver.finish(Duration::from_secs(5)));
        assert_eq!(*lock(&written), vec![with_size(43)], "the second try of the end got it there");
        assert_eq!(saver.writes(), 2);
        assert!(!saver.failed());
        assert!(!saver.pending());
    }

    #[test]
    fn a_write_that_keeps_failing_at_the_end_is_tried_for_the_patience_given_and_then_let_go() {
        let (saver, written, _) = recording(Duration::from_secs(600), 1_000_000);
        saver.submit(with_size(42));
        let patience = Duration::from_millis(1000);
        let started = Instant::now();
        let done = saver.finish(patience);
        let took = started.elapsed();
        assert!(took < patience + Duration::from_millis(500), "the end was held up for {took:?}");
        assert!(took >= Duration::from_millis(100), "it did try for a while: {took:?}");
        // The thread ends though the disk refused. On a machine that stalls for longer than what is kept
        // back of the patience the answer is "not yet", and it is then only waited for.
        assert!(done || took >= patience, "neither ended nor out of patience: {took:?}");
        wait_for(|| lock(&saver.slot).finished);
        assert!(lock(&written).is_empty());
        assert!(saver.failed());
        assert!(!saver.pending(), "let go, not kept for ever");
        let tries = saver.writes();
        assert!(tries >= 2, "more than the one try: {tries}");
        // Nothing runs after `finish` has returned.
        thread::sleep(Duration::from_millis(150));
        assert_eq!(saver.writes(), tries);
    }

    #[test]
    fn a_hurry_and_then_the_end_on_a_disk_that_keeps_refusing_tries_inside_the_patience_only() {
        let (saver, written, _) = recording(Duration::from_millis(1), 1_000_000);
        saver.submit(with_size(45));
        wait_for_outcome(&saver, 1);
        assert!(saver.pending(), "held for the quick pause, which is ten minutes here");
        // The hurry is a try at once, whatever the pause: it fails and the change is held again.
        saver.hurry();
        wait_for_outcome(&saver, 2);
        assert!(saver.pending());
        assert_eq!(saver.writes(), 2, "a hurry is one try, not a loop");
        let started = Instant::now();
        assert!(saver.finish(Duration::from_millis(600)));
        assert!(started.elapsed() < Duration::from_millis(600) + Duration::from_millis(500));
        let tries = saver.writes();
        assert!(tries >= 4, "the first, the hurry, and at least two of the end: {tries}");
        assert!(lock(&written).is_empty());
        assert!(!saver.pending());
        thread::sleep(Duration::from_millis(150));
        assert_eq!(saver.writes(), tries, "none after `finish` has returned");
    }

    #[test]
    fn an_end_with_no_patience_makes_the_one_try_and_no_more() {
        let (saver, _, _) = recording(Duration::from_secs(600), 1_000_000);
        saver.submit(with_size(46));
        // Whether `finish` has the answer in time or not, the thread has the one try and then ends.
        let _ = saver.finish(Duration::ZERO);
        wait_for(|| lock(&saver.slot).finished);
        assert_eq!(saver.writes(), 1);
        assert!(saver.failed());
    }

    // No thread: a change is written where it is made ---------------------------------------------------------

    fn without_thread(fail_first: usize) -> Recorded {
        recording_with(Setup { gather: Duration::from_millis(1), pauses: ONLY_THE_END, thread: false }, fail_first)
    }

    #[test]
    fn without_a_thread_a_failed_write_is_kept_and_written_once_when_the_program_ends() {
        let (saver, written, _) = without_thread(1);
        assert!(!saver.threaded.load(Ordering::SeqCst));
        saver.submit(with_size(40));
        assert_eq!(saver.writes(), 1, "written where it was made");
        assert!(saver.failed());
        assert!(saver.pending(), "and kept, because that write failed");
        saver.hurry();
        assert_eq!(saver.writes(), 1, "a hurry has nobody to hurry");
        assert!(saver.finish(Duration::from_secs(5)));
        assert_eq!(*lock(&written), vec![with_size(40)]);
        assert_eq!(saver.writes(), 2);
        assert!(!saver.failed());
        assert!(!saver.pending());
        // Once: asking again writes nothing more.
        assert!(saver.finish(Duration::from_secs(5)));
        assert_eq!(saver.writes(), 2);
    }

    #[test]
    fn without_a_thread_a_newer_change_takes_the_place_of_the_one_that_was_kept() {
        let (saver, written, _) = without_thread(1);
        saver.submit(with_size(40));
        assert!(saver.pending());
        saver.submit(with_size(41));
        assert!(!saver.pending(), "the newer one was written, so nothing is owed");
        assert!(saver.finish(Duration::from_secs(5)));
        assert_eq!(*lock(&written), vec![with_size(41)]);
        assert_eq!(saver.writes(), 2, "the end had nothing to write");
    }

    #[test]
    fn without_a_thread_the_end_tries_once_and_lets_go() {
        let (saver, written, _) = without_thread(1_000_000);
        saver.submit(with_size(40));
        assert!(saver.finish(Duration::from_secs(5)), "the end is not held up by a disk that refuses");
        assert_eq!(saver.writes(), 2, "the change of the end is the one more try");
        assert!(lock(&written).is_empty());
        assert!(saver.failed());
        assert!(!saver.pending());
        assert!(saver.finish(Duration::from_secs(5)));
        assert_eq!(saver.writes(), 2, "and nothing runs after it");
    }

    #[test]
    fn hurry_writes_what_waits_at_once_and_the_thread_goes_on() {
        // A gathering time so long that only the hurry can have caused the first write.
        let (saver, written, _) = recording(Duration::from_secs(600), 0);
        saver.hurry();
        thread::sleep(Duration::from_millis(30));
        assert_eq!(saver.writes(), 0, "nothing waited, so nothing was written");
        saver.submit(with_size(50));
        saver.hurry();
        wait_for_outcome(&saver, 1);
        assert_eq!(*lock(&written), vec![with_size(50)]);
        // Still running: a later change is written, at the end at the latest.
        saver.submit(with_size(51));
        assert!(saver.finish(Duration::from_secs(5)));
        assert_eq!(*lock(&written), vec![with_size(50), with_size(51)]);
    }

    // The slot, with made-up instants -------------------------------------------------------------

    const PAUSE: Duration = Duration::from_secs(5);
    const SLOW: Duration = Duration::from_secs(300);
    const END: Duration = Duration::from_millis(250);
    const PAUSES: Pauses = Pauses { quick: PAUSE, slow: SLOW, end: END };

    #[test]
    fn the_usual_pauses_are_five_seconds_five_minutes_and_a_quarter_of_a_second() {
        assert_eq!(Pauses::USUAL, PAUSES);
        assert_eq!((RETRY_PAUSE, MOST_RETRIES), (PAUSE, 6));
        assert!(END_MARGIN < Duration::from_secs(2), "what is kept back is less than the patience the program gives the end");
    }

    #[test]
    fn a_failed_write_is_kept_and_not_tried_again_before_the_pause_is_over() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), t);
        let taken = slot.take().unwrap();
        assert_eq!(slot.write_failed(taken, t, PAUSES), Held::Kept);
        assert_eq!(slot.next, Some(with_size(40)));
        assert_eq!(slot.step(t, GATHERING), Step::Wait(PAUSE));
        assert_eq!(slot.step(t + Duration::from_secs(4), GATHERING), Step::Wait(Duration::from_secs(1)));
        assert_eq!(slot.step(t + PAUSE, GATHERING), Step::Write);
        // The end does not wait for it.
        slot.close(t + Duration::from_secs(2));
        assert_eq!(slot.step(t, GATHERING), Step::Write);
    }

    #[test]
    fn a_change_made_during_a_quick_pause_waits_for_it() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), t);
        let taken = slot.take().unwrap();
        slot.write_failed(taken, t, PAUSES);
        slot.submit(with_size(41), t + Duration::from_secs(1));
        assert_eq!(slot.step(t + Duration::from_secs(2), GATHERING), Step::Wait(Duration::from_secs(3)), "a failing disk is not asked sooner");
        assert_eq!(slot.step(t + PAUSE, GATHERING), Step::Write);
        assert_eq!(slot.take(), Some(with_size(41)));
    }

    #[test]
    fn a_newer_change_is_what_is_written_after_a_failure_and_the_older_one_is_let_go() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), t);
        let taken = slot.take().unwrap();
        // While it was being written a newer one came in.
        slot.submit(with_size(41), t + Duration::from_millis(10));
        assert_eq!(slot.write_failed(taken, t + Duration::from_millis(20), PAUSES), Held::Replaced);
        assert_eq!(slot.take(), Some(with_size(41)));
        assert_eq!(slot.next, None);
    }

    #[test]
    fn a_failure_while_the_program_ends_is_tried_again_while_the_patience_lasts_and_then_let_go() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), t);
        slot.close(t + Duration::from_millis(1000));
        // The first try of the end fails at t: there is time for another, a quarter of a second on.
        let taken = slot.take().unwrap();
        assert_eq!(slot.write_failed(taken, t, PAUSES), Held::Kept);
        assert_eq!(slot.next, Some(with_size(40)));
        assert_eq!(slot.step(t, GATHERING), Step::Wait(END), "a short pause, not the end's usual 'at once'");
        assert_eq!(slot.step(t + Duration::from_millis(100), GATHERING), Step::Wait(Duration::from_millis(150)));
        assert_eq!(slot.step(t + END, GATHERING), Step::Write);
        // Fails again at the last moment a try may still begin from: kept once more. One moment later: let go.
        let taken = slot.take().unwrap();
        assert_eq!(slot.write_failed(taken, t + Duration::from_millis(750), PAUSES), Held::Kept, "the next try would begin at the limit");
        let taken = slot.take().unwrap();
        assert_eq!(slot.write_failed(taken, t + Duration::from_millis(751), PAUSES), Held::Lost);
        assert_eq!(slot.next, None);
        assert_eq!(slot.step(t + Duration::from_millis(751), GATHERING), Step::Done, "no endless tries at the end");
    }

    #[test]
    fn a_failure_at_the_end_with_no_time_given_is_let_go_at_once() {
        let t = Instant::now();
        let mut ending = Slot { next: Some(with_size(40)), ..Slot::default() };
        ending.close(t);
        let taken = ending.take().unwrap();
        assert_eq!(ending.write_failed(taken.clone(), t, PAUSES), Held::Lost);
        // And a slot that is closing but was never told how long (which `finish` always does) lets go too.
        let mut unsure = Slot { closing: true, ..Slot::default() };
        assert_eq!(unsure.write_failed(taken, t, PAUSES), Held::Lost);
    }

    #[test]
    fn a_change_made_while_the_program_ends_is_written_at_once_and_replaces_what_failed() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), t);
        slot.close(t + Duration::from_secs(2));
        let taken = slot.take().unwrap();
        assert_eq!(slot.write_failed(taken, t, PAUSES), Held::Kept);
        slot.submit(with_size(41), t + Duration::from_millis(10));
        assert_eq!(slot.step(t + Duration::from_millis(10), GATHERING), Step::Write, "not after the short pause");
        assert_eq!(slot.take(), Some(with_size(41)));
    }

    #[test]
    fn closing_again_gives_the_end_the_later_of_the_two_limits() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.close(t + Duration::from_secs(1));
        slot.close(t + Duration::from_millis(500));
        assert_eq!(slot.give_up_at, Some(t + Duration::from_secs(1)));
        slot.close(t + Duration::from_secs(3));
        assert_eq!(slot.give_up_at, Some(t + Duration::from_secs(3)));
    }

    #[test]
    fn after_the_quick_tries_the_settings_are_tried_again_slowly_for_as_long_as_the_program_runs() {
        let mut now = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), now);
        now += GATHERING;
        // The first write and then the tries by themselves: each one is due when its pause is over, and each
        // one fails. The first six failures are followed by the quick pause, every one after that by the slow
        // one, without end.
        for tried in 1..=MOST_RETRIES + 4 {
            assert_eq!(slot.step(now, GATHERING), Step::Write, "try {tried}");
            let taken = slot.take().unwrap();
            assert_eq!(slot.write_failed(taken, now, PAUSES), Held::Kept, "try {tried}");
            let pause = if tried <= MOST_RETRIES { PAUSE } else { SLOW };
            assert_eq!(slot.step(now, GATHERING), Step::Wait(pause), "after try {tried}");
            assert_eq!(slot.step(now + pause - Duration::from_secs(1), GATHERING), Step::Wait(Duration::from_secs(1)), "after try {tried}");
            now += pause;
        }
        assert_eq!(slot.next, Some(with_size(40)), "held all the time");
        // A write that works ends it: the next failure is a first one again.
        slot.retries = 0;
        let taken = slot.take().unwrap();
        slot.write_failed(taken, now, PAUSES);
        assert_eq!(slot.step(now, GATHERING), Step::Wait(PAUSE));
    }

    #[test]
    fn a_change_made_after_the_quick_tries_is_a_fresh_chance_and_is_written_when_gathered() {
        let mut now = Instant::now();
        let mut slot = Slot::default();
        slot.submit(with_size(40), now);
        for _ in 0..=MOST_RETRIES {
            let taken = slot.take().unwrap();
            slot.write_failed(taken, now, PAUSES);
        }
        assert_eq!(slot.step(now, GATHERING), Step::Wait(SLOW));
        now += Duration::from_secs(60);
        slot.submit(with_size(41), now);
        assert_eq!(slot.step(now, GATHERING), Step::Wait(GATHERING), "not after the slow pause");
        assert_eq!(slot.step(now + GATHERING, GATHERING), Step::Write);
        // The end writes what is held, at once.
        let mut ending = Slot { next: Some(with_size(40)), ..Slot::default() };
        ending.close(now + Duration::from_secs(2));
        assert_eq!(ending.step(now, GATHERING), Step::Write);
        assert!(ending.take().is_some());
    }

    #[test]
    fn hurry_in_the_slot_skips_the_gathering_time_once() {
        let t = Instant::now();
        let mut slot = Slot::default();
        slot.hurry = true;
        assert_eq!(slot.step(t, GATHERING), Step::Idle, "nothing waits, nothing to hurry");
        slot.submit(with_size(40), t);
        assert_eq!(slot.step(t, GATHERING), Step::Write);
        assert!(slot.take().is_some());
        slot.submit(with_size(41), t);
        assert_eq!(slot.step(t, GATHERING), Step::Wait(GATHERING), "the hurry was used up by the write");
    }

    fn wait_for(done: impl Fn() -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < limit, "gave up waiting");
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn the_real_file_holds_the_last_change_after_finish() {
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-saver", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        let saver = Saver::start(path.clone(), || {});
        for size in 30..40 {
            saver.submit(with_size(size));
        }
        assert!(saver.finish(Duration::from_secs(10)));
        assert!(!saver.failed());
        assert_eq!(settings::load(&path).dock.size, 39);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_that_cannot_be_written_to_is_a_failed_save_not_a_crash() {
        // A file where the folder should be: creating the folder fails.
        let blocker = std::env::temp_dir().join(format!("wowos-test-{}-saver-blocked", std::process::id()));
        let _ = std::fs::remove_dir_all(&blocker);
        let _ = std::fs::remove_file(&blocker);
        std::fs::write(&blocker, b"in the way").unwrap();
        let saver = Saver::start(blocker.join("settings.json"), || {});
        saver.submit(with_size(40));
        assert!(saver.finish(Duration::from_secs(10)));
        assert!(saver.failed());
        let _ = std::fs::remove_file(&blocker);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_development_hook_reads_stall_and_fail() {
        use super::hook::{Hook, parse, shorten};
        assert_eq!(parse(""), Hook::default());
        assert_eq!(parse("stall:7"), Hook { stall: Some(Duration::from_secs(7)), ..Hook::default() });
        assert_eq!(parse("fail:3"), Hook { fail: 3, ..Hook::default() });
        assert_eq!(parse("stall:2, fail:1"), Hook { stall: Some(Duration::from_secs(2)), fail: 1, ..Hook::default() });
        assert_eq!(parse("stall:soon,fail:many,nonsense"), Hook::default());
        // The pauses: whole seconds, never less than one, and the usual ones where the hook says nothing.
        assert_eq!(parse("pause:2,slow:3"), Hook { pause: Some(Duration::from_secs(2)), slow: Some(Duration::from_secs(3)), ..Hook::default() });
        assert_eq!(parse("pause:0,slow:0").pause, Some(Duration::from_secs(1)));
        assert_eq!(parse("pause:0,slow:0").slow, Some(Duration::from_secs(1)));
        assert_eq!(parse("pause:soon,slow:-4"), Hook::default());
        let usual = Pauses::USUAL;
        assert_eq!(shorten(usual, Hook::default()), usual);
        let shortened = shorten(usual, parse("pause:2,slow:3"));
        assert_eq!((shortened.quick, shortened.slow, shortened.end), (Duration::from_secs(2), Duration::from_secs(3), usual.end));
    }
}
