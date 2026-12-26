//! Tests of the call and the pool: how long a call waits, what it does when the worker is slow,
//! gone, ending or stuck, and how many worker threads there can be. The workers here are stand-ins
//! that sleep, drop what they are sent or mark themselves ending, so none of this needs Windows
//! Search. The times are small (tens of milliseconds) except in the one test of the real worst case.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use windows::core::Error;

use super::reader::{Limits, Read, ReadEnd};
use super::*;

/// Times small enough for a test: 120 ms for the index and 80 ms more for the answer.
const SMALL: Timing = Timing { budget: Duration::from_millis(120), grace: Duration::from_millis(80) };

fn words(query: &str) -> Vec<String> {
    query_words(query)
}

fn hit(name: &str) -> FileHit {
    FileHit { name: name.to_string(), path: format!(r"C:\Users\someone\{name}"), folder: false, modified: None, ext: "txt".to_string(), runs: false }
}

/// Waits for something that another thread does, and fails the test if it does not happen.
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < limit, "gave up waiting for {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// An index that hands over one row and never fails.
struct OneRow;

impl Index for OneRow {
    fn run(&self, _round: Round, _sql: &str, _limits: &Limits, _stop: &dyn Fn() -> bool) -> Result<Read, Error> {
        let row = RawHit { name: "notes".to_string(), path: r"C:\Users\someone\Documents\notes.txt".to_string(), attributes: 0x20, modified: None };
        Ok(Read { rows: vec![row], seen: 1, end: ReadEnd::Exhausted })
    }
}

fn one_row_session() -> Result<Session<OneRow>, SearchError> {
    Ok(Session { index: OneRow, excluded: String::new() })
}

// The wait of a call --------------------------------------------------------------------------------

#[test]
fn a_job_that_waited_behind_a_slow_connection_is_answered_too_slow_and_not_retried_into_a_wrong_sentence() {
    // The warm-up connects for 150 ms. A search made meanwhile has 60 ms, and the caller is
    // willing to wait 2 s. It used to be dropped unanswered, the caller took that for a dead worker,
    // asked again and ended with "stopped unexpectedly"; now the worker says it was too late.
    let pool = Pool::new(
        |inbox, shared| {
            let slow = || {
                thread::sleep(Duration::from_millis(150));
                one_row_session()
            };
            worker_loop(inbox, &shared, &slow, Duration::from_secs(5));
        },
        STUCK_AFTER,
    );
    pool.warm();
    let timing = Timing { budget: Duration::from_millis(60), grace: Duration::from_secs(2) };
    let started = Instant::now();
    let result = call(&pool, &words("notes"), 8, timing);
    assert_eq!(result, Err(SearchError::TooSlow));
    // An answer, not the end of the wait (which would be 2 s later).
    assert!(started.elapsed() < Duration::from_millis(1000), "{:?}", started.elapsed());
}

#[test]
fn a_call_on_a_working_worker_gets_its_hits() {
    let pool = Pool::new(|inbox, shared| worker_loop(inbox, &shared, &|| one_row_session(), Duration::from_secs(5)), STUCK_AFTER);
    let hits = call(&pool, &words("notes"), 8, Timing::REAL).expect("an answer");
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].name.as_str(), hits[0].ext.as_str()), ("notes.txt", "txt"));
    // The same worker and connection serve the next call.
    assert_eq!(call(&pool, &words("notes"), 8, Timing::REAL).expect("an answer").len(), 1);
    assert_eq!(pool.alive.load(Ordering::SeqCst), 1);
}

#[test]
fn a_call_that_finds_its_worker_gone_looks_again_only_while_its_budget_lasts() {
    // Each job is held for 60 ms and then dropped without an answer, which the caller sees as a
    // worker that went away. The first loss comes at 60 ms, inside the 100 ms budget, so it looks
    // again; the second comes at 120 ms, after it, so it stops and says what it is: too slow.
    let pool = Pool::new(
        |inbox, _shared| {
            for message in inbox.iter() {
                thread::sleep(Duration::from_millis(60));
                drop(message);
            }
        },
        STUCK_AFTER,
    );
    let timing = Timing { budget: Duration::from_millis(100), grace: Duration::from_millis(300) };
    let started = Instant::now();
    assert_eq!(call(&pool, &words("notes"), 8, timing), Err(SearchError::TooSlow));
    assert!(started.elapsed() < timing.worst_case(), "{:?}", started.elapsed());
}

#[test]
fn a_worker_that_keeps_going_away_is_asked_for_only_a_few_times_and_the_sentence_says_what_happened() {
    let seen = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&seen);
    let pool = Pool::new(
        move |inbox, _shared| {
            for message in inbox.iter() {
                counted.fetch_add(1, Ordering::SeqCst);
                drop(message);
            }
        },
        STUCK_AFTER,
    );
    let started = Instant::now();
    let result = call(&pool, &words("notes"), 8, Timing::REAL);
    assert_eq!(result, Err(SearchError::Failed(STOPPED.to_string())));
    assert_eq!(seen.load(Ordering::SeqCst), MAX_ATTEMPTS);
    // It is not slowness, so it did not wait for the budget.
    assert!(started.elapsed() < SEARCH_BUDGET, "{:?}", started.elapsed());
}

#[test]
fn a_call_returns_the_hits_of_the_finished_rounds_when_its_wait_runs_out() {
    let pool = Pool::new(
        |inbox, _shared| {
            for message in inbox.iter() {
                if let Message::Search(job) = &message {
                    *lock(&job.partial) = Some(vec![hit("notes a.txt"), hit("notes b.txt")]);
                }
                // A later round that does not come back.
                thread::sleep(Duration::from_millis(600));
                drop(message);
            }
        },
        STUCK_AFTER,
    );
    let started = Instant::now();
    let hits = call(&pool, &words("notes"), 8, SMALL).expect("the hits so far");
    assert_eq!(hits.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["notes a.txt", "notes b.txt"]);
    assert!(started.elapsed() >= SMALL.worst_case() - Duration::from_millis(5), "{:?}", started.elapsed());
    assert!(started.elapsed() < SMALL.worst_case() + Duration::from_millis(400), "{:?}", started.elapsed());
}

#[test]
fn a_call_with_nothing_found_so_far_is_too_slow_when_its_wait_runs_out() {
    let pool = Pool::new(
        |inbox, _shared| {
            for message in inbox.iter() {
                thread::sleep(Duration::from_millis(600));
                drop(message);
            }
        },
        STUCK_AFTER,
    );
    assert_eq!(call(&pool, &words("notes"), 8, SMALL), Err(SearchError::TooSlow));
}

#[test]
fn a_call_never_waits_longer_than_the_worst_case_however_stuck_the_worker_is() {
    // The worker is inside Windows for three seconds and says nothing.
    let pool = Pool::new(
        |inbox, shared| {
            for message in inbox.iter() {
                *lock(&shared.busy_since) = Some(Instant::now());
                thread::sleep(Duration::from_secs(3));
                drop(message);
            }
        },
        STUCK_AFTER,
    );
    let started = Instant::now();
    let result = call(&pool, &words("notes"), 8, Timing::REAL);
    let took = started.elapsed();
    assert_eq!(result, Err(SearchError::TooSlow));
    assert!(took >= WORST_CASE - Duration::from_millis(5), "{took:?}");
    assert!(took < WORST_CASE + Duration::from_millis(400), "{took:?}");
    assert_eq!(WORST_CASE, SEARCH_BUDGET + REPLY_GRACE);
}

#[test]
fn the_worst_case_is_the_budget_plus_the_grace() {
    assert_eq!(WORST_CASE, Duration::from_millis(1300));
    assert_eq!(Timing::REAL.worst_case(), WORST_CASE);
}

// The queue, the ticket ---------------------------------------------------------------------------

#[test]
fn a_call_that_finds_the_queue_full_is_busy_at_once() {
    let release = Arc::new(AtomicBool::new(false));
    let taken = Arc::new(AtomicBool::new(false));
    let (gate, took) = (Arc::clone(&release), Arc::clone(&taken));
    let pool = Pool::new(
        move |inbox, _shared| {
            for message in inbox.iter() {
                took.store(true, Ordering::SeqCst);
                while !gate.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(5));
                }
                drop(message);
            }
        },
        STUCK_AFTER,
    );
    pool.submit(Message::Warm).expect("the first is taken by the worker");
    wait_until("the worker to take the first message", || taken.load(Ordering::SeqCst));
    // The queue holds eight more.
    for _ in 0..8 {
        pool.submit(Message::Warm).expect("room in the queue");
    }
    assert_eq!(pool.submit(Message::Warm), Err(SearchError::Busy));
    let started = Instant::now();
    assert_eq!(call(&pool, &words("notes"), 8, Timing::REAL), Err(SearchError::Busy));
    assert!(started.elapsed() < Duration::from_millis(200));
    release.store(true, Ordering::SeqCst);
}

#[test]
fn a_newer_ticket_overtakes_the_older_ones_of_its_pool_only() {
    let (one, other) = (Pool::new(|_, _| {}, STUCK_AFTER), Pool::new(|_, _| {}, STUCK_AFTER));
    let first = one.ticket();
    assert!(!first.overtaken());
    let second = one.ticket();
    assert!(first.overtaken() && !second.overtaken());
    let elsewhere = other.ticket();
    assert!(!elsewhere.overtaken() && first.overtaken() && !second.overtaken());
}

/// A search job for `pool` (which gives it the next ticket) and the receiver its answer goes to.
fn a_job(pool: &Pool) -> (Job, mpsc::Receiver<Result<Vec<FileHit>, SearchError>>) {
    let (reply, answer) = mpsc::sync_channel(1);
    let job = Job { words: words("notes"), limit: 8, deadline: Instant::now() + Duration::from_secs(60), ticket: pool.ticket(), partial: Arc::default(), reply };
    (job, answer)
}

/// A pool whose worker takes each message, says so, waits for `release` and then hands the message to
/// `answer`, which may reply to it.
fn a_gated_pool(release: &Arc<AtomicBool>, taken: &Arc<AtomicBool>, answer: fn(Message)) -> Pool {
    let (gate, took) = (Arc::clone(release), Arc::clone(taken));
    Pool::new(
        move |inbox, _shared| {
            for message in inbox.iter() {
                took.store(true, Ordering::SeqCst);
                while !gate.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(5));
                }
                answer(message);
            }
        },
        STUCK_AFTER,
    )
}

#[test]
fn a_call_that_a_newer_one_replaced_says_so_when_its_wait_runs_out_and_not_what_it_had_found() {
    // The worker leaves the hits of a first round and then stalls in a later one. The person types
    // again while the call waits: the wait ends at the worst case, and the list the call holds is
    // for words that were changed.
    let taken = Arc::new(AtomicBool::new(false));
    let took = Arc::clone(&taken);
    let pool = Pool::new(
        move |inbox, _shared| {
            for message in inbox.iter() {
                if let Message::Search(job) = &message {
                    *lock(&job.partial) = Some(vec![hit("notes a.txt")]);
                }
                took.store(true, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(600));
                drop(message);
            }
        },
        STUCK_AFTER,
    );
    let result = thread::scope(|scope| {
        let older = scope.spawn(|| call(&pool, &words("notes"), 8, SMALL));
        wait_until("the worker to take the job", || taken.load(Ordering::SeqCst));
        let _newer = pool.ticket();
        older.join().expect("the call returns")
    });
    assert_eq!(result, Err(SearchError::Replaced));
}

#[test]
fn a_slow_or_failed_answer_to_a_call_that_a_newer_one_replaced_is_replaced() {
    // The same answer (too slow, from the worker), for a call that was and one that was not replaced
    // while the worker had it.
    for (replaced, expected) in [(false, SearchError::TooSlow), (true, SearchError::Replaced)] {
        let (release, taken) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let pool = a_gated_pool(&release, &taken, |message| {
            if let Message::Search(job) = message {
                let _ = job.reply.send(Err(SearchError::TooSlow));
            }
        });
        let result = thread::scope(|scope| {
            let call_made = scope.spawn(|| call(&pool, &words("notes"), 8, Timing::REAL));
            wait_until("the worker to take the job", || taken.load(Ordering::SeqCst));
            if replaced {
                let _newer = pool.ticket();
            }
            release.store(true, Ordering::SeqCst);
            call_made.join().expect("the call returns")
        });
        assert_eq!(result, Err(expected), "replaced: {replaced}");
    }
}

#[test]
fn a_call_that_is_refused_is_still_the_newest_and_the_search_that_was_running_is_overtaken_before_it() {
    // The worker holds the first job; eight more wait behind it, which is all the queue takes. Each
    // of them overtook the one before, so the running search is already unwanted when a ninth call
    // is refused with `Busy`: the refusal takes nothing from it. What it overtakes is the last job
    // in the queue, for text the person has since changed, and its own `Busy` tells the caller to ask.
    let (release, taken) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let pool = a_gated_pool(&release, &taken, drop);
    let mut tickets = Vec::new();
    let mut answers = Vec::new();
    for i in 0..9 {
        let (job, answer) = a_job(&pool);
        tickets.push(job.ticket.clone());
        answers.push(answer);
        pool.submit(Message::Search(job)).expect("room for it");
        if i == 0 {
            wait_until("the worker to take the first job", || taken.load(Ordering::SeqCst));
        }
    }
    assert!(tickets[..8].iter().all(Ticket::overtaken), "the running search and the seven behind it");
    assert!(!tickets[8].overtaken());
    assert_eq!(call(&pool, &words("notes"), 8, Timing::REAL), Err(SearchError::Busy));
    assert!(tickets[8].overtaken(), "a call that is refused is still a newer call");
    release.store(true, Ordering::SeqCst);
}

// Ending workers, stuck workers, and how many there can be --------------------------------------------

/// Sets a flag when it is dropped, and notes whether its worker had marked itself ending by then.
struct Probe {
    shared: Arc<Shared>,
    ending_when_dropped: Arc<AtomicBool>,
    dropped: Arc<AtomicBool>,
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.ending_when_dropped.store(self.shared.ending.load(Ordering::SeqCst), Ordering::SeqCst);
        self.dropped.store(true, Ordering::SeqCst);
    }
}

impl Index for Probe {
    fn run(&self, _round: Round, _sql: &str, _limits: &Limits, _stop: &dyn Fn() -> bool) -> Result<Read, Error> {
        Err(Error::from(windows::Win32::Foundation::E_FAIL))
    }
}

#[test]
fn a_worker_marks_itself_ending_before_it_lets_go_of_its_connection() {
    let shared = Arc::new(Shared::default());
    let (ending_when_dropped, dropped) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    let (jobs, inbox) = mpsc::sync_channel(8);
    let thread_shared = Arc::clone(&shared);
    let (flag, done) = (Arc::clone(&ending_when_dropped), Arc::clone(&dropped));
    let worker = thread::spawn(move || {
        let open = || Ok(Session { index: Probe { shared: Arc::clone(&thread_shared), ending_when_dropped: Arc::clone(&flag), dropped: Arc::clone(&done) }, excluded: String::new() });
        worker_loop(inbox, &thread_shared, &open, Duration::from_millis(60));
    });
    jobs.send(Message::Warm).expect("the worker is there");
    // Idle for 60 ms with the connection made: the worker ends by itself, the sender still alive.
    worker.join().expect("the worker returns");
    assert!(dropped.load(Ordering::SeqCst), "the connection was let go of");
    assert!(ending_when_dropped.load(Ordering::SeqCst), "and the worker said it was ending before that");
    assert!(shared.ending.load(Ordering::SeqCst));
    drop(jobs);
}

/// A connection that takes a while to let go of, as one to a wedged service does.
struct SlowToLetGo {
    let_go: Arc<AtomicBool>,
}

impl Drop for SlowToLetGo {
    fn drop(&mut self) {
        thread::sleep(Duration::from_millis(300));
        self.let_go.store(true, Ordering::SeqCst);
    }
}

impl Index for SlowToLetGo {
    fn run(&self, _round: Round, _sql: &str, _limits: &Limits, _stop: &dyn Fn() -> bool) -> Result<Read, Error> {
        Err(Error::from(windows::Win32::Foundation::E_FAIL))
    }
}

#[test]
fn a_worker_that_is_ending_closes_its_queue_before_it_lets_go_of_its_connection() {
    // After its idle time the worker marks itself ending and then spends 300 ms letting go of the
    // connection. A job handed to it in that time must not sit in its queue until that is over: it is
    // dropped at once (its caller sees the worker go and looks again) and nothing more is accepted.
    let pool = Pool::new(|_, _| {}, STUCK_AFTER);
    let shared = Arc::new(Shared::default());
    let let_go = Arc::new(AtomicBool::new(false));
    let (jobs, inbox) = mpsc::sync_channel(8);
    let (thread_shared, flag) = (Arc::clone(&shared), Arc::clone(&let_go));
    let worker = thread::spawn(move || {
        let open = || Ok(Session { index: SlowToLetGo { let_go: Arc::clone(&flag) }, excluded: String::new() });
        worker_loop(inbox, &thread_shared, &open, Duration::from_millis(60));
    });
    jobs.send(Message::Warm).expect("the worker is there");
    wait_until("the worker to mark itself ending", || shared.ending.load(Ordering::SeqCst));
    let mut answers = Vec::new();
    wait_until("the queue to be closed", || {
        let (job, answer) = a_job(&pool);
        match jobs.try_send(Message::Search(job)) {
            Ok(()) => {
                answers.push(answer);
                false
            }
            Err(TrySendError::Disconnected(_)) => true,
            Err(TrySendError::Full(_)) => false,
        }
    });
    assert!(!let_go.load(Ordering::SeqCst), "the connection was still being let go of: the queue closed first");
    // Whatever was accepted in between was dropped with the queue, not answered and not left waiting.
    for answer in &answers {
        assert_eq!(answer.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
    worker.join().expect("the worker returns");
    assert!(let_go.load(Ordering::SeqCst));
}

#[test]
fn a_worker_that_is_ending_is_replaced_even_when_its_teardown_does_not_finish() {
    // Each worker marks itself ending at once and then sits in its "teardown" for a while.
    let started = Arc::new(AtomicUsize::new(0));
    let marked = Arc::new(AtomicUsize::new(0));
    let (count_started, count_marked) = (Arc::clone(&started), Arc::clone(&marked));
    let pool = Pool::new(
        move |inbox, shared| {
            count_started.fetch_add(1, Ordering::SeqCst);
            shared.ending.store(true, Ordering::SeqCst);
            count_marked.fetch_add(1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(300));
            drop(inbox);
        },
        STUCK_AFTER,
    );
    pool.submit(Message::Warm).expect("a worker is started");
    wait_until("the first worker to mark itself ending", || marked.load(Ordering::SeqCst) == 1);
    // Its queue still takes messages (the receiver is alive) and nothing answers them. It must not be used.
    pool.submit(Message::Warm).expect("a second worker is started");
    wait_until("a second worker to start", || started.load(Ordering::SeqCst) == 2);
    wait_until("both workers to end", || pool.alive.load(Ordering::SeqCst) == 0);
}

#[test]
fn at_most_three_workers_are_alive_and_a_fourth_call_is_busy_without_starting_another() {
    let release = Arc::new(AtomicBool::new(false));
    let started = Arc::new(AtomicUsize::new(0));
    let (gate, count) = (Arc::clone(&release), Arc::clone(&started));
    // Every worker is stuck inside "Windows" with the first message it gets, as far as the pool can tell.
    let pool = Pool::new(
        move |inbox, shared| {
            count.fetch_add(1, Ordering::SeqCst);
            for message in inbox.iter() {
                *lock(&shared.busy_since) = Some(Instant::now());
                while !gate.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(5));
                }
                *lock(&shared.busy_since) = None;
                drop(message);
            }
        },
        Duration::from_millis(30),
    );
    for expected in 1..=3 {
        pool.submit(Message::Warm).expect("a worker takes it");
        wait_until("the worker to start", || started.load(Ordering::SeqCst) == expected);
        // Long enough for this one to count as stuck at the next call.
        thread::sleep(Duration::from_millis(80));
    }
    assert_eq!(pool.alive.load(Ordering::SeqCst), 3);
    // The current worker is stuck and three are alive: no fourth thread.
    assert_eq!(pool.submit(Message::Warm), Err(SearchError::Busy));
    assert_eq!(call(&pool, &words("notes"), 8, SMALL), Err(SearchError::Busy));
    pool.warm();
    assert_eq!(started.load(Ordering::SeqCst), 3);
    assert_eq!(pool.alive.load(Ordering::SeqCst), 3);
    // The one in the slot is not given up: when its call comes back it serves again.
    release.store(true, Ordering::SeqCst);
    wait_until("the current worker to come back from Windows", || !lock(&pool.slot).as_ref().is_some_and(|w| w.is_stuck(Duration::from_millis(30))));
    pool.submit(Message::Warm).expect("the worker that came back takes it");
    assert_eq!(started.load(Ordering::SeqCst), 3);
    // Every thread that ends is counted out: the old ones when they come back, the current one
    // when its pool lets go of it.
    *lock(&pool.slot) = None;
    wait_until("every worker thread to end and be counted out", || pool.alive.load(Ordering::SeqCst) == 0);
}

#[test]
fn a_stuck_worker_is_replaced_by_a_new_one_while_there_is_room() {
    let release = Arc::new(AtomicBool::new(false));
    let started = Arc::new(AtomicUsize::new(0));
    let (gate, count) = (Arc::clone(&release), Arc::clone(&started));
    let pool = Pool::new(
        move |inbox, shared| {
            count.fetch_add(1, Ordering::SeqCst);
            for message in inbox.iter() {
                *lock(&shared.busy_since) = Some(Instant::now());
                // Only the first worker is stuck; the one that replaces it answers.
                if count.load(Ordering::SeqCst) == 1 {
                    while !gate.load(Ordering::SeqCst) {
                        thread::sleep(Duration::from_millis(5));
                    }
                } else if let Message::Search(job) = &message {
                    let _ = job.reply.send(Ok(vec![hit("notes a.txt")]));
                }
                *lock(&shared.busy_since) = None;
            }
        },
        Duration::from_millis(30),
    );
    pool.warm();
    wait_until("the first worker to be busy", || started.load(Ordering::SeqCst) == 1 && lock(&pool.slot).as_ref().is_some_and(|w| w.is_stuck(Duration::from_millis(30))));
    let hits = call(&pool, &words("notes"), 8, Timing::REAL).expect("the new worker answers");
    assert_eq!(hits.len(), 1);
    assert_eq!(started.load(Ordering::SeqCst), 2);
    release.store(true, Ordering::SeqCst);
}
