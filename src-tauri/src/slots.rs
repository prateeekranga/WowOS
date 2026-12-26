//! Places for calls into Windows that may not return.
//!
//! Starting a program, opening a document or showing it in its folder ends in a call that can wait
//! as long as a server that has gone away, or a handler that hangs, takes to answer: minutes, or for
//! ever. Each such call is made on a thread of its own, which holds a place in a set while it waits.
//! The set keeps the number of threads that wait bounded (a click on a program that hangs adds nothing
//! to the thread that already waits for it, and past the cap the next call is dropped) and says so in
//! the report.
//!
//! A place has an age. A call that has not come back after `GIVEN_UP` is given up: its place is moved
//! aside and no longer counts against the cap, so that four hanging calls do not refuse every start
//! until the program is restarted. Its thread is still there, though, and is counted for as long as it
//! is: when too many are, a key that already has one of them is refused instead of adding another.
//!
//! The place is given back by its TOKEN and not by its key, wherever it is by then: a call that comes
//! back late must not take away the place of a newer call for the same thing. A call that returns after
//! its place was given up may have started the program a second time; that cost is accepted.
//!
//! The keys are in memory only and never written to the log: a key is often the path of a program.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::store::lock;

/// How long a call into Windows may take before its place is given up.
pub const GIVEN_UP: Duration = Duration::from_secs(180);

/// How many abandoned threads may be alive before a key that already has one of them is refused.
const MOST_ABANDONED: usize = 8;

/// The longest the test hook may make `GIVEN_UP`, in seconds.
#[cfg(debug_assertions)]
const MOST_HOOK_SECS: u64 = 3600;

/// How long a place may be held before it is given up: `GIVEN_UP`, and in a development build the
/// number of seconds in `WOWOS_GIVEN_UP_SECS`, so that a test can see a place given up in seconds and
/// not in minutes. Read once. A release build has no such thing.
pub fn given_up() -> Duration {
    #[cfg(debug_assertions)]
    {
        static HOOK: std::sync::OnceLock<Option<Duration>> = std::sync::OnceLock::new();
        let hook = HOOK.get_or_init(|| {
            let seconds = std::env::var("WOWOS_GIVEN_UP_SECS").ok().and_then(|text| hook_seconds(&text))?;
            log::debug!("slots: a place is given up after {seconds} s by the test hook");
            Some(Duration::from_secs(seconds))
        });
        if let Some(duration) = hook {
            return *duration;
        }
    }
    GIVEN_UP
}

/// The seconds a development hook asks for: a whole number from 1 to an hour; anything else is no hook.
#[cfg(debug_assertions)]
fn hook_seconds(text: &str) -> Option<u64> {
    text.trim().parse::<u64>().ok().filter(|seconds| (1..=MOST_HOOK_SECS).contains(seconds))
}

/// Why a call was not given a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The same thing is under way and has not come back yet.
    Same,
    /// As many others are as the set allows.
    Full,
}

/// One call that waits: whose it is, for what, and since when.
struct Place {
    token: u64,
    key: String,
    since: Instant,
}

/// What `Table::take` decided, and what it moved aside on the way (for the log).
#[derive(Debug, PartialEq, Eq)]
struct Taken {
    place: Result<u64, Refused>,
    /// For each place given up by this call, how many whole seconds it had been held.
    given_up: Vec<u64>,
    /// When the same key was under way: for how many whole seconds.
    same_for: Option<u64>,
}

/// The books of one set: pure, with the time given, so that every rule can be tried with a clock of
/// the test's own.
#[derive(Default)]
struct Table {
    next: u64,
    under_way: Vec<Place>,
    /// Places given up whose threads have not come back.
    abandoned: Vec<Place>,
    dropped: u64,
    given_up_total: u64,
}

impl Table {
    const fn new() -> Table {
        Table { next: 0, under_way: Vec::new(), abandoned: Vec::new(), dropped: 0, given_up_total: 0 }
    }

    /// A place for `key` at `now`, with at most `most` under way and each given up after `patience`.
    fn take(&mut self, key: &str, now: Instant, most: usize, patience: Duration) -> Taken {
        // First every place that has been held too long is moved aside: it no longer counts against the
        // cap, and its key is free again.
        let mut given_up = Vec::new();
        let mut at = 0;
        while let Some(place) = self.under_way.get(at) {
            let held = now.saturating_duration_since(place.since);
            if held >= patience {
                given_up.push(held.as_secs());
                self.given_up_total = self.given_up_total.saturating_add(1);
                let place = self.under_way.swap_remove(at);
                self.abandoned.push(place);
            } else {
                at = at.saturating_add(1);
            }
        }
        let refuse = |table: &mut Table, why: Refused, same_for: Option<u64>| {
            table.dropped = table.dropped.saturating_add(1);
            Taken { place: Err(why), given_up: given_up.clone(), same_for }
        };
        if let Some(same) = self.under_way.iter().find(|place| place.key == key) {
            let age = now.saturating_duration_since(same.since).as_secs();
            return refuse(self, Refused::Same, Some(age));
        }
        // Too many threads are stuck already, and this key has one: another would only add to them.
        if self.abandoned.len() >= MOST_ABANDONED && self.abandoned.iter().any(|place| place.key == key) {
            return refuse(self, Refused::Same, None);
        }
        if self.under_way.len() >= most {
            return refuse(self, Refused::Full, None);
        }
        self.next = self.next.saturating_add(1);
        let token = self.next;
        self.under_way.push(Place { token, key: key.to_owned(), since: now });
        Taken { place: Ok(token), given_up, same_for: None }
    }

    /// Gives the place with this token back, wherever it is: under way, or given up.
    fn give_back(&mut self, token: u64) -> bool {
        if let Some(at) = self.under_way.iter().position(|place| place.token == token) {
            self.under_way.swap_remove(at);
            return true;
        }
        if let Some(at) = self.abandoned.iter().position(|place| place.token == token) {
            self.abandoned.swap_remove(at);
            return true;
        }
        false
    }
}

/// A set of places: at most `most` calls under way, one for each key.
pub struct Slots {
    /// What the set is called in the log, with no key in it.
    label: &'static str,
    most: usize,
    table: Mutex<Table>,
    /// Mirrors of the table's counts, so that the report never waits for the lock.
    dropped: AtomicU64,
    given_up: AtomicU64,
}

/// A place in a set. It is given back when dropped, wherever that happens: when the thread that holds it
/// ends, or when the thread could not be started and its closure is dropped unrun.
pub struct Held {
    slots: &'static Slots,
    token: u64,
}

impl Slots {
    pub const fn new(label: &'static str, most: usize) -> Slots {
        Slots { label, most, table: Mutex::new(Table::new()), dropped: AtomicU64::new(0), given_up: AtomicU64::new(0) }
    }

    /// A place for a call about `key`, or why not. The place is built only when it was given: one built
    /// for a call that was refused would, dropped, give away the place of the call that holds it.
    pub fn take(&'static self, key: &str) -> Result<Held, Refused> {
        self.take_at(key, Instant::now(), given_up())
    }

    /// `take` with the time and the patience given.
    pub fn take_at(&'static self, key: &str, now: Instant, patience: Duration) -> Result<Held, Refused> {
        let taken = {
            let mut table = lock(&self.table);
            let taken = table.take(key, now, self.most, patience);
            self.dropped.store(table.dropped, Ordering::Relaxed);
            self.given_up.store(table.given_up_total, Ordering::Relaxed);
            taken
        };
        // Said with no lock held, and without the key.
        for seconds in &taken.given_up {
            log::warn!("{}: a call into Windows has not returned for {seconds} s; its place is given up", self.label);
        }
        if let Some(seconds) = taken.same_for {
            log::info!("{}: the same call into Windows has been under way for {seconds} s; this one was not made", self.label);
        }
        taken.place.map(|token| Held { slots: self, token })
    }

    /// How many calls hold a place and count against the cap now. One that has been held too long is still
    /// among them until the next `take`, which is when places are given up; its thread is not counted here
    /// after that (see `abandoned`).
    pub fn under_way(&self) -> usize {
        lock(&self.table).under_way.len()
    }

    /// How many calls were refused a place.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// How many places have been given up since the program began.
    pub fn abandoned(&self) -> u64 {
        self.given_up.load(Ordering::Relaxed)
    }

    /// How many threads whose places were given up have not come back. For tests.
    #[cfg(test)]
    fn stuck(&self) -> usize {
        lock(&self.table).abandoned.len()
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        lock(&self.slots.table).give_back(self.token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATIENCE: Duration = Duration::from_secs(180);
    const MOST: usize = 3;

    fn at(base: Instant, seconds: u64) -> Instant {
        base + Duration::from_secs(seconds)
    }

    /// A set of its own that lives for the rest of the test run, as the real ones do.
    fn set_of_its_own(most: usize) -> &'static Slots {
        Box::leak(Box::new(Slots::new("test", most)))
    }

    fn take(table: &mut Table, key: &str, now: Instant) -> Taken {
        table.take(key, now, MOST, PATIENCE)
    }

    // The rules, on the books, with a clock of the test's own ------------------------------------------------

    #[test]
    fn the_same_key_under_way_is_refused_and_says_for_how_long() {
        let base = Instant::now();
        let mut table = Table::new();
        assert_eq!(take(&mut table, "a", at(base, 0)).place, Ok(1));
        let again = take(&mut table, "a", at(base, 7));
        assert_eq!(again.place, Err(Refused::Same));
        assert_eq!(again.same_for, Some(7));
        assert_eq!(table.under_way.len(), 1, "the refused one holds nothing and took nothing away");
        assert_eq!(table.dropped, 1);
        // Another key is not the same.
        assert!(take(&mut table, "b", at(base, 8)).place.is_ok());
    }

    #[test]
    fn the_cap_refuses_the_next_key_as_full_and_a_place_given_back_is_used_again() {
        let base = Instant::now();
        let mut table = Table::new();
        let tokens: Vec<u64> = ["a", "b", "c"].iter().map(|key| take(&mut table, key, at(base, 0)).place.expect("room")).collect();
        assert_eq!(take(&mut table, "d", at(base, 1)).place, Err(Refused::Full));
        assert_eq!(table.under_way.len(), MOST);
        assert!(table.give_back(tokens[1]));
        assert!(take(&mut table, "d", at(base, 2)).place.is_ok());
    }

    #[test]
    fn a_place_held_too_long_is_given_up_and_no_longer_counts_against_the_cap() {
        let base = Instant::now();
        let mut table = Table::new();
        for key in ["a", "b", "c"] {
            assert!(take(&mut table, key, at(base, 0)).place.is_ok());
        }
        // Just short of the patience: still full.
        assert_eq!(take(&mut table, "d", at(base, 179)).place, Err(Refused::Full));
        assert!(take(&mut table, "d", at(base, 179)).given_up.is_empty());
        // At the patience: all three are given up, the new one has its place.
        let late = take(&mut table, "d", at(base, 180));
        assert!(late.place.is_ok());
        assert_eq!(late.given_up, vec![180, 180, 180], "one entry for each place, with the seconds it was held");
        assert_eq!(table.under_way.len(), 1);
        assert_eq!(table.abandoned.len(), 3);
        assert_eq!(table.given_up_total, 3);
    }

    #[test]
    fn the_key_of_a_place_given_up_is_free_again() {
        let base = Instant::now();
        let mut table = Table::new();
        assert!(take(&mut table, "a", at(base, 0)).place.is_ok());
        assert_eq!(take(&mut table, "a", at(base, 100)).place, Err(Refused::Same));
        let later = take(&mut table, "a", at(base, 200));
        assert!(later.place.is_ok(), "the old call had its time; this one may be made");
        assert_eq!(later.given_up, vec![200]);
        assert_eq!(table.under_way.len(), 1);
        assert_eq!(table.abandoned.len(), 1);
    }

    #[test]
    fn a_place_is_given_back_by_its_token_and_never_by_its_key() {
        let base = Instant::now();
        let mut table = Table::new();
        let old = take(&mut table, "a", at(base, 0)).place.unwrap();
        let newer = take(&mut table, "a", at(base, 200)).place.unwrap();
        assert_ne!(old, newer);
        // The old call comes back late: it gives back its own place, which is among the abandoned, and
        // the newer call for the same key keeps its place.
        assert!(table.give_back(old));
        assert_eq!(table.under_way.len(), 1);
        assert_eq!(table.under_way[0].token, newer);
        assert!(table.abandoned.is_empty());
        // Once only: a token that has been given back gives nothing a second time.
        assert!(!table.give_back(old));
        assert_eq!(table.under_way.len(), 1);
        assert!(table.give_back(newer));
        assert!(table.under_way.is_empty());
    }

    #[test]
    fn with_eight_threads_stuck_a_key_that_has_one_of_them_is_refused_and_others_are_not() {
        let base = Instant::now();
        let mut table = Table::new();
        // Eight different calls are each given up in turn, leaving eight stuck threads.
        for n in 0..MOST_ABANDONED {
            let key = format!("stuck {n}");
            assert!(table.take(&key, at(base, n as u64 * 200), 1, PATIENCE).place.is_ok(), "{key}");
        }
        let now = at(base, 8 * 200);
        // The last is still under way; seven are given up. One more call makes it eight.
        assert!(table.take("other", now, 1, PATIENCE).place.is_ok());
        assert_eq!(table.abandoned.len(), 8);
        // "stuck 0" has a thread that never came back, and there are eight of them: refused.
        let refused = table.take("stuck 0", at(base, 8 * 200 + 1), 1, PATIENCE);
        assert_eq!(refused.place, Err(Refused::Same));
        assert_eq!(refused.same_for, None);
        // A key without a stuck thread is judged by the cap alone.
        assert!(table.take("fresh", at(base, 8 * 200 + 400), 1, PATIENCE).place.is_ok());
        // When one of the stuck threads comes back, the count is seven and the key is let in again.
        let token = table.abandoned.iter().find(|place| place.key == "stuck 0").map(|place| place.token).unwrap();
        assert!(table.give_back(token));
        assert!(table.take("stuck 0", at(base, 8 * 200 + 800), 1, PATIENCE).place.is_ok());
    }

    #[test]
    fn with_fewer_than_eight_stuck_a_key_that_has_one_may_try_again() {
        let base = Instant::now();
        let mut table = Table::new();
        assert!(table.take("a", at(base, 0), 1, PATIENCE).place.is_ok());
        let again = table.take("a", at(base, 200), 1, PATIENCE);
        assert!(again.place.is_ok());
        assert_eq!(table.abandoned.len(), 1);
    }

    #[test]
    fn a_clock_that_reads_earlier_than_a_place_counts_it_as_just_taken() {
        let base = Instant::now();
        let mut table = Table::new();
        assert!(take(&mut table, "a", at(base, 100)).place.is_ok());
        // Two readings of the clock can cross: nothing is given up, nothing panics.
        let earlier = take(&mut table, "b", at(base, 50));
        assert!(earlier.place.is_ok());
        assert!(earlier.given_up.is_empty());
        assert_eq!(take(&mut table, "a", at(base, 50)).same_for, Some(0));
    }

    #[test]
    fn tokens_are_never_used_twice() {
        let base = Instant::now();
        let mut table = Table::new();
        let mut seen = std::collections::HashSet::new();
        for n in 0..100 {
            let token = take(&mut table, "a", at(base, n)).place.expect("the place is free again");
            assert!(seen.insert(token));
            assert!(table.give_back(token));
        }
    }

    // The set, with real places -------------------------------------------------------------------------------------

    #[test]
    fn a_place_comes_back_when_the_holder_is_dropped_and_a_refused_call_holds_nothing() {
        let slots = set_of_its_own(2);
        let first = slots.take("a").expect("room");
        assert_eq!(slots.take("a").err(), Some(Refused::Same));
        assert_eq!(slots.under_way(), 1, "the refused call gave nothing away");
        let second = slots.take("b").expect("room");
        assert_eq!(slots.take("c").err(), Some(Refused::Full));
        assert_eq!(slots.dropped(), 2);
        drop(first);
        assert_eq!(slots.under_way(), 1);
        assert!(slots.take("c").is_ok_and(|held| {
            drop(held);
            true
        }));
        drop(second);
        assert_eq!(slots.under_way(), 0);
    }

    #[test]
    fn a_place_comes_back_when_the_thread_could_not_be_started_or_panics() {
        let slots = set_of_its_own(2);
        let place = slots.take("a").expect("room");
        // What a thread that cannot be started does with its closure: drops it, unrun.
        let work = move || {
            let _place = place;
        };
        assert_eq!(slots.under_way(), 1);
        drop(work);
        assert_eq!(slots.under_way(), 0);
        let place = slots.take("b").expect("room");
        let ended = std::thread::spawn(move || {
            let _place = place;
            panic!("the call failed");
        })
        .join();
        assert!(ended.is_err());
        assert_eq!(slots.under_way(), 0);
    }

    #[test]
    fn a_late_return_gives_back_its_own_place_and_leaves_the_newer_one() {
        let slots = set_of_its_own(2);
        let base = Instant::now();
        let old = slots.take_at("a", base, PATIENCE).expect("room");
        let newer = slots.take_at("a", at(base, 300), PATIENCE).expect("the old one was given up");
        assert_eq!(slots.abandoned(), 1);
        assert_eq!(slots.under_way(), 1);
        assert_eq!(slots.stuck(), 1);
        drop(old);
        assert_eq!(slots.under_way(), 1, "the newer call still holds its place");
        assert_eq!(slots.stuck(), 0);
        assert_eq!(slots.take_at("a", at(base, 301), PATIENCE).err(), Some(Refused::Same));
        drop(newer);
        assert_eq!(slots.under_way(), 0);
    }

    #[test]
    fn of_many_calls_at_once_on_many_threads_exactly_the_most_are_let_in() {
        let slots = set_of_its_own(4);
        let gate = std::sync::Arc::new(std::sync::Barrier::new(16));
        let threads: Vec<_> = (0..16)
            .map(|n| {
                let gate = gate.clone();
                std::thread::spawn(move || {
                    gate.wait();
                    slots.take(&format!("call {n}"))
                })
            })
            .collect();
        let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 4);
        assert!(results.iter().filter_map(|r| r.as_ref().err()).all(|why| *why == Refused::Full));
        assert_eq!(slots.under_way(), 4);
        assert_eq!(slots.dropped(), 12);
    }

    #[test]
    fn the_patience_is_three_minutes_unless_a_development_build_is_told_otherwise() {
        assert_eq!(GIVEN_UP, Duration::from_secs(180));
        #[cfg(debug_assertions)]
        {
            assert_eq!(hook_seconds("5"), Some(5));
            assert_eq!(hook_seconds(" 180 "), Some(180));
            assert_eq!(hook_seconds("3600"), Some(3600));
            for text in ["", "0", "-1", "3601", "1.5", "five", "99999999999999999999"] {
                assert_eq!(hook_seconds(text), None, "{text:?}");
            }
        }
        #[cfg(not(debug_assertions))]
        assert_eq!(given_up(), GIVEN_UP);
    }
}
