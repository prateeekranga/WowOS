//! App and item icons, served to the interface as pictures.
//!
//! Getting an icon from Windows can take a quarter of a second, and for a program on a share that
//! does not answer, much longer, and the call cannot be cancelled. So one worker takes the requests
//! in turn and hands each lookup that needs Windows to a helper thread, and waits for it only so
//! long. A lookup that overruns is answered with a stand-in; its helper is left to finish on its own
//! and fills the cache if it ever does.
//!
//! What is remembered is not a key but a SCOPE: the place of the key's program (a network server, or
//! a drive that may not answer), or else the key itself. Several programs on one dead server are one
//! place, and one helper thread is left waiting for it however many of them are pinned. A scope has a
//! standing (`Standing`): stuck while its helper waits, resting after it gave up (the next request
//! after the rest is the probe), patient when it was slow but did answer. Every key that was given a
//! stand-in for a reason that will pass is OWED a better answer, and the pages are told, with the
//! event `icons://changed`, when asking again can give one: nothing is told otherwise.
//!
//! An app has two looks (`AppIcons`): on a tile of one shape, or as Windows gives it. The picture of each is kept apart, and a page
//! says in the address which one it wants, so that a change in Settings is a new address and never an old picture from the browser's
//! cache. Nothing else has a look: a folder, a kind of file and the dock's own pictures are the same whichever is asked.
//!
//! A real picture is kept for the session. A stand-in is kept for half a minute only, and is sent to
//! the page with `no-store` so that the browser does not keep it either.
//!
//! One rule governs the locks. The interface's thread takes the store's lock on every icon request,
//! so nothing that can wait is done while it is held: no call to Windows, no answer to a page, no
//! telling, no start of a thread, no drop of a guard that takes the lock itself.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::com::ComGuard;
use wowos_shell::dock_model::{ICON_BIN, ICON_BIN_FULL, ICON_DOWNLOADS, ICON_FILES, ICON_GRID};
use wowos_shell::folders;
use wowos_shell::icons;
use wowos_shell::model::AppIcons;
use wowos_shell::places::{self, DriveClass};
use wowos_shell::tracker::AppMeta;

use crate::store::lock;

pub struct Picture {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    /// Our own drawing because Windows gave none (yet): shown for now, asked for again later, and
    /// not to be kept by the browser.
    pub stand_in: bool,
}

/// What a request is answered with: the picture, and whether the page may keep it. A stand-in is not
/// kept, nor is a picture of another size given in place of the one asked for; every other is.
type Respond = Box<dyn FnOnce(Arc<Picture>, bool) + Send>;

/// One thing for the worker to do: answer a request, or look at what is due (a helper has ended).
enum Item {
    Ask(Ask),
    Wake,
}

struct Ask {
    key: String,
    size: u32,
    look: AppIcons,
    respond: Respond,
    /// The way back to the worker's queue, for the helper that this request may start. It is carried
    /// here and held nowhere else, so that when the last `Icons` and the last helper are gone the
    /// queue is disconnected and the worker ends.
    wake: Sender<Item>,
}

/// What a lookup found: the picture, and whether it is Windows' own (false: a stand-in).
struct Found {
    picture: Picture,
    real: bool,
}

/// How a lookup that needs Windows is made. The real one asks the shell; a test gives its own.
type Lookup = Arc<dyn Fn(&str, u32, AppIcons) -> Found + Send + Sync>;
/// The path a key's lookup may read, known without asking Windows (see `path_of_key`).
type PathOf = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;
/// Whether the place of a path answers now. Can wait as long as the network does.
type Answers = Arc<dyn Fn(&str) -> bool + Send + Sync>;
/// How Windows classes a drive letter.
type ClassOf = Arc<dyn Fn(char) -> DriveClass + Send + Sync>;
/// Tells the pages that these keys can be asked for again. Never called under a lock.
pub type Announce = Arc<dyn Fn(Vec<String>) + Send + Sync>;

/// Everything the icon server asks of the outside, so that a test can give its own.
struct Seams {
    lookup: Lookup,
    path_of: PathOf,
    answers: Answers,
    drive_class: ClassOf,
    announce: Announce,
}

/// The numbers the icons are run by. One value for the program, others for tests.
#[derive(Clone, Copy, Debug)]
struct Limits {
    /// How long the worker waits for a lookup that is expected to answer: a local program, an app.
    lookup: Duration,
    /// How long it waits for one that may not: a place that may not answer, a kind of file.
    short_wait: Duration,
    /// How long a stand-in is kept before the lookup is made again.
    retry_after: Duration,
    /// The first rest of a place that did not answer. The rests double from this.
    slow_for: Duration,
    /// How long a place that was slow but did answer is waited for with the long wait.
    patient_for: Duration,
    /// The longest rest.
    rest_cap: Duration,
    /// The most helpers alive at once. With this many left waiting, a lookup that needs Windows is
    /// answered with a stand-in at once and nothing is started.
    max_helpers: usize,
    /// The most helpers alive when one more is for a place that may not answer: the rest are kept for
    /// lookups that are not on such a place.
    place_helpers: usize,
    /// The most helpers alive for kinds of file (`folder`, `ext:...`), so that file rows cannot use
    /// up the helpers the apps need.
    type_helpers: usize,
    /// The most scopes remembered.
    max_scopes: usize,
    /// The most keys owed to one scope, and the most keys refused for want of a helper.
    max_owed: usize,
    max_busy: usize,
    /// The most different `ext:` keys kept in the cache.
    max_ext_keys: usize,
    /// The least time between two tellings of the pages.
    tell_gap: Duration,
    /// The longest the worker sleeps without looking at what is due. Never more than `slow_for`: the
    /// worker works out its next wake-up only when it wakes, and a rest is never shorter than this.
    sweep_every: Duration,
    /// How long the class of a drive letter is trusted by the worker.
    class_for: Duration,
    /// The most the kept pictures may weigh, bytes. Normal use does not come near it: it keeps a
    /// program that asks for a great many keys from growing without end.
    ceiling: usize,
}

const LIMITS: Limits = Limits {
    lookup: Duration::from_secs(4),
    short_wait: Duration::from_millis(300),
    retry_after: Duration::from_secs(30),
    slow_for: Duration::from_secs(60),
    patient_for: Duration::from_secs(600),
    rest_cap: Duration::from_secs(30 * 60),
    max_helpers: 8,
    place_helpers: 6,
    type_helpers: 2,
    max_scopes: 64,
    max_owed: 256,
    max_busy: 512,
    max_ext_keys: 256,
    tell_gap: Duration::from_millis(500),
    sweep_every: Duration::from_secs(60),
    class_for: Duration::from_secs(300),
    ceiling: 64 * 1024 * 1024,
};

/// The most keys one `icons://changed` event carries.
const MOST_KEYS_IN_AN_EVENT: usize = 64;
/// Strikes stop counting here: the rest is at its cap long before.
const MOST_STRIKES: u32 = 16;
/// How many times one of the dock's own pictures is tried when Windows has none.
const DOCK_TRIES: u32 = 3;

// Keys ---------------------------------------------------------------------------------------------------

const FOLDER: &str = "folder";
const EXT_PREFIX: &str = "ext:";
/// The longest extension of an `ext:` key.
const MOST_EXT_LEN: usize = 20;
/// The sizes pictures are made in, as `bucket` rounds to them.
const SIZES: [u32; 7] = [32, 48, 64, 96, 128, 192, 256];

/// Whether `key` names one of the dock's own pictures, which need no app behind them, or a kind of
/// file: `folder`, or `ext:<ext>` (the pictures the file rows of Search show).
pub fn is_special(key: &str) -> bool {
    [ICON_GRID, ICON_FILES, ICON_DOWNLOADS, ICON_BIN, ICON_BIN_FULL, FOLDER].contains(&key) || key.starts_with(EXT_PREFIX)
}

/// One of the dock's own pictures that Windows makes (the grid is our own drawing). The shell may not
/// be ready when the dock is first drawn at sign-in, so these are tried again when there is no picture.
fn is_dock_key(key: &str) -> bool {
    [ICON_FILES, ICON_DOWNLOADS, ICON_BIN, ICON_BIN_FULL].contains(&key)
}

/// A kind of file: waited for briefly and with a helper count of its own.
fn is_typed(key: &str) -> bool {
    key == FOLDER || key.starts_with(EXT_PREFIX)
}

/// The extension of an `ext:` key as far as it is one: up to 20 of `a-z 0-9 _ + -`. Anything else is
/// no extension, so that a page asking for made-up extensions finds one picture and not a new entry
/// each time.
fn ext_of(key: &str) -> &str {
    let ext = key.strip_prefix(EXT_PREFIX).unwrap_or("");
    let fine = ext.len() <= MOST_EXT_LEN && ext.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'+' | b'-'));
    if fine { ext } else { "" }
}

/// The key a picture is kept under: the key as asked, except that an odd `ext:` key is kept as `ext:`.
/// The pages are told keys as they asked for them, not as they are kept.
fn cache_key(key: &str) -> String {
    if key.starts_with(EXT_PREFIX) { format!("{EXT_PREFIX}{}", ext_of(key)) } else { key.to_owned() }
}

/// Whether `key` is an app, the only kind of key that has two looks: not one of the dock's own pictures, a kind of file or a kept folder.
fn is_app(key: &str) -> bool {
    !is_special(key) && !folders::is_id(key)
}

/// The look a picture is made and kept in: the one asked for when `key` is an app, else the one that every other key has.
fn look_of(key: &str, asked: AppIcons) -> AppIcons {
    if is_app(key) { asked } else { AppIcons::Plain }
}

/// The look an address asks for: `look=shape` is the tiles, and an address that says nothing is the picture as Windows gives it, which is
/// what every address was before there were looks. The page puts the word in, so that a change of look is another address.
pub fn look_in(query: Option<&str>) -> AppIcons {
    let asked = query.and_then(|query| query.split('&').find_map(|pair| pair.strip_prefix("look=")));
    if asked == Some("shape") { AppIcons::Shape } else { AppIcons::Plain }
}

/// An id the tracker made up for a process that has no app id. These come and go with processes.
fn is_pid_key(key: &str) -> bool {
    key.starts_with("pid:")
}

/// Whether an app id stays in a map of ids once the apps that exist are `live`: every id does,
/// except one that stands for a process, which goes when the process does.
pub(crate) fn keep_id(id: &str, live: impl Fn(&str) -> bool) -> bool {
    !is_pid_key(id) || live(id)
}

/// Rounds a requested size up to one of a few, so nearly equal requests share one picture.
pub fn bucket(size: u32) -> u32 {
    SIZES.into_iter().find(|b| *b >= size).unwrap_or(256)
}

/// What a lookup may read: the app's program file when the app has been met and has one; else the
/// program an installed-apps entry points at (a shortcut-based app that registered its own identifier
/// has no program of its own, and its program is only there); else the key itself when it is a path;
/// else nothing (the dock's own keys, `folder`, `ext:`, a bare identifier). Known without asking
/// Windows, so it is the one thing the interface's thread may work out about a key.
fn path_of_key(key: &str, known: &Mutex<HashMap<String, AppMeta>>, targets: &Mutex<HashMap<String, String>>) -> Option<String> {
    if is_special(key) {
        return None;
    }
    let exe = lock(known).get(key).and_then(|meta| meta.exe.clone());
    exe.or_else(|| lock(targets).get(key).cloned()).or_else(|| (key.contains('\\') || key.contains('/')).then(|| key.to_owned()))
}

// Scopes -------------------------------------------------------------------------------------------------

/// What waiting is remembered about: the place a key's program is on when that place can stop
/// answering, else the key alone.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Scope {
    Place(String),
    Key(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// A helper that the worker stopped waiting for is still alive. Nothing of this scope is asked.
    Stuck,
    /// Not asked before `until`. After it, the next request is the probe.
    Resting { until: Instant },
    /// Slow, but it answered: waited for with patience until `until`.
    Patient { until: Instant },
}

#[derive(Debug)]
struct Standing {
    state: State,
    /// How often the scope has failed in a row. Stops counting at 16.
    strikes: u32,
    /// Keys, as asked, that were given a stand-in for a reason that will pass.
    owed: Vec<String>,
}

/// One helper thread that is alive or about to be: a row of the store, added before the thread starts.
struct HelperRow {
    /// The key as asked.
    key: String,
    scope: Scope,
    /// The worker stopped waiting for this helper.
    overran: bool,
    typed: bool,
}

/// Why a request was refused a helper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    /// Every helper allowed is alive.
    Total,
    /// The helpers kept for places that may not answer are alive.
    Places,
    /// The helpers allowed for kinds of file are alive.
    Typed,
}

/// What the worker does with a request once the scope has been looked at.
enum Decision {
    /// Answered at once; nothing is started.
    Answer { picture: Arc<Picture>, keep: bool },
    /// A helper is to be started (its row is already in the store) and waited for `wait`.
    Lookup { row: u64, wait: Duration, place: bool },
}

/// How long a scope rests after `strikes` failures in a row: the first rest, then twice that, and so
/// on up to the cap. Worked out so that it cannot overflow however many strikes there are.
fn rest(limits: &Limits, strikes: u32) -> Duration {
    let exponent = strikes.clamp(1, MOST_STRIKES) - 1;
    let factor = 1u32.checked_shl(exponent).unwrap_or(u32::MAX);
    limits.slow_for.saturating_mul(factor).min(limits.rest_cap)
}

// The cache ----------------------------------------------------------------------------------------

/// A key, a size and a look.
type Slot = (String, u32, AppIcons);

struct Entry {
    picture: Arc<Picture>,
    /// When a stand-in is no longer good. A real picture has none.
    until: Option<Instant>,
    /// Order of insertion, for letting the oldest go first.
    seq: u64,
    cost: usize,
}

/// The kept pictures, by key and size, and what is remembered about places and keys that were slow.
/// Knows nothing of the clock: every call is given the time, so that all of it can be tested with a
/// given clock. It is behind one lock, and nothing in it ever waits.
struct Store {
    limits: Limits,
    map: HashMap<Slot, Entry>,
    by_age: BTreeMap<u64, Slot>,
    next_seq: u64,
    bytes: usize,
    /// How many kept pictures are for a process that has no app id (`pid:`).
    pids: usize,
    next_sweep: Option<Instant>,
    /// The `ext:` keys that have pictures kept, and when each was last used (a counter, not a time).
    ext_used: HashMap<String, u64>,
    next_use: u64,
    standing: HashMap<Scope, Standing>,
    /// The helpers that are alive or about to be, by row number.
    helpers: HashMap<u64, HelperRow>,
    next_row: u64,
    /// Keys refused a helper, and why: told once the check that refused them would pass.
    busy_owed: Vec<(String, Why)>,
    /// Keys to tell the pages about, in the order they became so, each once.
    to_tell: Vec<String>,
    to_tell_set: HashSet<String>,
    last_tell: Option<Instant>,
    /// How Windows classed each drive letter, and when it was asked.
    classes: HashMap<char, (DriveClass, Instant)>,
    // What the report says.
    lookups: u64,
    overruns: u64,
    slow_skips: u64,
    busy_skips: u64,
    gone: u64,
    owed_lost: u64,
    told: u64,
    /// Log lines made while the lock was held, written after it is let go.
    lines: Vec<&'static str>,
}

impl Store {
    fn new(limits: Limits) -> Store {
        Store {
            limits,
            map: HashMap::new(),
            by_age: BTreeMap::new(),
            next_seq: 0,
            bytes: 0,
            pids: 0,
            next_sweep: None,
            ext_used: HashMap::new(),
            next_use: 0,
            standing: HashMap::new(),
            helpers: HashMap::new(),
            next_row: 0,
            busy_owed: Vec::new(),
            to_tell: Vec::new(),
            to_tell_set: HashSet::new(),
            last_tell: None,
            classes: HashMap::new(),
            lookups: 0,
            overruns: 0,
            slow_skips: 0,
            busy_skips: 0,
            gone: 0,
            owed_lost: 0,
            told: 0,
            lines: Vec::new(),
        }
    }

    fn line(&mut self, line: &'static str) {
        self.lines.push(line);
    }

    fn take_lines(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.lines)
    }

    fn cost(slot: &Slot, picture: &Picture) -> usize {
        slot.0.len().saturating_add(picture.bytes.len())
    }

    /// The kept picture for `slot`. A stand-in that has expired is not one: it is dropped.
    fn get(&mut self, slot: &Slot, now: Instant) -> Option<Arc<Picture>> {
        let expired = self.map.get(slot)?.until.is_some_and(|until| until <= now);
        if expired {
            self.remove(slot);
            return None;
        }
        let picture = self.map.get(slot).map(|entry| entry.picture.clone())?;
        if slot.0.starts_with(EXT_PREFIX) {
            self.touch_ext(&slot.0);
        }
        Some(picture)
    }

    fn touch_ext(&mut self, key: &str) {
        self.next_use += 1;
        let tick = self.next_use;
        match self.ext_used.get_mut(key) {
            Some(used) => *used = tick,
            None => {
                self.ext_used.insert(key.to_owned(), tick);
            }
        }
    }

    fn remove(&mut self, slot: &Slot) {
        if let Some(entry) = self.map.remove(slot) {
            self.by_age.remove(&entry.seq);
            self.bytes = self.bytes.saturating_sub(entry.cost);
            if is_pid_key(&slot.0) {
                self.pids = self.pids.saturating_sub(1);
            }
        }
    }

    /// Lets go of every picture of one `ext:` key, in every size.
    fn remove_key(&mut self, key: &str) {
        for size in SIZES {
            self.remove(&(key.to_owned(), size, AppIcons::Plain));
        }
    }

    /// Keeps `picture` for `slot`: for ever, or for `keep_for`. Replaces what was there. When the kept
    /// pictures would weigh more than the ceiling, the oldest go first; one that alone is over it is
    /// not kept. No more than `max_ext_keys` different `ext:` keys are kept: the one used longest
    /// ago goes.
    fn put(&mut self, slot: Slot, picture: Arc<Picture>, now: Instant, keep_for: Option<Duration>) {
        self.sweep_stale_if_due(now);
        self.remove(&slot);
        let cost = Store::cost(&slot, &picture);
        if cost > self.limits.ceiling {
            return;
        }
        if slot.0.starts_with(EXT_PREFIX) {
            if !self.ext_used.contains_key(&slot.0) && self.ext_used.len() >= self.limits.max_ext_keys {
                let oldest = self.ext_used.iter().min_by_key(|(_, used)| **used).map(|(key, _)| key.clone());
                if let Some(oldest) = oldest {
                    self.remove_key(&oldest);
                    self.ext_used.remove(&oldest);
                }
            }
            self.touch_ext(&slot.0);
        }
        while self.bytes.saturating_add(cost) > self.limits.ceiling {
            let Some((_, oldest)) = self.by_age.pop_first() else { break };
            if let Some(entry) = self.map.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(entry.cost);
                if is_pid_key(&oldest.0) {
                    self.pids = self.pids.saturating_sub(1);
                }
            }
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        if is_pid_key(&slot.0) {
            self.pids += 1;
        }
        self.bytes = self.bytes.saturating_add(cost);
        self.by_age.insert(seq, slot.clone());
        self.map.insert(slot, Entry { picture, until: keep_for.map(|d| now + d), seq, cost });
    }

    /// Once in a while, drops stand-ins that expired without being asked about again.
    fn sweep_stale_if_due(&mut self, now: Instant) {
        match self.next_sweep {
            None => self.next_sweep = Some(now + self.limits.sweep_every),
            Some(due) if due <= now => {
                self.next_sweep = Some(now + self.limits.sweep_every);
                let stale: Vec<Slot> =
                    self.map.iter().filter(|(_, e)| e.until.is_some_and(|until| until <= now)).map(|(slot, _)| slot.clone()).collect();
                for slot in &stale {
                    self.remove(slot);
                }
            }
            Some(_) => {}
        }
    }

    /// The nearest size of the same key and look that is kept as a real picture, if any: what a page is shown
    /// for now when the size it asked for cannot be had. Does not change the cache.
    fn nearest_real(&self, key: &str, size: u32, look: AppIcons) -> Option<Arc<Picture>> {
        let mut slot: Slot = (key.to_owned(), 0, look);
        let mut best: Option<(u32, Arc<Picture>)> = None;
        for other in SIZES {
            if other == size {
                continue;
            }
            slot.1 = other;
            let Some(entry) = self.map.get(&slot) else { continue };
            if entry.until.is_some() || entry.picture.stand_in {
                continue;
            }
            // The nearest; the larger of two equally near, which shrinks better than it stretches.
            let better = best.as_ref().is_none_or(|(held, _)| (other.abs_diff(size), std::cmp::Reverse(other)) < (held.abs_diff(size), std::cmp::Reverse(*held)));
            if better {
                best = Some((other, entry.picture.clone()));
            }
        }
        best.map(|(_, picture)| picture)
    }

    /// What is given in place of `slot` when it cannot be had now: a real picture of the same key in
    /// another size, or the stand-in.
    fn stand_in_for(&self, slot: &Slot) -> Arc<Picture> {
        self.nearest_real(&slot.0, slot.1, slot.2).unwrap_or_else(|| stand_in_of(&slot.0))
    }

    /// Lets go of everything for ids of processes that `live` no longer lists: pictures, scopes of
    /// such a key, and such keys in every list of keys owed. Returns how many pictures went. Cheap when
    /// there is nothing of the kind, which is nearly always.
    fn forget_pids(&mut self, live: impl Fn(&str) -> bool) -> usize {
        self.standing.retain(|scope, _| match scope {
            Scope::Key(key) => keep_id(key, &live),
            Scope::Place(_) => true,
        });
        for entry in self.standing.values_mut() {
            entry.owed.retain(|key| keep_id(key, &live));
        }
        self.busy_owed.retain(|(key, _)| keep_id(key, &live));
        self.to_tell.retain(|key| keep_id(key, &live));
        self.to_tell_set.retain(|key| keep_id(key, &live));
        if self.pids == 0 {
            return 0;
        }
        let gone: Vec<Slot> = self.map.keys().filter(|slot| !keep_id(&slot.0, &live)).cloned().collect();
        for slot in &gone {
            self.remove(slot);
        }
        gone.len()
    }

    // Drives ---------------------------------------------------------------------------------------------

    /// How Windows classed a letter when it was last asked, however long ago.
    fn class_of(&self, letter: char) -> Option<DriveClass> {
        self.classes.get(&letter).map(|(class, _)| *class)
    }

    /// Whether the worker should ask Windows about the letter again: never asked, or asked long ago.
    fn class_is_stale(&self, letter: char, now: Instant) -> bool {
        match self.classes.get(&letter) {
            None => true,
            Some((_, at)) => now.saturating_duration_since(*at) >= self.limits.class_for,
        }
    }

    fn set_class(&mut self, letter: char, class: DriveClass, now: Instant) {
        self.classes.insert(letter, (class, now));
    }

    fn forget_class(&mut self, letter: char) {
        self.classes.remove(&letter);
    }

    /// The scope of a key whose path is known (see `path_of_key`). A drive path is a place only if
    /// the class remembered for its letter says it may not answer; with none remembered it is not,
    /// yet: the worker asks Windows, the interface's thread never does. `hooked` (a development test
    /// word in the path) makes any place of the path one.
    fn scope_of(&self, key: &str, path: Option<&str>, hooked: bool) -> Scope {
        let Some(path) = path else { return Scope::Key(key.to_owned()) };
        let place = if hooked { places::place_of(path) } else { places::remote_place_with(path, |letter| self.class_of(letter)) };
        match place {
            Some(place) => Scope::Place(place),
            None => Scope::Key(key.to_owned()),
        }
    }

    // Standing -------------------------------------------------------------------------------------------

    /// The scope whose standing decides for a request: the scope itself if it has an entry, and for a
    /// place the key's own scope as a second choice (the key was slow before its path was known).
    fn entry_scope(&self, scope: &Scope, key: &str) -> Option<Scope> {
        if self.standing.contains_key(scope) {
            return Some(scope.clone());
        }
        if matches!(scope, Scope::Place(_)) {
            let own = Scope::Key(key.to_owned());
            if self.standing.contains_key(&own) {
                return Some(own);
            }
        }
        None
    }

    fn state_of(&self, scope: &Scope) -> Option<State> {
        self.standing.get(scope).map(|entry| entry.state)
    }

    /// Makes room for one more scope when the map is full: the one that is not stuck and has the
    /// oldest `until` goes, and its owed keys are told. False when every one is stuck.
    fn make_room(&mut self) -> bool {
        if self.standing.len() < self.limits.max_scopes {
            return true;
        }
        let oldest = self
            .standing
            .iter()
            .filter_map(|(scope, entry)| match entry.state {
                State::Stuck => None,
                State::Resting { until } | State::Patient { until } => Some((until, scope.clone())),
            })
            .min_by_key(|(until, _)| *until)
            .map(|(_, scope)| scope);
        match oldest {
            Some(scope) => {
                self.end_standing(&scope);
                true
            }
            None => false,
        }
    }

    /// Gives a scope this state and these strikes, making the entry if it has none. False when there
    /// was no room for one.
    fn set_entry(&mut self, scope: Scope, state: State, strikes: u32) -> bool {
        if let Some(entry) = self.standing.get_mut(&scope) {
            entry.state = state;
            entry.strikes = strikes;
            return true;
        }
        if !self.make_room() {
            return false;
        }
        self.standing.insert(scope, Standing { state, strikes, owed: Vec::new() });
        true
    }

    /// Notes that `key`, as asked, is owed a better answer by this scope. A full list does not take
    /// the new key: the oldest is never pushed out, which would tell it and have it asked and owed again.
    fn owe(&mut self, scope: &Scope, key: &str) {
        let most = self.limits.max_owed;
        let Some(entry) = self.standing.get_mut(scope) else {
            self.owed_lost += 1;
            return;
        };
        if entry.owed.iter().any(|owed| owed == key) {
            return;
        }
        if entry.owed.len() >= most {
            self.owed_lost += 1;
            return;
        }
        entry.owed.push(key.to_owned());
    }

    /// Puts one key on the list to be told, once.
    fn tell_one(&mut self, key: String) {
        if self.to_tell_set.insert(key.clone()) {
            self.to_tell.push(key);
        }
    }

    /// Tells every key a scope owes, and empties its list.
    fn tell_owed(&mut self, scope: &Scope) {
        let owed = self.standing.get_mut(scope).map(|entry| std::mem::take(&mut entry.owed)).unwrap_or_default();
        for key in owed {
            self.tell_one(key);
        }
    }

    /// Ends a scope's standing: the entry goes and the keys it owed are told.
    fn end_standing(&mut self, scope: &Scope) {
        self.tell_owed(scope);
        self.standing.remove(scope);
    }

    fn typed_rows(&self) -> usize {
        self.helpers.values().filter(|row| row.typed).count()
    }

    // A request that is not in the cache ------------------------------------------------------------------

    /// Rule 1: a scope that is stuck or resting is not asked. The answer is at once and it is not
    /// kept; the key is owed a better one.
    fn skip(&mut self, found: &Scope, key: &str, slot: &Slot) -> (Arc<Picture>, bool) {
        self.slow_skips += 1;
        self.owe(found, key);
        (self.stand_in_for(slot), false)
    }

    /// Whether a request that is not in the cache can be answered now without asking Windows, because
    /// its scope is stuck or resting. The interface's thread asks this: if it is not, the request
    /// queues for the worker, which decides again when its turn comes.
    fn early(&mut self, key: &str, slot: &Slot, scope: &Scope, now: Instant) -> Option<(Arc<Picture>, bool)> {
        let found = self.entry_scope(scope, key)?;
        let blocked = match self.state_of(&found)? {
            State::Stuck => true,
            State::Resting { until } => now < until,
            State::Patient { .. } => false,
        };
        blocked.then(|| self.skip(&found, key, slot))
    }

    /// The worker's decision for a request that is not in the cache. When it says to look, the row of
    /// the helper is already in the store: the check and the row are one hold of the lock.
    fn begin(&mut self, key: &str, slot: &Slot, scope: Scope, now: Instant) -> Decision {
        // The same icon may have been asked for twice before the first answer was ready.
        if let Some(picture) = self.get(slot, now) {
            let keep = !picture.stand_in;
            return Decision::Answer { picture, keep };
        }
        let typed = is_typed(key);
        let fresh_wait = if typed || matches!(scope, Scope::Place(_)) { self.limits.short_wait } else { self.limits.lookup };
        let (effective, wait) = match self.entry_scope(&scope, key) {
            None => (scope, fresh_wait),
            Some(found) => match self.state_of(&found) {
                Some(State::Stuck) => {
                    let (picture, keep) = self.skip(&found, key, slot);
                    return Decision::Answer { picture, keep };
                }
                Some(State::Resting { until }) if now < until => {
                    let (picture, keep) = self.skip(&found, key, slot);
                    return Decision::Answer { picture, keep };
                }
                // Past its rest: this request is the probe.
                Some(State::Resting { .. }) => (found, self.limits.short_wait),
                Some(State::Patient { until }) if now < until => (found, self.limits.lookup),
                // Patience is over: the entry goes and the request is treated as having none.
                Some(State::Patient { .. }) => {
                    self.standing.remove(&found);
                    (scope, fresh_wait)
                }
                None => (scope, fresh_wait),
            },
        };
        let place = matches!(effective, Scope::Place(_));
        let rows = self.helpers.len();
        let why = if rows >= self.limits.max_helpers {
            Some(Why::Total)
        } else if place && rows >= self.limits.place_helpers {
            Some(Why::Places)
        } else if typed && self.typed_rows() >= self.limits.type_helpers {
            Some(Why::Typed)
        } else {
            None
        };
        if let Some(why) = why {
            self.busy(key, why);
            return Decision::Answer { picture: self.stand_in_for(slot), keep: false };
        }
        let row = self.next_row;
        self.next_row += 1;
        self.helpers.insert(row, HelperRow { key: key.to_owned(), scope: effective, overran: false, typed });
        self.lookups += 1;
        Decision::Lookup { row, wait, place }
    }

    /// A request refused a helper: counted, and the key told once the check that refused it passes.
    fn busy(&mut self, key: &str, why: Why) {
        self.busy_skips += 1;
        self.line("icon: helpers are all waiting on Windows; a stand-in at once");
        if self.busy_owed.iter().any(|(owed, _)| owed == key) {
            return;
        }
        if self.busy_owed.len() >= self.limits.max_busy {
            self.owed_lost += 1;
            return;
        }
        self.busy_owed.push((key.to_owned(), why));
    }

    /// A helper could not be started: the row is gone with its guard, and this is a refusal for want
    /// of a helper like the others.
    fn no_thread(&mut self, key: &str) {
        self.lookups = self.lookups.saturating_sub(1);
        self.busy(key, Why::Total);
    }

    /// The worker's wait for a helper has run out. If the helper has not ended, its scope is stuck
    /// (one more strike), the key is owed, and true is answered; the answer given is a stand-in. If it
    /// has ended in the same instant its row is gone, nothing is marked, and false is answered.
    fn overran(&mut self, row: u64) -> bool {
        let Some(helper) = self.helpers.get_mut(&row) else { return false };
        if helper.overran {
            return true;
        }
        helper.overran = true;
        let (scope, key) = (helper.scope.clone(), helper.key.clone());
        self.overruns += 1;
        let strikes = self.standing.get(&scope).map_or(0, |entry| entry.strikes).saturating_add(1).min(MOST_STRIKES);
        if self.set_entry(scope.clone(), State::Stuck, strikes) {
            self.owe(&scope, &key);
        } else {
            self.owed_lost += 1;
        }
        true
    }

    /// The computer is on a network that it was not on before, so a place that did not answer may answer
    /// now. Every rest of a place ends here and is counted from the beginning again: the next sweep tells
    /// the keys it owes, and the first request for one of them is the probe. A place whose helper is
    /// still waiting is left alone: the helper finds out by itself. How many rests ended is answered.
    fn network_came(&mut self, now: Instant) -> usize {
        let mut ended = 0;
        for (scope, entry) in &mut self.standing {
            if let (Scope::Place(_), State::Resting { until }) = (scope, entry.state)
                && now < until
            {
                entry.state = State::Resting { until: now };
                entry.strikes = 0;
                ended += 1;
            }
        }
        ended
    }

    /// The end of a helper: ONE hold of the lock. Its picture is kept (a real one for good, a stand-in
    /// for a while), its row is taken out, and what it found is applied to its scope. `answers` is
    /// what the helper learned of its place when it found no picture on one.
    fn finish(&mut self, row: u64, slot: Slot, picture: Arc<Picture>, real: bool, answers: Option<bool>, now: Instant) {
        let keep_for = if real { None } else { Some(self.limits.retry_after) };
        self.put(slot, picture, now, keep_for);
        if let Some(helper) = self.helpers.remove(&row) {
            self.apply(helper, real, answers, now);
        }
        self.release_busy();
    }

    /// The row of a helper that is still there when its guard goes away: the thread ended without
    /// its hold (a panic, or it was never started). The row goes, and if the worker had stopped waiting
    /// for it the scope is let out of its stuck state as for a helper that found nothing.
    fn drop_row(&mut self, row: u64, now: Instant) {
        if let Some(helper) = self.helpers.remove(&row) {
            if helper.overran {
                self.apply(helper, false, None, now);
            }
        }
        self.release_busy();
    }

    /// What the end of a helper means for its scope.
    fn apply(&mut self, helper: HelperRow, real: bool, answers: Option<bool>, now: Instant) {
        let HelperRow { key, scope, overran, .. } = helper;
        let place = matches!(scope, Scope::Place(_));
        let dock = matches!(&scope, Scope::Key(own) if is_dock_key(own));
        let answered = answers == Some(true);
        let state = self.state_of(&scope);
        match (overran, real) {
            // A real picture in time: a probe that answered ends the rest. A patient entry stays.
            (false, true) => {
                if matches!(state, Some(State::Resting { .. })) {
                    self.end_rest(&scope, place);
                }
            }
            (false, false) => {
                let only_this_file = (!place && !dock) || (place && answered);
                if only_this_file {
                    // The place is there; only this file has no picture. The stand-in is kept as it is
                    // and the key is not owed anything.
                    if matches!(state, Some(State::Resting { .. })) {
                        self.end_rest(&scope, place);
                    }
                } else {
                    self.gone += 1;
                    let strikes = self.standing.get(&scope).map_or(0, |entry| entry.strikes).saturating_add(1).min(MOST_STRIKES);
                    if dock && strikes >= DOCK_TRIES {
                        // Tried three times in all: this one is final, as for a file with no picture.
                        self.end_standing(&scope);
                    } else {
                        let until = now + rest(&self.limits, strikes);
                        if self.set_entry(scope.clone(), State::Resting { until }, strikes) {
                            self.owe(&scope, &key);
                        } else {
                            self.owed_lost += 1;
                        }
                        if place {
                            self.line("icon: a place is not there; its keys get stand-ins for a while");
                        }
                    }
                }
            }
            // The worker had stopped waiting, and the lookup found a real picture after all: the place
            // is slow and not dead. Everything it owed, and this key, can be asked for again.
            (true, true) => {
                if self.standing.contains_key(&scope) {
                    let until = now + self.limits.patient_for;
                    self.set_entry(scope.clone(), State::Patient { until }, 0);
                    self.tell_owed(&scope);
                    self.tell_one(key);
                    if place {
                        self.line("icon: a place answers again");
                    }
                }
            }
            (true, false) => {
                if let Some(entry) = self.standing.get(&scope) {
                    let strikes = entry.strikes;
                    if place && answered {
                        // A file with no picture on a place that is merely slow to wake must not rest
                        // the whole place.
                        self.end_rest(&scope, place);
                    } else {
                        let until = now + rest(&self.limits, strikes);
                        self.set_entry(scope, State::Resting { until }, strikes);
                    }
                }
            }
        }
    }

    /// A resting scope has answered (or its place is there and only a file is missing): the rest is
    /// over and the keys it owed are told.
    fn end_rest(&mut self, scope: &Scope, place: bool) {
        self.end_standing(scope);
        if place {
            self.line("icon: a place answers again");
        }
    }

    /// Every key refused a helper whose check would now pass is told and taken off the list; the
    /// others stay.
    fn release_busy(&mut self) {
        if self.busy_owed.is_empty() {
            return;
        }
        let rows = self.helpers.len();
        let typed = self.typed_rows();
        let limits = self.limits;
        let mut kept = Vec::new();
        for (key, why) in std::mem::take(&mut self.busy_owed) {
            let passes = match why {
                Why::Total => rows < limits.max_helpers,
                Why::Places => rows < limits.place_helpers,
                Why::Typed => typed < limits.type_helpers,
            };
            if passes {
                self.tell_one(key);
            } else {
                kept.push((key, why));
            }
        }
        self.busy_owed = kept;
    }

    /// What is due: a resting scope whose time is up tells the keys it owes, once, and stays (the next
    /// request for it is the probe); a resting scope with nothing owed that is a whole cap past its time
    /// goes, and so does a patient one past its time. Keys refused a helper are released if they can be.
    fn sweep(&mut self, now: Instant) {
        self.sweep_stale_if_due(now);
        let cap = self.limits.rest_cap;
        let mut told = Vec::new();
        self.standing.retain(|_, entry| match entry.state {
            State::Stuck => true,
            State::Resting { until } => {
                if now < until {
                    true
                } else if !entry.owed.is_empty() {
                    told.append(&mut entry.owed);
                    true
                } else {
                    until.checked_add(cap).is_none_or(|end| now < end)
                }
            }
            State::Patient { until } => now < until,
        });
        for key in told {
            self.tell_one(key);
        }
        self.release_busy();
    }

    /// The keys to tell the pages about now, if there are any and the gap since the last telling has
    /// passed. All of them: the caller cuts them into events.
    fn take_tell(&mut self, now: Instant) -> Option<Vec<String>> {
        if self.to_tell.is_empty() {
            return None;
        }
        if self.last_tell.is_some_and(|at| now.saturating_duration_since(at) < self.limits.tell_gap) {
            return None;
        }
        self.last_tell = Some(now);
        self.to_tell_set.clear();
        let keys = std::mem::take(&mut self.to_tell);
        self.told += keys.len() as u64;
        Some(keys)
    }

    /// How long the worker may sleep: until the nearest rest that has keys owed ends, or the gap
    /// since the last telling is over when keys are waiting, and never more than `sweep_every`.
    fn next_wake(&self, now: Instant) -> Duration {
        let mut wait = self.limits.sweep_every;
        for entry in self.standing.values() {
            if let State::Resting { until } = entry.state
                && !entry.owed.is_empty()
            {
                wait = wait.min(until.saturating_duration_since(now));
            }
        }
        if !self.to_tell.is_empty() {
            let due = self.last_tell.map_or(now, |at| at + self.limits.tell_gap);
            wait = wait.min(due.saturating_duration_since(now));
        }
        wait.max(Duration::from_millis(1))
    }

    /// Whether the worker should look at the store now that a helper has ended: something is waiting to
    /// be told, or a rest has keys owed and its end is a time the worker must wake for.
    fn wants_wake(&self) -> bool {
        !self.to_tell.is_empty() || self.standing.values().any(|entry| matches!(entry.state, State::Resting { .. }) && !entry.owed.is_empty())
    }

    fn stats(&self) -> Stats {
        let (mut stuck, mut resting, mut patient) = (0, 0, 0);
        for entry in self.standing.values() {
            match entry.state {
                State::Stuck => stuck += 1,
                State::Resting { .. } => resting += 1,
                State::Patient { .. } => patient += 1,
            }
        }
        Stats {
            cached: self.map.len(),
            bytes: self.bytes,
            helpers: self.helpers.len(),
            lookups: self.lookups,
            overruns: self.overruns,
            slow_skips: self.slow_skips,
            busy_skips: self.busy_skips,
            overdue: self.helpers.values().filter(|row| row.overran).count(),
            scopes: self.standing.len(),
            stuck,
            resting,
            patient,
            owed: self.standing.values().map(|entry| entry.owed.len()).sum(),
            told: self.told,
            gone: self.gone,
            owed_lost: self.owed_lost,
        }
    }
}

/// Our own drawing for the App Grid: on the ground of our mark, eight rounded squares around the mark's arched window.
const GRID_SVG: &str = concat!(
    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">"##,
    r##"<defs><linearGradient id="t" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#5aa2ff"/><stop offset="1" stop-color="#2a5fe6"/></linearGradient></defs>"##,
    r##"<rect x="4" y="4" width="56" height="56" rx="14" fill="url(#t)"/>"##,
    r##"<g fill="#ffffff" fill-opacity="0.78">"##,
    r##"<rect x="14" y="14" width="10" height="10" rx="3"/><rect x="27" y="14" width="10" height="10" rx="3"/><rect x="40" y="14" width="10" height="10" rx="3"/>"##,
    r##"<rect x="14" y="27" width="10" height="10" rx="3"/><rect x="40" y="27" width="10" height="10" rx="3"/>"##,
    r##"<rect x="14" y="40" width="10" height="10" rx="3"/><rect x="27" y="40" width="10" height="10" rx="3"/><rect x="40" y="40" width="10" height="10" rx="3"/>"##,
    r##"</g><path fill="#ffffff" d="M27 36.7V31.3a5 5 0 0 1 10 0V36.7a1 1 0 0 1-1 1H28a1 1 0 0 1-1-1z"/></svg>"##
);

/// Shown when Windows has no icon for something: a plain tile.
const PLACEHOLDER_SVG: &str = concat!(
    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">"##,
    r##"<defs><linearGradient id="t" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#c9d1df"/><stop offset="1" stop-color="#8d98ad"/></linearGradient></defs>"##,
    r##"<rect x="6" y="6" width="52" height="52" rx="13" fill="url(#t)"/>"##,
    r##"<rect x="18" y="22" width="28" height="4" rx="2" fill="#fff" opacity=".85"/><rect x="18" y="30" width="28" height="4" rx="2" fill="#fff" opacity=".6"/><rect x="18" y="38" width="18" height="4" rx="2" fill="#fff" opacity=".6"/>"##,
    r##"</svg>"##
);

/// Shown for a folder in the dock that Windows gives no picture of, because it has gone or its place does not answer: a plain one.
const FOLDER_SVG: &str = concat!(
    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">"##,
    r##"<defs><linearGradient id="t" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#c3cddf"/><stop offset="1" stop-color="#8794ad"/></linearGradient></defs>"##,
    r##"<path d="M6 19a6 6 0 0 1 6-6h12.4a6 6 0 0 1 4.3 1.8l4.1 4.2H52a6 6 0 0 1 6 6v8H6z" fill="#75829c"/>"##,
    r##"<rect x="6" y="23" width="52" height="30" rx="6" fill="url(#t)"/>"##,
    r##"</svg>"##
);

fn svg(text: &'static str, stand_in: bool) -> Picture {
    Picture { bytes: text.as_bytes().to_vec(), mime: "image/svg+xml", stand_in }
}

fn png(bytes: Vec<u8>) -> Picture {
    Picture { bytes, mime: "image/png", stand_in: false }
}

/// What a request for a key the shell does not know is answered with. Not kept: it is made fresh
/// and never put in the cache that real pictures go to.
pub fn placeholder() -> Picture {
    svg(PLACEHOLDER_SVG, true)
}

/// The stand-in as a shared picture, made once.
fn stand_in() -> Arc<Picture> {
    static STAND_IN: OnceLock<Arc<Picture>> = OnceLock::new();
    STAND_IN.get_or_init(|| Arc::new(placeholder())).clone()
}

/// The stand-in for this key: a folder that is kept in the dock still looks like one.
fn stand_in_of(key: &str) -> Arc<Picture> {
    static A_FOLDER: OnceLock<Arc<Picture>> = OnceLock::new();
    if folders::is_id(key) { A_FOLDER.get_or_init(|| Arc::new(svg(FOLDER_SVG, true))).clone() } else { stand_in() }
}

/// Our drawing for the App Grid. Made once: it needs nothing from Windows and never changes.
fn grid_drawing() -> Arc<Picture> {
    static GRID: OnceLock<Arc<Picture>> = OnceLock::new();
    GRID.get_or_init(|| Arc::new(svg(GRID_SVG, false))).clone()
}

fn explorer() -> String {
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r"{windows}\explorer.exe")
}

/// Asks the shell for an icon, drawn as `look` says where the key is an app. Slow, and for a program on a share that does not
/// answer, very slow: only ever called from a helper thread with COM set up.
fn make(key: &str, size: u32, look: AppIcons, known: &Mutex<HashMap<String, AppMeta>>) -> Found {
    let found = match key {
        ICON_GRID => return Found { picture: svg(GRID_SVG, false), real: true },
        ICON_FILES => icons::app_icon(None, Some(&explorer()), size),
        ICON_DOWNLOADS => icons::item_icon("shell:Downloads", size).ok(),
        ICON_BIN | ICON_BIN_FULL => icons::item_icon("shell:RecycleBinFolder", size).ok(),
        FOLDER => icons::type_icon_png(None, size),
        typed if typed.starts_with(EXT_PREFIX) => icons::type_icon_png(Some(ext_of(typed)), size),
        id => {
            let meta = lock(known).get(id).cloned();
            match meta {
                Some(meta) => icons::app_icon_as(meta.aumid.as_deref(), meta.exe.as_deref(), size, look),
                // Not met yet: an id is a program path or an app identifier, so try it as both.
                None if id.contains('\\') => icons::app_icon_as(None, Some(id), size, look),
                None => icons::app_icon_as(Some(id), None, size, look),
            }
        }
    };
    match found {
        Some(bytes) => Found { picture: png(bytes), real: true },
        None if folders::is_id(key) => Found { picture: svg(FOLDER_SVG, true), real: false },
        None => Found { picture: placeholder(), real: false },
    }
}

// Test hooks: development builds only --------------------------------------------------------------------

/// Development builds only. A key that holds one of these words, or whose path does, never reaches
/// Windows, with or without `WOWOS_ICON_STALL`: nothing asks the network for the made-up servers a test
/// pins. `wowos-stall`: after the stall, no picture and the place does not answer. `wowos-late`: after
/// the stall, a real picture. `wowos-gone`: no stall at all, no picture, the place does not answer.
#[cfg(debug_assertions)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hook {
    Stall,
    Late,
    Gone,
}

#[cfg(debug_assertions)]
fn hook_word(text: &str) -> Option<Hook> {
    if text.contains("wowos-stall") {
        Some(Hook::Stall)
    } else if text.contains("wowos-late") {
        Some(Hook::Late)
    } else if text.contains("wowos-gone") {
        Some(Hook::Gone)
    } else {
        None
    }
}

#[cfg(debug_assertions)]
fn hook_of(key: &str, path: Option<&str>) -> Option<Hook> {
    hook_word(key).or_else(|| path.and_then(hook_word))
}

/// How long a hooked lookup stalls first: `WOWOS_ICON_STALL` seconds, none when it is not set or not a number.
#[cfg(debug_assertions)]
fn stall_seconds(spec: Option<&str>) -> u64 {
    spec.and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0)
}

/// A hooked key's lookup: Windows is not asked.
#[cfg(debug_assertions)]
fn hooked_lookup(hook: Hook) -> Found {
    if hook != Hook::Gone {
        thread::sleep(Duration::from_secs(stall_seconds(std::env::var("WOWOS_ICON_STALL").ok().as_deref())));
    }
    match hook {
        Hook::Late => Found { picture: png(tiny_png(16, [0x3b, 0x82, 0xf6, 0xff])), real: true },
        Hook::Stall | Hook::Gone => Found { picture: placeholder(), real: false },
    }
}

/// A square PNG of one colour, made in code: a signature, a header, one data chunk of stored
/// (uncompressed) blocks, and the end. Needs nothing from Windows.
#[cfg(debug_assertions)]
fn tiny_png(side: u32, rgba: [u8; 4]) -> Vec<u8> {
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }
    fn adler32(bytes: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for byte in bytes {
            a = (a + u32::from(*byte)) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    }
    let mut raw = Vec::new();
    for _ in 0..side {
        raw.push(0u8);
        for _ in 0..side {
            raw.extend_from_slice(&rgba);
        }
    }
    let mut zlib = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65535).peekable();
    while let Some(block) = blocks.next() {
        zlib.push(u8::from(blocks.peek().is_none()));
        zlib.extend_from_slice(&(block.len() as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut header = Vec::new();
    header.extend_from_slice(&side.to_be_bytes());
    header.extend_from_slice(&side.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    png
}

/// Whether the key or its path holds a test word (a development build; never in a release build).
#[cfg(debug_assertions)]
fn hooked(key: &str, path: Option<&str>) -> bool {
    hook_of(key, path).is_some()
}

#[cfg(not(debug_assertions))]
fn hooked(_key: &str, _path: Option<&str>) -> bool {
    false
}

/// Whether the path itself holds a test word: the scope is then its place, whatever the class of a drive.
#[cfg(debug_assertions)]
fn hooked_path(path: Option<&str>) -> bool {
    path.and_then(hook_word).is_some()
}

#[cfg(not(debug_assertions))]
fn hooked_path(_path: Option<&str>) -> bool {
    false
}

/// Whether some text holds a test word (a development build): used to keep a pinned test path from
/// being read for its name.
#[cfg(debug_assertions)]
pub fn hooked_text(text: &str) -> bool {
    hook_word(text).is_some()
}

#[cfg(not(debug_assertions))]
pub fn hooked_text(_text: &str) -> bool {
    false
}

/// The real lookup of a key, with the test words answered first in a development build.
fn lookup_key(key: &str, size: u32, look: AppIcons, known: &Mutex<HashMap<String, AppMeta>>, path_of: &PathOf) -> Found {
    #[cfg(debug_assertions)]
    if let Some(hook) = hook_of(key, path_of(key).as_deref()) {
        return hooked_lookup(hook);
    }
    #[cfg(not(debug_assertions))]
    let _ = path_of;
    make(key, size, look, known)
}

/// The real question whether a place answers, with the test words answered first in a development build.
fn ask_place(path: &str) -> bool {
    #[cfg(debug_assertions)]
    if let Some(hook) = hook_word(path) {
        return !matches!(hook, Hook::Stall | Hook::Gone);
    }
    places::answers(path)
}

/// What the report says about the icons.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    /// Pictures kept, and what they weigh.
    pub cached: usize,
    pub bytes: usize,
    /// Helper threads alive now (a row each): lookups in progress, and ones left waiting on Windows.
    pub helpers: usize,
    /// Helpers started, lookups that overran the limit, and requests answered with a stand-in at once
    /// because their scope was stuck or resting, or because the helpers allowed were all busy.
    pub lookups: u64,
    pub overruns: u64,
    pub slow_skips: u64,
    pub busy_skips: u64,
    /// Helpers the worker has stopped waiting for and that are still alive.
    pub overdue: usize,
    /// Scopes remembered, and how many are stuck, resting and patient.
    pub scopes: usize,
    pub stuck: usize,
    pub resting: usize,
    pub patient: usize,
    /// Keys owed a better answer by a scope, keys told to the pages so far, lookups that found their
    /// place not there at once, and keys that could not be owed for want of room.
    pub owed: usize,
    pub told: u64,
    pub gone: u64,
    pub owed_lost: u64,
}

struct Inner {
    store: Mutex<Store>,
    lookup: Lookup,
    path_of: PathOf,
    answers: Answers,
    drive_class: ClassOf,
    announce: Announce,
}

/// Holds a helper's row in the store for as long as the helper lives, whatever way it ends. The helper
/// itself ends its row in the one hold that also keeps its picture; this takes out a row that is still
/// there when the thread goes without that hold, or was never started.
struct RowGuard {
    inner: Arc<Inner>,
    row: u64,
    wake: Sender<Item>,
    done: bool,
}

impl Drop for RowGuard {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        let wake = self.inner.with_store(|store| {
            store.drop_row(self.row, Instant::now());
            store.wants_wake()
        });
        if wake {
            let _ = self.wake.send(Item::Wake);
        }
    }
}

pub struct Icons {
    inner: Arc<Inner>,
    jobs: Mutex<Sender<Item>>,
    /// The worker, so that a test can wait for it to end. Nothing in the program ever joins it.
    #[cfg(test)]
    worker: Mutex<Option<thread::JoinHandle<()>>>,
}

impl Inner {
    /// Runs `f` on the store under its lock, and writes the log lines it made after the lock is let go.
    fn with_store<T>(&self, f: impl FnOnce(&mut Store) -> T) -> T {
        let (out, lines) = {
            let mut store = lock(&self.store);
            let out = f(&mut store);
            (out, store.take_lines())
        };
        for line in lines {
            log::debug!("{line}");
        }
        out
    }

    /// One turn of the worker before it waits: what is due is looked at, the pages are told if there
    /// is something to tell and the gap has passed, and how long the worker may sleep is answered.
    fn turn(&self, now: Instant) -> Duration {
        let (batch, wait) = self.with_store(|store| {
            store.sweep(now);
            (store.take_tell(now), store.next_wake(now))
        });
        if let Some(keys) = batch {
            log::debug!("icon: {} key(s) told to the pages", keys.len());
            for event in keys.chunks(MOST_KEYS_IN_AN_EVENT) {
                (self.announce)(event.to_vec());
            }
        }
        wait
    }

    /// Asks Windows how a drive letter is classed, if it is not known or is too old, and remembers it.
    /// Only the worker does this: it is a call to Windows, so it is made with no lock held.
    fn ask_class(&self, letter: char) {
        if !self.with_store(|store| store.class_is_stale(letter, Instant::now())) {
            return;
        }
        let began = Instant::now();
        let class = (self.drive_class)(letter);
        let took = began.elapsed();
        if took > Duration::from_millis(100) {
            log::debug!("icon: asking for the type of a drive took {} ms", took.as_millis());
        }
        self.with_store(|store| store.set_class(letter, class, Instant::now()));
    }

    fn serve(self: &Arc<Self>, ask: Ask) {
        let Ask { key, size, look, respond, wake } = ask;
        let (picture, keep) = self.answer(&key, size, look, wake);
        respond(picture, keep);
    }

    /// The answer to one queued request, waiting for Windows no longer than the rules say.
    fn answer(self: &Arc<Self>, key: &str, size: u32, look: AppIcons, wake: Sender<Item>) -> (Arc<Picture>, bool) {
        let slot: Slot = (cache_key(key), size, look);
        let path = (self.path_of)(key);
        let is_hooked = hooked(key, path.as_deref());
        let hook_path = hooked_path(path.as_deref());
        // The class of a drive letter is asked here, before the decision, and with no lock held.
        let letter = if is_hooked { None } else { path.as_deref().and_then(places::place_of).as_deref().and_then(places::drive_letter) };
        if let Some(letter) = letter {
            self.ask_class(letter);
        }
        let now = Instant::now();
        let decision = self.with_store(|store| {
            let scope = store.scope_of(key, path.as_deref(), hook_path);
            store.begin(key, &slot, scope, now)
        });
        let (row, wait, place) = match decision {
            Decision::Answer { picture, keep } => return (picture, keep),
            Decision::Lookup { row, wait, place } => (row, wait, place),
        };
        let (tx, rx) = mpsc::channel();
        let guard = RowGuard { inner: self.clone(), row, wake, done: false };
        let (this, owned_key, owned_path, owned_slot) = (self.clone(), key.to_owned(), path.clone(), slot.clone());
        let started = thread::Builder::new()
            .name("wowos-icon-lookup".into())
            .spawn(move || run_helper(this, guard, owned_key, owned_path, owned_slot, place, tx));
        if started.is_err() {
            // No thread to be had. The closure, and with it the guard, is gone and took the row out.
            log::warn!("icon: no thread for a lookup; a stand-in");
            let picture = self.with_store(|store| {
                store.no_thread(key);
                store.stand_in_for(&slot)
            });
            return (picture, false);
        }
        match rx.recv_timeout(wait) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => {
                // Gave up waiting. The helper is left to finish, if it ever does.
                let local_letter = if place { None } else { letter };
                let outcome = self.with_store(|store| {
                    if store.overran(row) {
                        if let Some(letter) = local_letter {
                            // A drive Windows called local that does not answer: it is asked about again.
                            store.forget_class(letter);
                        }
                        Err(store.stand_in_for(&slot))
                    } else {
                        Ok(store.get(&slot, Instant::now()))
                    }
                });
                match outcome {
                    Err(picture) => {
                        if place {
                            log::debug!("icon: a place did not answer in time; its keys get stand-ins for a while");
                        } else {
                            log::debug!("icon: a lookup took more than {} s; a stand-in, and the key is left alone for a while", wait.as_secs_f64());
                        }
                        (picture, false)
                    }
                    // The helper ended in the same instant: what it found is the answer, and nothing is marked.
                    Ok(cached) => rx
                        .try_recv()
                        .ok()
                        .or_else(|| cached.map(|picture| (picture.clone(), !picture.stand_in)))
                        .unwrap_or_else(|| (stand_in_of(key), false)),
                }
            }
            Err(RecvTimeoutError::Disconnected) => (stand_in_of(key), false),
        }
    }
}

/// The helper thread: the lookup, then, when it gave no real picture on a place that may not answer,
/// the one question whether the place answers; then ONE hold of the store's lock in which its picture
/// is kept, its row taken out and its scope moved on. Everything that waits is done before it.
fn run_helper(
    inner: Arc<Inner>,
    mut guard: RowGuard,
    key: String,
    path: Option<String>,
    slot: Slot,
    place: bool,
    tx: Sender<(Arc<Picture>, bool)>,
) {
    let _com = ComGuard::apartment();
    let found = (inner.lookup)(&key, slot.1, slot.2);
    // The row stays while the question is asked, so that a scope the worker has stopped waiting for
    // stays stuck until this is over.
    let answers = (!found.real && place).then(|| path.as_deref().is_none_or(|path| (inner.answers)(path)));
    let picture = Arc::new(found.picture);
    let row = guard.row;
    let wake = inner.with_store(|store| {
        store.finish(row, slot, picture.clone(), found.real, answers, Instant::now());
        store.wants_wake()
    });
    guard.done = true;
    // The row is out of the store before the worker hears of it, so that the next lookup it starts
    // does not see this one still alive.
    let _ = tx.send((picture, found.real));
    if wake {
        let _ = guard.wake.send(Item::Wake);
    }
}

/// The worker: takes requests in turn, and between them does what is due. Ends only when the queue is
/// disconnected, that is when no `Icons` and no helper is left to send to it.
fn work(inner: Arc<Inner>, queue: Receiver<Item>) {
    loop {
        let wait = inner.turn(Instant::now());
        match queue.recv_timeout(wait) {
            Ok(Item::Ask(ask)) => inner.serve(ask),
            Ok(Item::Wake) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

impl Icons {
    /// Starts the icon server. `known` is every app met; `targets` maps an installed app's identifier to
    /// the program its shortcut points at; `announce` tells the pages which keys can be asked for again.
    pub fn start(known: Arc<Mutex<HashMap<String, AppMeta>>>, targets: Arc<Mutex<HashMap<String, String>>>, announce: Announce) -> Icons {
        let path_of: PathOf = {
            let known = known.clone();
            Arc::new(move |key| path_of_key(key, &known, &targets))
        };
        let lookup: Lookup = {
            let path_of = path_of.clone();
            Arc::new(move |key, size, look| lookup_key(key, size, look, &known, &path_of))
        };
        let answers: Answers = Arc::new(|path| ask_place(path));
        let drive_class: ClassOf = Arc::new(places::drive_class);
        Icons::with(LIMITS, Seams { lookup, path_of, answers, drive_class, announce })
    }

    fn with(limits: Limits, seams: Seams) -> Icons {
        let Seams { lookup, path_of, answers, drive_class, announce } = seams;
        let inner = Arc::new(Inner { store: Mutex::new(Store::new(limits)), lookup, path_of, answers, drive_class, announce });
        let (jobs, queue) = mpsc::channel::<Item>();
        let worker = inner.clone();
        // No COM here: the lookups that need it run on helpers, which set it up for themselves.
        let _handle = thread::Builder::new().name("wowos-icons".into()).spawn(move || work(worker, queue));
        Icons {
            inner,
            jobs: Mutex::new(jobs),
            #[cfg(test)]
            worker: Mutex::new(_handle.ok()),
        }
    }

    /// Answers with the icon for `key` at about `size` pixels, in the look asked for if `key` is an app, straight away if it is already known or
    /// if its scope is one that was slow lately (then with a stand-in, or a picture of another size)
    /// or needs nothing from Windows; otherwise the request queues. `respond` is told whether the page
    /// may keep the picture. Never asks Windows and never waits for it: this is called on the interface's
    /// thread.
    pub fn get(&self, key: &str, size: u32, look: AppIcons, respond: impl FnOnce(Arc<Picture>, bool) + Send + 'static) {
        if key == ICON_GRID {
            return respond(grid_drawing(), true);
        }
        let (size, look) = (bucket(size), look_of(key, look));
        let slot: Slot = (cache_key(key), size, look);
        let now = Instant::now();
        let cached = self.inner.with_store(|store| store.get(&slot, now));
        if let Some(picture) = cached {
            let keep = !picture.stand_in;
            return respond(picture, keep);
        }
        // What the key's lookup may read, and so which scope it is in, is worked out here without
        // asking Windows, so that a scope that is known to be slow is answered without queueing.
        let path = (self.inner.path_of)(key);
        let hook_path = hooked_path(path.as_deref());
        let early = self.inner.with_store(|store| {
            let scope = store.scope_of(key, path.as_deref(), hook_path);
            store.early(key, &slot, &scope, now)
        });
        match early {
            Some((picture, keep)) => respond(picture, keep),
            None => {
                let queue = lock(&self.jobs).clone();
                let ask = Ask { key: key.to_owned(), size, look, respond: Box::new(respond), wake: queue.clone() };
                if let Err(mpsc::SendError(Item::Ask(ask))) = queue.send(Item::Ask(ask)) {
                    // The worker is gone: a page waits for no answer that will not come.
                    (ask.respond)(stand_in_of(&ask.key), false);
                }
            }
        }
    }

    /// Lets go of the pictures and the marks of process ids that `live` no longer lists.
    pub fn forget_pids(&self, live: impl Fn(&str) -> bool) {
        let gone = self.inner.with_store(|store| store.forget_pids(live));
        if gone > 0 {
            log::debug!("icon: {gone} pictures of ended processes let go");
        }
    }

    /// The computer is on a network that it was not on before: places that were given up can be asked
    /// again now and not only at the end of their rest, which can be half an hour away.
    pub fn network_came(&self) {
        let ended = self.inner.with_store(|store| store.network_came(Instant::now()));
        if ended > 0 {
            log::debug!("icon: the network came back; {ended} place(s) can be asked again");
            // The worker looks at what is due, and tells the pages.
            let _ = lock(&self.jobs).send(Item::Wake);
        }
    }

    pub fn stats(&self) -> Stats {
        lock(&self.inner.store).stats()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    // Small helpers ------------------------------------------------------------------------------------------

    fn real(bytes: usize) -> Arc<Picture> {
        Arc::new(Picture { bytes: vec![7; bytes], mime: "image/png", stand_in: false })
    }

    fn slot(key: &str, size: u32) -> Slot {
        (key.to_owned(), size, AppIcons::Plain)
    }

    fn at(t0: Instant, secs: u64) -> Instant {
        t0 + Duration::from_secs(secs)
    }

    fn place(name: &str) -> Scope {
        Scope::Place(name.to_owned())
    }

    fn alone(key: &str) -> Scope {
        Scope::Key(key.to_owned())
    }

    /// The request of `key` at 64 pixels, as the worker decides it.
    fn begin(store: &mut Store, key: &str, scope: Scope, now: Instant) -> Decision {
        store.begin(key, &slot(&cache_key(key), 64), scope, now)
    }

    /// The helper `begin` started: its row, how long it is waited for, and whether it is on a place.
    fn started(decision: Decision) -> (u64, Duration, bool) {
        match decision {
            Decision::Lookup { row, wait, place } => (row, wait, place),
            Decision::Answer { .. } => panic!("a helper was expected"),
        }
    }

    fn answered(decision: Decision) -> (Arc<Picture>, bool) {
        match decision {
            Decision::Answer { picture, keep } => (picture, keep),
            Decision::Lookup { .. } => panic!("an answer at once was expected"),
        }
    }

    /// A helper ends with no picture. `answers` is what it learned about its place.
    fn ends_with_nothing(store: &mut Store, row: u64, key: &str, answers: Option<bool>, now: Instant) {
        store.finish(row, slot(&cache_key(key), 64), stand_in(), false, answers, now);
    }

    fn ends_with_picture(store: &mut Store, row: u64, key: &str, now: Instant) {
        store.finish(row, slot(&cache_key(key), 64), real(10), true, None, now);
    }

    fn owed_by(store: &Store, scope: &Scope) -> Vec<String> {
        store.standing.get(scope).map(|entry| entry.owed.clone()).unwrap_or_default()
    }

    // Keys, sizes, drawings ----------------------------------------------------------------------------------

    #[test]
    fn sizes_round_up_to_a_few_buckets() {
        assert_eq!([bucket(1), bucket(32), bucket(33), bucket(102), bucket(200), bucket(999)], [32, 32, 48, 128, 256, 256]);
    }

    #[test]
    fn the_docks_own_pictures_and_the_kinds_of_file_are_special_keys() {
        for key in [ICON_GRID, ICON_FILES, ICON_DOWNLOADS, ICON_BIN, ICON_BIN_FULL, "folder", "ext:txt", "ext:", "ext:tar.gz", "ext:WEIRD!"] {
            assert!(is_special(key), "{key}");
        }
        for key in ["", "grid", "files", "bin", ":", ":other", "Folder", "ext", "xext:txt", r"C:\Windows\explorer.exe", r"\server\share.exe", "Some.App.Id"] {
            assert!(!is_special(key), "{key:?}");
        }
    }

    #[test]
    fn only_the_dock_keys_that_windows_makes_are_tried_again() {
        for key in [ICON_FILES, ICON_DOWNLOADS, ICON_BIN, ICON_BIN_FULL] {
            assert!(is_dock_key(key), "{key}");
        }
        for key in [ICON_GRID, "folder", "ext:txt", "Some.App.Id", ""] {
            assert!(!is_dock_key(key), "{key:?}");
        }
        assert!(is_typed("folder") && is_typed("ext:txt") && is_typed("ext:") && !is_typed("folders") && !is_typed(ICON_FILES));
    }

    #[test]
    fn an_odd_ext_key_is_kept_as_ext_and_a_good_one_as_it_is() {
        let twenty = format!("ext:{}", "a".repeat(20));
        let twenty_one = format!("ext:{}", "a".repeat(21));
        for (key, kept) in [
            ("ext:txt", "ext:txt"),
            ("ext:tar-gz", "ext:tar-gz"),
            ("ext:c++", "ext:c++"),
            ("ext:7z", "ext:7z"),
            ("ext:", "ext:"),
            (twenty.as_str(), twenty.as_str()),
            (twenty_one.as_str(), "ext:"),
            ("ext:TXT", "ext:"),
            ("ext:a.b", "ext:"),
            ("ext:../../x", "ext:"),
            (r"ext:a\b", "ext:"),
            ("ext:日本", "ext:"),
            ("ext:a b", "ext:"),
            ("folder", "folder"),
            ("Some.App", "Some.App"),
        ] {
            assert_eq!(cache_key(key), kept, "{key:?}");
        }
    }

    #[test]
    fn the_stand_in_is_our_own_drawing_and_says_so() {
        let picture = placeholder();
        assert_eq!(picture.mime, "image/svg+xml");
        assert_eq!(picture.bytes, PLACEHOLDER_SVG.as_bytes());
        assert!(picture.stand_in, "the page is told not to keep it");
        assert!(stand_in().stand_in);
        let folder = stand_in_of("folder:61c440683e7a23dc");
        assert!(folder.stand_in && String::from_utf8_lossy(&folder.bytes).starts_with("<svg"));
        assert!(!Arc::ptr_eq(&folder, &stand_in()) && Arc::ptr_eq(&stand_in_of("a"), &stand_in()));
        // The grid's drawing is a real picture: it is ours and it is right.
        assert!(!grid_drawing().stand_in);
        assert_eq!(png(vec![1, 2, 3]).mime, "image/png");
        assert!(!png(vec![1, 2, 3]).stand_in);
    }

    #[test]
    fn our_drawings_are_well_formed() {
        for text in [GRID_SVG, PLACEHOLDER_SVG] {
            assert!(text.starts_with("<svg ") && text.ends_with("</svg>"));
            let shapes = text.matches("<rect").count() + text.matches("<path").count();
            assert_eq!(shapes, text.matches("/>").count() - text.matches("<stop").count());
        }
        // The App Grid's picture is our own: the blue of our mark (`tools/make-icon.py`) and white, and no row of colours, which another maker has.
        let colours: Vec<&str> = GRID_SVG.match_indices("=\"#").map(|(at, _)| &GRID_SVG[at + 2..at + 9]).collect();
        assert_eq!(colours, ["#5aa2ff", "#2a5fe6", "#ffffff", "#ffffff"]);
    }

    #[test]
    fn what_a_lookup_may_read_is_worked_out_without_asking_windows() {
        let meta = |exe: Option<&str>| AppMeta { id: String::new(), name: String::new(), aumid: None, exe: exe.map(str::to_owned), elevated: false };
        let known = Mutex::new(HashMap::from([
            ("Met.App".to_owned(), meta(Some(r"\\nas\apps\Met.exe"))),
            ("Both.App".to_owned(), meta(Some(r"D:\Own\Both.exe"))),
            ("NoExe.App".to_owned(), meta(None)),
        ]));
        let targets = Mutex::new(HashMap::from([
            ("Listed.App".to_owned(), r"D:\Tools\Listed.exe".to_owned()),
            ("Both.App".to_owned(), r"D:\Other\Both.exe".to_owned()),
            ("NoExe.App".to_owned(), r"E:\Tools\NoExe.exe".to_owned()),
        ]));
        let of = |key: &str| path_of_key(key, &known, &targets);
        assert_eq!(of("Met.App").as_deref(), Some(r"\\nas\apps\Met.exe"));
        assert_eq!(of("Both.App").as_deref(), Some(r"D:\Own\Both.exe"), "the program the app was met with comes first");
        assert_eq!(of("Listed.App").as_deref(), Some(r"D:\Tools\Listed.exe"));
        assert_eq!(of("NoExe.App").as_deref(), Some(r"E:\Tools\NoExe.exe"));
        assert_eq!(of(r"\\nas\apps\x.exe").as_deref(), Some(r"\\nas\apps\x.exe"));
        assert_eq!(of("C:/Tools/a.exe").as_deref(), Some("C:/Tools/a.exe"));
        for key in ["folder", "ext:txt", r"ext:a\b", ICON_FILES, ICON_GRID, ICON_BIN, "Bare.Id", "", "pid:7"] {
            assert_eq!(of(key), None, "{key:?}");
        }
    }

    // The cache, with the clock given ------------------------------------------------------------------------

    fn store_with_ceiling(ceiling: usize) -> Store {
        Store::new(Limits { ceiling, ..LIMITS })
    }

    #[test]
    fn a_real_picture_is_kept_for_the_session() {
        let t0 = Instant::now();
        let mut store = store_with_ceiling(1 << 20);
        store.put(slot("a", 64), real(100), t0, None);
        assert!(store.get(&slot("a", 64), t0).is_some());
        assert!(store.get(&slot("a", 64), t0 + Duration::from_secs(86_400 * 30)).is_some());
        assert!(store.get(&slot("a", 32), t0).is_none(), "another size is another picture");
        assert!(store.get(&slot("b", 64), t0).is_none());
    }

    #[test]
    fn a_stand_in_is_good_for_thirty_seconds_and_then_gone() {
        let t0 = Instant::now();
        let mut store = store_with_ceiling(1 << 20);
        store.put(slot("a", 64), stand_in(), t0, Some(LIMITS.retry_after));
        assert!(store.get(&slot("a", 64), t0 + Duration::from_millis(29_999)).is_some());
        assert!(store.get(&slot("a", 64), t0 + Duration::from_secs(30)).is_none());
        assert_eq!((store.map.len(), store.by_age.len(), store.bytes), (0, 0, 0), "an expired one is dropped, not just hidden");
        assert!(store.get(&slot("a", 64), t0 + Duration::from_secs(31)).is_none(), "no ghost");
    }

    #[test]
    fn a_real_picture_replaces_a_stand_in_and_the_weight_follows() {
        let t0 = Instant::now();
        let mut store = store_with_ceiling(1 << 20);
        store.put(slot("a", 64), stand_in(), t0, Some(LIMITS.retry_after));
        store.put(slot("a", 64), real(500), t0 + Duration::from_secs(5), None);
        assert_eq!((store.map.len(), store.by_age.len()), (1, 1));
        assert_eq!(store.bytes, 1 + 500);
        assert!(!store.get(&slot("a", 64), t0 + Duration::from_secs(40)).expect("kept").stand_in, "the real one does not expire");
    }

    #[test]
    fn the_oldest_pictures_go_first_when_the_ceiling_is_reached() {
        let t0 = Instant::now();
        // Each picture weighs its bytes and its key's length: 11 here.
        let mut store = store_with_ceiling(35);
        for key in ["a", "b", "c"] {
            store.put(slot(key, 64), real(10), t0, None);
        }
        assert_eq!(store.bytes, 33);
        store.put(slot("d", 64), real(10), t0, None);
        assert!(store.get(&slot("a", 64), t0).is_none(), "the first one in is the first one out");
        assert!(["b", "c", "d"].iter().all(|k| store.get(&slot(k, 64), t0).is_some()));
        assert_eq!((store.map.len(), store.by_age.len(), store.bytes), (3, 3, 33));
        store.put(slot("e", 64), real(30), t0, None);
        assert_eq!((store.map.len(), store.bytes), (1, 31), "a big one pushes out as many old ones as it needs");
        assert!(store.get(&slot("e", 64), t0).is_some() && store.get(&slot("d", 64), t0).is_none());
    }

    #[test]
    fn a_picture_that_alone_is_over_the_ceiling_is_not_kept_and_pushes_nothing_out() {
        let t0 = Instant::now();
        let mut store = store_with_ceiling(100);
        store.put(slot("a", 64), real(10), t0, None);
        store.put(slot("huge", 64), real(1000), t0, None);
        assert!(store.get(&slot("huge", 64), t0).is_none());
        assert!(store.get(&slot("a", 64), t0).is_some(), "nothing was pushed out for it");
        assert_eq!(store.bytes, 11);
        store.put(slot("a", 64), real(1000), t0, None);
        assert_eq!((store.map.len(), store.bytes), (0, 0), "replacing with one that is too big leaves the old one gone, not both");
    }

    #[test]
    fn the_ceiling_is_bytes_and_not_a_count() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        for n in 0..5000 {
            store.put(slot(&format!("app{n}"), 64), real(6000), t0, None);
        }
        assert_eq!(store.map.len(), 5000);
        assert!(store.get(&slot("app0", 64), t0).is_some());
    }

    #[test]
    fn expired_stand_ins_that_nobody_asks_for_again_are_swept_in_time() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        store.put(slot("a", 64), stand_in(), t0, Some(LIMITS.retry_after));
        store.put(slot("keep", 64), real(10), t0, None);
        // A put before the sweep is due leaves the expired one where it is.
        store.put(slot("c", 64), real(10), t0 + Duration::from_secs(45), None);
        assert!(store.map.contains_key(&slot("a", 64)));
        // The next one after the sweep time takes out what has expired.
        store.put(slot("d", 64), real(10), t0 + Duration::from_secs(61), None);
        assert!(!store.map.contains_key(&slot("a", 64)));
        assert!(store.map.contains_key(&slot("keep", 64)) && store.map.contains_key(&slot("c", 64)));
        assert_eq!(store.by_age.len(), store.map.len());
    }

    #[test]
    fn ids_of_ended_processes_are_let_go_and_nothing_else() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        for (key, size) in [("pid:1", 48), ("pid:1", 64), ("pid:2", 64), ("Some.App", 64), (ICON_BIN, 32)] {
            store.put(slot(key, size), real(10), t0, None);
        }
        assert_eq!(store.pids, 3);
        assert_eq!(store.forget_pids(|id| id == "pid:2"), 2);
        assert_eq!(store.pids, 1);
        assert!(store.get(&slot("pid:1", 48), t0).is_none() && store.get(&slot("pid:1", 64), t0).is_none());
        assert!([("pid:2", 64), ("Some.App", 64), (ICON_BIN, 32)].iter().all(|(k, size)| store.get(&slot(k, *size), t0).is_some()));
        assert_eq!((store.map.len(), store.by_age.len()), (3, 3));
        assert_eq!(store.bytes, store.map.values().map(|e| e.cost).sum::<usize>());
        assert_eq!(store.forget_pids(|_| false), 1);
        assert_eq!(store.forget_pids(|_| false), 0);
        assert_eq!(store.pids, 0);
    }

    #[test]
    fn eviction_by_the_ceiling_keeps_the_count_of_process_pictures_right() {
        let t0 = Instant::now();
        let mut store = store_with_ceiling(30);
        store.put(slot("pid:1", 64), real(10), t0, None);
        store.put(slot("a", 64), real(10), t0, None);
        assert_eq!(store.pids, 1);
        store.put(slot("b", 64), real(10), t0, None);
        assert_eq!(store.pids, 0, "the process picture was the oldest and went");
    }

    #[test]
    fn only_process_ids_are_dropped_from_a_map_of_ids() {
        let live = |id: &str| id == "pid:2";
        assert!(keep_id("pid:2", live));
        assert!(!keep_id("pid:1", live));
        assert!(keep_id("Some.App.Id", live) && keep_id(r"C:\Tools\a.exe", live) && keep_id("", live));
        assert!(!keep_id("pid:", |_| false));
    }

    #[test]
    fn a_process_that_ended_leaves_nothing_in_any_list() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        store.put(slot("pid:1", 64), real(10), t0, None);
        store.put(slot("Some.App", 64), real(10), t0, None);
        // Scopes: a process's own scope goes, a place stays, and a place's owed list loses the process.
        assert!(store.set_entry(alone("pid:1"), State::Stuck, 1));
        assert!(store.set_entry(alone("Some.App"), State::Stuck, 1));
        let nas = place(r"\\nas");
        assert!(store.set_entry(nas.clone(), State::Resting { until: at(t0, 60) }, 1));
        store.owe(&nas, "pid:1");
        store.owe(&nas, "pid:2");
        store.owe(&nas, "Some.App");
        store.busy("pid:1", Why::Total);
        store.busy("pid:2", Why::Typed);
        store.busy("Some.App", Why::Places);
        for key in ["pid:1", "pid:2", "Some.App"] {
            store.tell_one(key.to_owned());
        }
        assert_eq!(store.forget_pids(|id| id == "pid:2"), 1);
        assert!(!store.standing.contains_key(&alone("pid:1")));
        assert!(store.standing.contains_key(&alone("Some.App")) && store.standing.contains_key(&nas));
        assert_eq!(owed_by(&store, &nas), ["pid:2", "Some.App"]);
        assert_eq!(store.busy_owed.iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), ["pid:2", "Some.App"]);
        assert_eq!(store.to_tell, ["pid:2", "Some.App"]);
        assert_eq!(store.to_tell_set.len(), 2);
        assert!(!store.to_tell_set.contains("pid:1"));
        // Nothing of the kind left: nothing changes, and it is cheap.
        assert_eq!(store.forget_pids(|id| id == "pid:2"), 0);
    }

    // Ext keys: the cap and the order of use -----------------------------------------------------------------

    #[test]
    fn at_most_the_allowed_number_of_ext_keys_are_kept_and_the_one_used_longest_ago_goes() {
        let t0 = Instant::now();
        let mut store = Store::new(Limits { max_ext_keys: 3, ..LIMITS });
        for key in ["ext:a", "ext:b", "ext:c"] {
            store.put(slot(key, 48), real(10), t0, None);
            store.put(slot(key, 256), real(10), t0, None);
        }
        assert_eq!(store.map.len(), 6);
        // Used again: `ext:a` is now the newest, so `ext:b` is the one used longest ago.
        assert!(store.get(&slot("ext:a", 48), t0).is_some());
        store.put(slot("ext:d", 48), real(10), t0, None);
        assert!(!store.map.contains_key(&slot("ext:b", 48)) && !store.map.contains_key(&slot("ext:b", 256)), "every size of it went");
        for key in ["ext:a", "ext:c", "ext:d"] {
            assert!(store.map.contains_key(&slot(key, 48)), "{key}");
        }
        assert_eq!(store.ext_used.len(), 3);
        // Another size of a key already kept takes no new place.
        store.put(slot("ext:d", 256), real(10), t0, None);
        assert_eq!(store.ext_used.len(), 3);
        assert!(store.map.contains_key(&slot("ext:a", 256)));
        // `folder` and the apps are not counted.
        store.put(slot("folder", 48), real(10), t0, None);
        store.put(slot("Some.App", 48), real(10), t0, None);
        assert_eq!(store.ext_used.len(), 3);
        assert!(store.map.contains_key(&slot("ext:a", 48)));
    }

    #[test]
    fn two_hundred_and_fifty_six_ext_keys_are_kept_and_the_next_one_pushes_the_first_out() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        for n in 0..256 {
            store.put(slot(&format!("ext:e{n}"), 48), real(10), t0, None);
        }
        assert_eq!(store.ext_used.len(), 256);
        store.put(slot("ext:more", 48), real(10), t0, None);
        assert_eq!(store.ext_used.len(), 256);
        assert!(!store.map.contains_key(&slot("ext:e0", 48)) && store.map.contains_key(&slot("ext:e1", 48)) && store.map.contains_key(&slot("ext:more", 48)));
    }

    // Rest and the nearest size ------------------------------------------------------------------------------

    #[test]
    fn a_rest_doubles_up_to_the_cap_and_cannot_overflow() {
        let minute = Duration::from_secs(60);
        assert_eq!(rest(&LIMITS, 0), minute, "never asked for, but no panic and no zero");
        assert_eq!(rest(&LIMITS, 1), minute);
        assert_eq!(rest(&LIMITS, 2), 2 * minute);
        assert_eq!(rest(&LIMITS, 3), 4 * minute);
        assert_eq!(rest(&LIMITS, 5), 16 * minute);
        assert_eq!(rest(&LIMITS, 6), LIMITS.rest_cap, "32 minutes is over the cap of 30");
        assert_eq!(rest(&LIMITS, 33), LIMITS.rest_cap);
        assert_eq!(rest(&LIMITS, u32::MAX), LIMITS.rest_cap);
        let huge = Limits { slow_for: Duration::MAX, ..LIMITS };
        assert_eq!(rest(&huge, 16), huge.rest_cap);
        assert_eq!(rest(&huge, u32::MAX), huge.rest_cap);
    }

    #[test]
    fn the_nearest_real_size_is_given_in_place_and_a_stand_in_or_a_stand_in_for_a_while_is_not() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        store.put(slot("a", 48), real(1), t0, None);
        store.put(slot("a", 96), real(2), t0, None);
        // 64 is 16 from 48 and 32 from 96: the 48, whose picture is one byte.
        assert_eq!(store.nearest_real("a", 64, AppIcons::Plain).map(|p| p.bytes.len()), Some(1));
        // 72 is 24 from both: the larger is taken, which shrinks better than it stretches.
        assert_eq!(store.nearest_real("a", 72, AppIcons::Plain).map(|p| p.bytes.len()), Some(2));
        assert!(store.nearest_real("a", 48, AppIcons::Plain).is_some(), "the 96, as the 48 is the size asked for");
        assert!(store.nearest_real("b", 64, AppIcons::Plain).is_none());
        // A stand-in is not a picture to give in place of one.
        store.put(slot("c", 48), stand_in(), t0, Some(LIMITS.retry_after));
        assert!(store.nearest_real("c", 64, AppIcons::Plain).is_none());
        assert!(Arc::ptr_eq(&store.stand_in_for(&slot("c", 64)), &stand_in()));
    }

    #[test]
    fn an_app_is_kept_in_both_looks_and_a_size_stands_in_only_for_the_same_look() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let shape = |key: &str, size| (key.to_owned(), size, AppIcons::Shape);
        store.put(slot("a", 48), real(1), t0, None);
        store.put(shape("a", 48), real(2), t0, None);
        assert_eq!(store.get(&slot("a", 48), t0).map(|p| p.bytes.len()), Some(1));
        assert_eq!(store.get(&shape("a", 48), t0).map(|p| p.bytes.len()), Some(2));
        assert!(store.get(&shape("a", 64), t0).is_none(), "another size is another picture in this look too");
        assert_eq!(store.nearest_real("a", 64, AppIcons::Shape).map(|p| p.bytes.len()), Some(2));
        store.put(slot("b", 96), real(3), t0, None);
        assert!(store.nearest_real("b", 64, AppIcons::Shape).is_none(), "a picture of the other look is not given in its place");
        assert!(store.nearest_real("b", 64, AppIcons::Plain).is_some());
        assert!(Arc::ptr_eq(&store.stand_in_for(&shape("b", 64)), &stand_in()));
    }

    #[test]
    fn only_an_app_has_two_looks() {
        for key in ["Some.App.Id", r"C:\Apps\tool.exe", "pid:42"] {
            assert!(is_app(key), "{key}");
            assert_eq!(look_of(key, AppIcons::Shape), AppIcons::Shape, "{key}");
            assert_eq!(look_of(key, AppIcons::Plain), AppIcons::Plain, "{key}");
        }
        let kept_folder = folders::id_of(r"C:\Users\someone\Documents");
        for key in [ICON_GRID, ICON_FILES, ICON_DOWNLOADS, ICON_BIN, ICON_BIN_FULL, "folder", "ext:txt", "ext:", kept_folder.as_str()] {
            assert!(!is_app(key), "{key}");
            assert_eq!(look_of(key, AppIcons::Shape), AppIcons::Plain, "{key}");
        }
    }

    #[test]
    fn the_address_says_which_look_and_one_that_says_nothing_is_the_one_of_today() {
        for (query, look) in [
            (Some("s=64&look=shape"), AppIcons::Shape),
            (Some("look=shape&s=64&v=2"), AppIcons::Shape),
            (Some("s=64"), AppIcons::Plain),
            (Some("s=64&look=plain"), AppIcons::Plain),
            (Some("s=64&look=Shape"), AppIcons::Plain),
            (Some("s=64&looks=shape"), AppIcons::Plain),
            (Some(""), AppIcons::Plain),
            (None, AppIcons::Plain),
        ] {
            assert_eq!(look_in(query), look, "{query:?}");
        }
    }

    // The scope of a key -------------------------------------------------------------------------------------

    #[test]
    fn three_shares_of_one_server_are_one_place_and_the_others_are_not() {
        let store = Store::new(LIMITS);
        let paths = [r"\\NAS\apps\a.exe", r"\\nas\music\b.exe", "//nas/other/c.exe", r"\\?\UNC\nas\x\d.exe", r"\\nas.\apps\e.exe"];
        for path in paths {
            assert_eq!(store.scope_of("k", Some(path), false), place(r"\\nas"), "{path}");
        }
        assert_eq!(store.scope_of("k", Some(r"\\other\apps\a.exe"), false), place(r"\\other"));
        // A path on a local drive, or one nobody asked Windows about, or none, is the key's own scope.
        assert_eq!(store.scope_of("k", Some(r"C:\Tools\a.exe"), false), alone("k"));
        assert_eq!(store.scope_of("k", None, false), alone("k"));
    }

    #[test]
    fn a_drive_is_a_place_only_by_the_class_remembered_for_its_letter_however_old() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        assert_eq!(store.scope_of("k", Some(r"Q:\x.exe"), false), alone("k"), "nothing remembered: the interface's thread never asks");
        store.set_class('q', DriveClass::MayNotAnswer, t0);
        store.set_class('c', DriveClass::Local, t0);
        let long_after = at(t0, 86_400);
        assert!(store.class_is_stale('q', long_after), "the worker asks again");
        assert_eq!(store.scope_of("k", Some(r"Q:\x.exe"), false), place("q:"), "the early path uses it whatever its age");
        assert_eq!(store.scope_of("k", Some(r"C:\x.exe"), false), alone("k"));
        assert!(!store.class_is_stale('q', at(t0, 299)) && store.class_is_stale('q', at(t0, 300)));
        assert!(store.class_is_stale('z', t0), "never asked");
        store.forget_class('q');
        assert_eq!(store.scope_of("k", Some(r"Q:\x.exe"), false), alone("k"));
        assert_eq!(store.class_of('q'), None);
    }

    #[test]
    fn a_stuck_drive_is_answered_at_once_by_the_early_path_whatever_the_age_of_its_class() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        store.set_class('q', DriveClass::MayNotAnswer, t0);
        let scope = store.scope_of("app-1", Some(r"Q:\a.exe"), false);
        let (row, wait, on_place) = started(begin(&mut store, "app-1", scope.clone(), t0));
        assert_eq!((wait, on_place), (LIMITS.short_wait, true));
        assert!(store.overran(row));
        let later = at(t0, 5000);
        let scope = store.scope_of("app-2", Some(r"Q:\b.exe"), false);
        let (picture, keep) = store.early("app-2", &slot("app-2", 64), &scope, later).expect("answered at once");
        assert!(picture.stand_in && !keep);
        assert_eq!(owed_by(&store, &place("q:")), ["app-1", "app-2"]);
        // A key with no entry is for the worker to decide.
        let scope = store.scope_of("app-3", Some(r"C:\c.exe"), false);
        assert!(store.early("app-3", &slot("app-3", 64), &scope, later).is_none());
    }

    #[test]
    fn a_hooked_path_makes_its_place_one_and_a_hooked_key_alone_does_not() {
        let store = Store::new(LIMITS);
        // `hooked` says the PATH holds a test word: any place of it is a place that may not answer.
        assert_eq!(store.scope_of("k", Some(r"Q:\wowos-stall\a.exe"), true), place("q:"));
        assert_eq!(store.scope_of("k", Some(r"\\wowos-gone-srv\share\a.exe"), true), place(r"\\wowos-gone-srv"));
        assert_eq!(store.scope_of("wowos-stall-key", Some(r"C:\x\a.exe"), false), alone("wowos-stall-key"));
        assert_eq!(store.scope_of("wowos-stall-key", None, false), alone("wowos-stall-key"));
    }

    // One decision, and what follows -------------------------------------------------------------------------

    #[test]
    fn a_key_of_a_server_that_did_not_answer_gets_a_stand_in_at_once_and_starts_nothing() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let dead = place(r"\\nas");
        let (row, wait, on_place) = started(begin(&mut store, "net-a", dead.clone(), t0));
        assert_eq!((wait, on_place), (LIMITS.short_wait, true));
        assert!(store.overran(row), "the wait ran out with the helper still there");
        for key in ["net-b", "net-c"] {
            let (picture, keep) = answered(begin(&mut store, key, dead.clone(), at(t0, 1)));
            assert!(picture.stand_in && !keep);
        }
        let stats = store.stats();
        assert_eq!((stats.lookups, stats.helpers, stats.overdue, stats.overruns, stats.slow_skips), (1, 1, 1, 1, 2));
        assert_eq!((stats.scopes, stats.stuck, stats.owed), (1, 1, 3));
        // Another server, and a local key, are looked up as usual meanwhile.
        let (_, wait, on_place) = started(begin(&mut store, "net-d", place(r"\\other"), at(t0, 1)));
        assert_eq!((wait, on_place), (LIMITS.short_wait, true));
        let (_, wait, on_place) = started(begin(&mut store, "app-e", alone("app-e"), at(t0, 1)));
        assert_eq!((wait, on_place), (LIMITS.lookup, false));
        assert_eq!(store.stats().helpers, 3);
    }

    #[test]
    fn a_local_key_that_overran_makes_only_its_own_key_stuck() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let (row, wait, on_place) = started(begin(&mut store, "app-1", alone("app-1"), t0));
        assert_eq!((wait, on_place), (LIMITS.lookup, false));
        assert!(store.overran(row));
        assert_eq!(store.standing.len(), 1);
        assert!(store.standing.contains_key(&alone("app-1")));
        assert!(answered(begin(&mut store, "app-1", alone("app-1"), at(t0, 1))).0.stand_in);
        // Another key, whatever folder it is in, is asked as usual.
        started(begin(&mut store, "app-2", alone("app-2"), at(t0, 1)));
        assert_eq!(store.stats().stuck, 1);
    }

    #[test]
    fn the_row_is_in_the_store_before_the_helper_and_the_helpers_one_hold_takes_it_out() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let (row, ..) = started(begin(&mut store, "net-a", place(r"\\nas"), t0));
        let held = &store.helpers[&row];
        assert_eq!((held.key.as_str(), held.overran, held.typed), ("net-a", false, false));
        assert_eq!(held.scope, place(r"\\nas"));
        ends_with_picture(&mut store, row, "net-a", at(t0, 1));
        assert!(store.helpers.is_empty(), "gone in the same hold that kept the picture");
        assert!(store.get(&slot("net-a", 64), at(t0, 1)).is_some());
        assert_eq!(store.stats().helpers, 0);
    }

    #[test]
    fn the_wait_runs_out_first_and_a_real_picture_comes_after_the_scope_is_patient() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let nas = place(r"\\nas");
        let (row, ..) = started(begin(&mut store, "net-a", nas.clone(), t0));
        assert!(store.overran(row));
        assert!(store.helpers[&row].overran);
        answered(begin(&mut store, "net-b", nas.clone(), at(t0, 1)));
        ends_with_picture(&mut store, row, "net-a", at(t0, 5));
        assert!(matches!(store.state_of(&nas), Some(State::Patient { until }) if until == at(t0, 605)));
        assert_eq!(store.standing[&nas].strikes, 0);
        assert_eq!(store.take_tell(at(t0, 5)).expect("told"), ["net-a", "net-b"]);
        assert_eq!(store.stats().owed, 0);
    }

    #[test]
    fn the_wait_runs_out_first_and_no_picture_comes_after_on_a_place_that_answers() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let nas = place(r"\\nas");
        let (row, ..) = started(begin(&mut store, "net-a", nas.clone(), t0));
        assert!(store.overran(row));
        answered(begin(&mut store, "net-b", nas.clone(), at(t0, 1)));
        // A file with no picture on a place that is merely slow to wake must not rest the whole place.
        ends_with_nothing(&mut store, row, "net-a", Some(true), at(t0, 5));
        assert_eq!(store.stats().scopes, 0);
        assert_eq!(store.take_tell(at(t0, 5)).expect("told"), ["net-a", "net-b"]);
        assert_eq!(store.stats().gone, 0);
    }

    #[test]
    fn the_wait_runs_out_first_and_no_picture_comes_after_on_a_place_that_does_not_answer() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let nas = place(r"\\nas");
        let (row, ..) = started(begin(&mut store, "net-a", nas.clone(), t0));
        assert!(store.overran(row));
        ends_with_nothing(&mut store, row, "net-a", Some(false), at(t0, 5));
        // The strike was counted when the wait ran out; none is added, and `gone` is not counted.
        assert!(matches!(store.state_of(&nas), Some(State::Resting { until }) if until == at(t0, 65)));
        assert_eq!((store.standing[&nas].strikes, store.stats().gone), (1, 0));
        assert_eq!(owed_by(&store, &nas), ["net-a"], "the owed keys stay owed");
        assert!(store.take_tell(at(t0, 5)).is_none());
    }

    #[test]
    fn a_local_key_that_overran_rests_when_it_ends_with_no_picture_and_is_still_owed() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let (row, ..) = started(begin(&mut store, "app-1", alone("app-1"), t0));
        assert!(store.overran(row));
        ends_with_nothing(&mut store, row, "app-1", None, at(t0, 5));
        assert!(matches!(store.state_of(&alone("app-1")), Some(State::Resting { until }) if until == at(t0, 65)));
        assert_eq!(owed_by(&store, &alone("app-1")), ["app-1"]);
    }

    #[test]
    fn the_helper_ends_first_and_the_wait_then_finds_no_row_and_marks_nothing() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let (row, ..) = started(begin(&mut store, "net-a", place(r"\\nas"), t0));
        ends_with_picture(&mut store, row, "net-a", t0);
        assert!(!store.overran(row), "no row: the answer is taken from the cache");
        let stats = store.stats();
        assert_eq!((stats.overruns, stats.scopes, stats.owed, stats.stuck), (0, 0, 0, 0));
        assert!(store.get(&slot("net-a", 64), t0).is_some());
        // The same if the helper ended with no picture.
        let (row, ..) = started(begin(&mut store, "net-b", place(r"\\nas"), t0));
        ends_with_nothing(&mut store, row, "net-b", Some(false), t0);
        let before = store.stats();
        assert!(!store.overran(row));
        assert_eq!((store.stats().overruns, store.stats().stuck), (before.overruns, 0));
    }

    #[test]
    fn a_second_overrun_of_the_same_row_adds_no_strike() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let (row, ..) = started(begin(&mut store, "net-a", place(r"\\nas"), t0));
        assert!(store.overran(row));
        assert!(store.overran(row));
        assert_eq!((store.standing[&place(r"\\nas")].strikes, store.stats().overruns), (1, 1));
    }

    #[test]
    fn a_picture_or_stand_in_of_a_scope_that_was_dropped_meanwhile_is_kept_and_nothing_else_is_done() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let (row, ..) = started(begin(&mut store, "net-a", place(r"\\nas"), t0));
        assert!(store.overran(row));
        store.standing.clear();
        ends_with_picture(&mut store, row, "net-a", at(t0, 5));
        assert!(store.get(&slot("net-a", 64), at(t0, 5)).is_some());
        assert_eq!((store.stats().scopes, store.to_tell.len()), (0, 0));
        let (row, ..) = started(begin(&mut store, "net-b", place(r"\\nas"), at(t0, 6)));
        assert!(store.overran(row));
        store.standing.clear();
        ends_with_nothing(&mut store, row, "net-b", Some(false), at(t0, 7));
        assert!(store.get(&slot("net-b", 64), at(t0, 7)).expect("kept").stand_in);
        assert_eq!(store.stats().scopes, 0);
    }

    #[test]
    fn the_guard_of_a_row_takes_it_out_when_the_thread_never_finished() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let (row, ..) = started(begin(&mut store, "app-1", alone("app-1"), t0));
        store.drop_row(row, at(t0, 1));
        assert!(store.helpers.is_empty() && store.standing.is_empty(), "a row that was never overrun leaves nothing");
        // One the worker had stopped waiting for: its scope is let out of the stuck state.
        let (row, ..) = started(begin(&mut store, "net-a", place(r"\\nas"), t0));
        assert!(store.overran(row));
        store.drop_row(row, at(t0, 2));
        assert!(store.helpers.is_empty());
        assert!(matches!(store.state_of(&place(r"\\nas")), Some(State::Resting { .. })));
        // A row that is not there is no matter.
        store.drop_row(row, at(t0, 3));
    }

    #[test]
    fn a_quick_not_there_rests_the_place_and_owes_the_key() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let nas = place(r"\\nas");
        let (row, ..) = started(begin(&mut store, "net-a", nas.clone(), t0));
        ends_with_nothing(&mut store, row, "net-a", Some(false), at(t0, 1));
        assert!(matches!(store.state_of(&nas), Some(State::Resting { until }) if until == at(t0, 61)));
        assert_eq!((store.standing[&nas].strikes, store.stats().gone, store.stats().overruns), (1, 1, 0));
        assert_eq!(owed_by(&store, &nas), ["net-a"]);
        assert!(store.get(&slot("net-a", 64), at(t0, 1)).expect("kept").stand_in, "the stand-in is kept as for any other");
        assert_eq!(store.take_lines(), ["icon: a place is not there; its keys get stand-ins for a while"]);
        // Asked again during the rest: at once, owed, no helper.
        let (picture, keep) = answered(begin(&mut store, "net-b", nas.clone(), at(t0, 30)));
        assert!(picture.stand_in && !keep);
        assert_eq!(owed_by(&store, &nas), ["net-a", "net-b"]);
        assert_eq!(store.stats().helpers, 0);
    }

    #[test]
    fn no_picture_on_a_place_that_answers_owes_nothing_and_ends_a_rest() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let nas = place(r"\\nas");
        let (row, ..) = started(begin(&mut store, "net-a", nas.clone(), t0));
        ends_with_nothing(&mut store, row, "net-a", Some(false), at(t0, 1));
        assert_eq!(store.stats().resting, 1);
        // The probe: the place is there, only this file has no picture.
        let (row, wait, _) = started(begin(&mut store, "net-b", nas.clone(), at(t0, 70)));
        assert_eq!(wait, LIMITS.short_wait);
        ends_with_nothing(&mut store, row, "net-b", Some(true), at(t0, 71));
        assert_eq!(store.stats().scopes, 0, "the resting entry is removed");
        assert_eq!(store.take_tell(at(t0, 71)).expect("told"), ["net-a"], "and its keys are told; the probe's own key is not owed");
        assert_eq!(store.stats().gone, 1);
        // With no entry at all: nothing is made.
        let (row, ..) = started(begin(&mut store, "net-c", nas.clone(), at(t0, 80)));
        ends_with_nothing(&mut store, row, "net-c", Some(true), at(t0, 81));
        assert_eq!((store.stats().scopes, store.stats().owed, store.stats().gone), (0, 0, 1));
        assert!(store.get(&slot("net-c", 64), at(t0, 81)).expect("kept").stand_in);
    }

    #[test]
    fn no_picture_for_a_local_key_owes_nothing_and_rests_nothing() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let (row, ..) = started(begin(&mut store, "app-1", alone("app-1"), t0));
        ends_with_nothing(&mut store, row, "app-1", None, at(t0, 1));
        let stats = store.stats();
        assert_eq!((stats.scopes, stats.owed, stats.gone, stats.helpers), (0, 0, 0, 0));
        // The stand-in is kept for half a minute, and then the key is looked up again.
        assert!(answered(begin(&mut store, "app-1", alone("app-1"), at(t0, 20))).0.stand_in);
        assert_eq!(store.stats().lookups, 1);
        started(begin(&mut store, "app-1", alone("app-1"), at(t0, 32)));
        assert_eq!(store.stats().lookups, 2);
    }

    #[test]
    fn a_dock_key_with_no_picture_is_tried_three_times_in_all_and_then_left() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let files = alone(ICON_FILES);
        let (row, wait, on_place) = started(begin(&mut store, ICON_FILES, files.clone(), t0));
        assert_eq!((wait, on_place), (LIMITS.lookup, false));
        ends_with_nothing(&mut store, row, ICON_FILES, None, at(t0, 1));
        assert!(matches!(store.state_of(&files), Some(State::Resting { until }) if until == at(t0, 61)));
        assert_eq!(owed_by(&store, &files), [ICON_FILES]);
        // Asked during the rest: at once.
        assert!(answered(begin(&mut store, ICON_FILES, files.clone(), at(t0, 40))).0.stand_in);
        // The second try, after the rest (the stand-in has expired by then).
        let (row, wait, _) = started(begin(&mut store, ICON_FILES, files.clone(), at(t0, 62)));
        assert_eq!(wait, LIMITS.short_wait, "a probe is waited for briefly");
        ends_with_nothing(&mut store, row, ICON_FILES, None, at(t0, 63));
        assert!(matches!(store.state_of(&files), Some(State::Resting { until }) if until == at(t0, 183)));
        // The third is the last: the entry goes and what it owed is told.
        let (row, ..) = started(begin(&mut store, ICON_FILES, files.clone(), at(t0, 190)));
        ends_with_nothing(&mut store, row, ICON_FILES, None, at(t0, 191));
        assert_eq!(store.stats().scopes, 0);
        assert_eq!(store.take_tell(at(t0, 191)).expect("told"), [ICON_FILES]);
        assert_eq!(store.stats().lookups, 3);
        // A dock key that Windows does make is not delayed by any of this.
        let (row, ..) = started(begin(&mut store, ICON_BIN, alone(ICON_BIN), at(t0, 192)));
        ends_with_picture(&mut store, row, ICON_BIN, at(t0, 192));
        assert_eq!(store.stats().scopes, 0);
    }

    #[test]
    fn the_whole_life_of_a_dead_place_over_three_rests() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let dead = place(r"\\nas");
        let quarter = Duration::from_millis(300);
        // One helper, waited for 0.3 s, and it does not answer.
        let (row, wait, _) = started(begin(&mut store, "net-a", dead.clone(), t0));
        assert_eq!(wait, quarter);
        assert!(store.overran(row));
        for key in ["net-b", "net-c"] {
            answered(begin(&mut store, key, dead.clone(), at(t0, 1)));
        }
        // While the helper waits nothing is told, however often the sweep looks, and nothing is started.
        for secs in [1, 30, 600, 6000] {
            store.sweep(at(t0, secs));
            assert!(store.take_tell(at(t0, secs)).is_none(), "{secs}");
        }
        assert_eq!((store.stats().lookups, store.stats().helpers, store.stats().stuck), (1, 1, 1));
        // The helper ends at 100 s: first rest, of one unit (a minute).
        ends_with_nothing(&mut store, row, "net-a", Some(false), at(t0, 100));
        assert_eq!(store.stats().helpers, 0);
        assert!(matches!(store.state_of(&dead), Some(State::Resting { until }) if until == at(t0, 160)));
        store.sweep(at(t0, 159));
        assert!(store.take_tell(at(t0, 159)).is_none());
        answered(begin(&mut store, "net-d", dead.clone(), at(t0, 120)));
        assert_eq!(store.next_wake(at(t0, 130)), Duration::from_secs(30), "the worker sleeps until the rest ends");
        store.sweep(at(t0, 160));
        assert_eq!(store.take_tell(at(t0, 160)).expect("told"), ["net-a", "net-b", "net-c", "net-d"]);
        store.sweep(at(t0, 161));
        assert!(store.take_tell(at(t0, 1000)).is_none(), "once for this rest");
        assert_eq!(store.stats().scopes, 1, "the entry stays: the next request is the probe");
        // Second rest, of two units: the probe is the only helper.
        let (row, wait, on_place) = started(begin(&mut store, "net-e", dead.clone(), at(t0, 170)));
        assert_eq!((wait, on_place), (quarter, true));
        assert!(store.overran(row));
        answered(begin(&mut store, "net-f", dead.clone(), at(t0, 171)));
        ends_with_nothing(&mut store, row, "net-e", Some(false), at(t0, 175));
        assert!(matches!(store.state_of(&dead), Some(State::Resting { until }) if until == at(t0, 295)));
        store.sweep(at(t0, 294));
        assert!(store.take_tell(at(t0, 294)).is_none());
        store.sweep(at(t0, 295));
        assert_eq!(store.take_tell(at(t0, 295)).expect("told"), ["net-e", "net-f"]);
        // Third rest, of four units.
        let (row, ..) = started(begin(&mut store, "net-g", dead.clone(), at(t0, 300)));
        assert!(store.overran(row));
        ends_with_nothing(&mut store, row, "net-g", Some(false), at(t0, 301));
        assert!(matches!(store.state_of(&dead), Some(State::Resting { until }) if until == at(t0, 541)));
        store.sweep(at(t0, 541));
        assert_eq!(store.take_tell(at(t0, 541)).expect("told"), ["net-g"]);
        assert_eq!(store.stats().lookups, 3, "one helper per rest");
        // The place comes back: the probe's real answer removes the entry, and later keys are asked as usual.
        let (row, ..) = started(begin(&mut store, "net-h", dead.clone(), at(t0, 600)));
        ends_with_picture(&mut store, row, "net-h", at(t0, 600));
        assert_eq!(store.stats().scopes, 0);
        assert!(store.take_tell(at(t0, 600)).is_none());
        let (_, wait, on_place) = started(begin(&mut store, "net-i", dead, at(t0, 601)));
        assert_eq!((wait, on_place), (quarter, true));
        assert_eq!(store.stats().lookups, 5);
    }

    #[test]
    fn when_the_network_comes_back_a_resting_place_can_be_asked_at_once_and_its_rests_begin_anew() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let dead = place(r"\\nas");
        // Three failures in a row: the rest is four units long by now.
        for (key, secs) in [("net-a", 0), ("net-b", 100), ("net-c", 300)] {
            let (row, ..) = started(begin(&mut store, key, dead.clone(), at(t0, secs)));
            ends_with_nothing(&mut store, row, key, Some(false), at(t0, secs));
        }
        assert!(matches!(store.state_of(&dead), Some(State::Resting { until }) if until == at(t0, 540)));
        // These have nothing to do with the network, or find out by themselves.
        assert!(store.set_entry(place(r"\\stuck"), State::Stuck, 1));
        assert!(store.set_entry(place(r"\\slow"), State::Patient { until: at(t0, 900) }, 0));
        assert!(store.set_entry(alone("local"), State::Resting { until: at(t0, 900) }, 4));
        store.sweep(at(t0, 310));
        assert!(store.take_tell(at(t0, 310)).is_none(), "still resting");
        assert_eq!(store.network_came(at(t0, 310)), 1);
        assert_eq!(store.state_of(&place(r"\\stuck")), Some(State::Stuck));
        assert_eq!(store.state_of(&place(r"\\slow")), Some(State::Patient { until: at(t0, 900) }));
        assert_eq!(store.state_of(&alone("local")), Some(State::Resting { until: at(t0, 900) }));
        store.sweep(at(t0, 310));
        assert_eq!(store.take_tell(at(t0, 310)).expect("told"), ["net-a", "net-b", "net-c"]);
        assert_eq!(store.network_came(at(t0, 311)), 0, "nothing rests any more");
        // The next request is the probe. The server is still not there: a rest of one unit, not of eight.
        let (row, wait, on_place) = started(begin(&mut store, "net-a", dead.clone(), at(t0, 312)));
        assert_eq!((wait, on_place), (LIMITS.short_wait, true));
        ends_with_nothing(&mut store, row, "net-a", Some(false), at(t0, 312));
        assert!(matches!(store.state_of(&dead), Some(State::Resting { until }) if until == at(t0, 372)));
    }

    #[test]
    fn a_place_that_is_slow_but_answers_is_waited_for_with_the_long_wait_until_it_has_been_patient_long_enough() {
        let t0 = Instant::now();
        let nas = place(r"\\nas");
        let patient = |t0: Instant| {
            let mut store = Store::new(LIMITS);
            let (row, ..) = started(begin(&mut store, "net-a", place(r"\\nas"), t0));
            assert!(store.overran(row));
            ends_with_picture(&mut store, row, "net-a", at(t0, 5));
            store
        };
        let mut store = patient(t0);
        assert_eq!((store.stats().patient, store.stats().stuck), (1, 0));
        let (row, wait, on_place) = started(begin(&mut store, "net-b", nas.clone(), at(t0, 10)));
        assert_eq!((wait, on_place), (LIMITS.lookup, true), "the long wait, and still on a place");
        // A real picture in time leaves the patient entry as it is.
        ends_with_picture(&mut store, row, "net-b", at(t0, 11));
        assert!(matches!(store.state_of(&nas), Some(State::Patient { until }) if until == at(t0, 605)));
        // The sweep drops it once its time is up.
        store.sweep(at(t0, 604));
        assert_eq!(store.stats().scopes, 1);
        store.sweep(at(t0, 605));
        assert_eq!(store.stats().scopes, 0);
        // And so does a request that comes first: the entry goes and the wait is the short one again.
        let mut store = patient(t0);
        let (_, wait, _) = started(begin(&mut store, "net-c", nas, at(t0, 700)));
        assert_eq!(wait, LIMITS.short_wait);
        assert_eq!(store.stats().scopes, 0);
    }

    #[test]
    fn a_key_slow_before_its_path_was_known_is_still_held_by_its_own_entry() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        // The key overran as a lone key (its path was not known then) ...
        let (row, ..) = started(begin(&mut store, "app-1", alone("app-1"), t0));
        assert!(store.overran(row));
        // ... and now its path is on a place: its own entry still decides for it.
        let (picture, keep) = answered(begin(&mut store, "app-1", place(r"\\nas"), at(t0, 1)));
        assert!(picture.stand_in && !keep);
        assert_eq!(owed_by(&store, &alone("app-1")), ["app-1"]);
    }

    // Keep or not, and what is given in place -----------------------------------------------------------------

    #[test]
    fn another_size_stands_in_for_the_size_that_cannot_be_had_and_the_page_is_not_to_keep_it() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let nas = place(r"\\nas");
        let (row, ..) = started(begin(&mut store, "net-z", nas.clone(), t0));
        assert!(store.overran(row));
        store.put(slot("net-a", 64), real(5), t0, None);
        let (picture, keep) = answered(store.begin("net-a", &slot("net-a", 128), nas.clone(), at(t0, 1)));
        assert!(!picture.stand_in, "a real picture of another size");
        assert!(!keep, "but not to be kept, as it is not the size asked for");
        assert_eq!(owed_by(&store, &nas), ["net-z", "net-a"], "and the key is owed the right one");
        // No picture of the key at all: the stand-in, not kept either.
        let (picture, keep) = answered(begin(&mut store, "net-b", nas.clone(), at(t0, 1)));
        assert!(picture.stand_in && !keep);
        // The size that is kept is answered by `begin` as it always is, and kept by the page.
        let (picture, keep) = answered(begin(&mut store, "net-a", nas, at(t0, 2)));
        assert!(!picture.stand_in && keep);
    }

    // Busy ---------------------------------------------------------------------------------------------------

    #[test]
    fn the_ninth_lookup_is_a_stand_in_at_once_and_is_told_when_a_helper_ends() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let mut rows = Vec::new();
        for n in 0..8 {
            let key = format!("app-{n}");
            rows.push((started(begin(&mut store, &key, alone(&key), t0)).0, key));
        }
        let (picture, keep) = answered(begin(&mut store, "app-8", alone("app-8"), t0));
        assert!(picture.stand_in && !keep);
        let stats = store.stats();
        assert_eq!((stats.busy_skips, stats.helpers, stats.lookups), (1, 8, 8));
        assert_eq!(store.take_lines(), ["icon: helpers are all waiting on Windows; a stand-in at once"]);
        assert_eq!(store.busy_owed, [("app-8".to_owned(), Why::Total)]);
        assert!(store.to_tell.is_empty() && store.standing.is_empty(), "the key is held in the list of the refused, not in a scope");
        // Asked again: counted again, owed once.
        answered(begin(&mut store, "app-8", alone("app-8"), t0));
        assert_eq!((store.stats().busy_skips, store.busy_owed.len()), (2, 1));
        // Not told while the check still fails.
        store.sweep(at(t0, 1));
        assert!(store.to_tell.is_empty());
        let (row, key) = rows.remove(0);
        ends_with_picture(&mut store, row, &key, at(t0, 2));
        assert_eq!(store.to_tell, ["app-8"]);
        assert!(store.busy_owed.is_empty());
    }

    #[test]
    fn the_seventh_lookup_on_a_place_is_refused_while_two_helpers_stay_free_for_the_others() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let mut places = Vec::new();
        for n in 0..6 {
            let key = format!("net-{n}");
            places.push((started(begin(&mut store, &key, place(&format!(r"\\srv{n}")), t0)).0, key));
        }
        answered(begin(&mut store, "net-x", place(r"\\srv6"), t0));
        assert_eq!(store.busy_owed, [("net-x".to_owned(), Why::Places)]);
        // Two stay free for the others.
        started(begin(&mut store, "app-a", alone("app-a"), t0));
        let (row_b, ..) = started(begin(&mut store, "app-b", alone("app-b"), t0));
        answered(begin(&mut store, "app-c", alone("app-c"), t0));
        assert_eq!(store.busy_owed.len(), 2);
        assert_eq!(store.busy_owed[1], ("app-c".to_owned(), Why::Total));
        // A local row ends: eight alive becomes seven, so the ninth passes; the place check does not.
        ends_with_picture(&mut store, row_b, "app-b", at(t0, 1));
        assert_eq!(store.to_tell, ["app-c"]);
        assert_eq!(store.busy_owed, [("net-x".to_owned(), Why::Places)]);
        // Places end until fewer than six rows are alive: six alive (the place rows and app-a) is not fewer.
        let (row, key) = places.remove(0);
        ends_with_picture(&mut store, row, &key, at(t0, 2));
        assert_eq!(store.helpers.len(), 6);
        assert_eq!(store.to_tell, ["app-c"], "not yet");
        let (row, key) = places.remove(0);
        ends_with_picture(&mut store, row, &key, at(t0, 3));
        assert_eq!(store.helpers.len(), 5);
        assert_eq!(store.to_tell, ["app-c", "net-x"]);
        assert!(store.busy_owed.is_empty());
    }

    #[test]
    fn the_third_ext_lookup_is_refused_and_told_when_a_kind_of_file_ends() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let (row_txt, wait, on_place) = started(begin(&mut store, "ext:txt", alone("ext:txt"), t0));
        assert_eq!((wait, on_place), (LIMITS.short_wait, false), "a kind of file is waited for briefly");
        started(begin(&mut store, "ext:doc", alone("ext:doc"), t0));
        assert_eq!(store.stats().helpers, 2);
        answered(begin(&mut store, "ext:pdf", alone("ext:pdf"), t0));
        assert_eq!(store.busy_owed, [("ext:pdf".to_owned(), Why::Typed)]);
        // Apps are not held up by file rows.
        started(begin(&mut store, "app-a", alone("app-a"), t0));
        // `folder` counts with the kinds.
        answered(begin(&mut store, "folder", alone("folder"), t0));
        assert_eq!(store.busy_owed.len(), 2);
        ends_with_picture(&mut store, row_txt, "ext:txt", at(t0, 1));
        assert_eq!(store.to_tell, ["ext:pdf", "folder"]);
        assert!(store.busy_owed.is_empty());
    }

    #[test]
    fn a_refused_key_is_told_by_the_sweep_when_nothing_is_there_any_more() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        store.busy("app-8", Why::Total);
        assert_eq!(store.busy_owed.len(), 1);
        store.sweep(at(t0, 1));
        assert_eq!(store.to_tell, ["app-8"]);
        assert!(store.busy_owed.is_empty());
    }

    #[test]
    fn the_refusal_and_the_owing_are_one_step() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let mut rows = Vec::new();
        for n in 0..8 {
            let key = format!("app-{n}");
            rows.push(started(begin(&mut store, &key, alone(&key), t0)).0);
        }
        // `begin` decides and owes in one call under one hold of the lock, so a helper that ends cannot
        // come between the check and the list: by the time the call returns, the key is on the list.
        answered(begin(&mut store, "app-8", alone("app-8"), t0));
        assert!(store.busy_owed.iter().any(|(key, _)| key == "app-8"));
        // A thread that cannot be started is the same refusal, with its counter put back: the row goes
        // with the guard that was in the closure, then the worker says so.
        store.drop_row(rows[0], t0);
        assert_eq!(store.to_tell, ["app-8"], "a row that ends for any reason lets the refused through");
        let (row, ..) = started(begin(&mut store, "app-x", alone("app-x"), t0));
        assert_eq!(store.stats().lookups, 9);
        store.drop_row(row, t0);
        store.no_thread("app-y");
        assert_eq!(store.stats().lookups, 8);
        assert_eq!(store.stats().busy_skips, 2);
        assert!(store.busy_owed.iter().any(|(key, _)| key == "app-y"));
    }

    // Telling ------------------------------------------------------------------------------------------------

    #[test]
    fn pending_keys_go_out_in_one_telling_each_once_and_the_next_not_before_the_gap() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        for n in 0..130 {
            store.tell_one(format!("k{n}"));
        }
        store.tell_one("k0".to_owned());
        assert_eq!(store.to_tell.len(), 130, "each once");
        assert_eq!(store.take_tell(t0).expect("told").len(), 130);
        assert_eq!(store.stats().told, 130);
        assert!(store.take_tell(t0).is_none(), "nothing left");
        store.tell_one("late".to_owned());
        assert!(store.take_tell(t0 + Duration::from_millis(499)).is_none());
        assert_eq!(store.next_wake(t0 + Duration::from_millis(100)), Duration::from_millis(400));
        assert_eq!(store.take_tell(t0 + Duration::from_millis(500)).expect("told"), ["late"]);
        // A key that was told can be told again later.
        store.tell_one("late".to_owned());
        assert_eq!(store.take_tell(t0 + Duration::from_secs(2)).expect("told"), ["late"]);
        assert_eq!(store.stats().told, 132);
    }

    #[test]
    fn a_key_is_told_as_it_was_asked_even_when_it_is_kept_under_another_name() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        let (row, wait, _) = started(begin(&mut store, "ext:Odd!", alone("ext:Odd!"), t0));
        assert_eq!(wait, LIMITS.short_wait);
        assert_eq!(store.helpers[&row].key, "ext:Odd!");
        assert!(store.overran(row));
        ends_with_nothing(&mut store, row, "ext:Odd!", None, at(t0, 1));
        assert!(store.get(&slot("ext:", 64), at(t0, 2)).is_some(), "the picture is kept as ext:");
        assert_eq!(owed_by(&store, &alone("ext:Odd!")), ["ext:Odd!"]);
        store.sweep(at(t0, 62));
        assert_eq!(store.take_tell(at(t0, 62)).expect("told"), ["ext:Odd!"]);
    }

    #[test]
    fn the_worker_sleeps_no_longer_than_it_may() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        assert_eq!(store.next_wake(t0), LIMITS.sweep_every);
        let nas = place(r"\\nas");
        assert!(store.set_entry(nas.clone(), State::Resting { until: at(t0, 20) }, 1));
        assert_eq!(store.next_wake(t0), LIMITS.sweep_every, "a rest with nothing owed needs no wake-up");
        store.owe(&nas, "k");
        assert_eq!(store.next_wake(t0), Duration::from_secs(20));
        assert_eq!(store.next_wake(at(t0, 30)), Duration::from_millis(1), "never zero");
        assert!(store.wants_wake());
    }

    // Bounds -------------------------------------------------------------------------------------------------

    #[test]
    fn when_sixty_four_scopes_are_remembered_the_oldest_resting_one_goes_and_its_keys_are_told() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        for n in 0..64 {
            let scope = place(&format!(r"\\srv{n}"));
            assert!(store.set_entry(scope.clone(), State::Resting { until: at(t0, 100 + n) }, 1));
            store.owe(&scope, &format!("key-{n}"));
        }
        assert_eq!(store.standing.len(), 64);
        assert!(store.set_entry(place(r"\\new"), State::Stuck, 1));
        assert_eq!(store.standing.len(), 64);
        assert!(!store.standing.contains_key(&place(r"\\srv0")), "the oldest until goes");
        assert_eq!(store.to_tell, ["key-0"]);
        // A scope already there takes no new room.
        assert!(store.set_entry(place(r"\\srv1"), State::Resting { until: at(t0, 500) }, 2));
        assert_eq!((store.standing.len(), store.to_tell.len()), (64, 1));
    }

    #[test]
    fn when_every_scope_is_stuck_a_new_one_is_not_taken_and_the_key_is_counted_as_lost() {
        let t0 = Instant::now();
        let mut store = Store::new(LIMITS);
        for n in 0..64 {
            assert!(store.set_entry(place(&format!(r"\\srv{n}")), State::Stuck, 1));
        }
        assert!(!store.set_entry(place(r"\\new"), State::Stuck, 1));
        assert!(!store.make_room());
        let (row, ..) = started(begin(&mut store, "net-a", place(r"\\new"), t0));
        assert!(store.overran(row), "the helper is still marked as overrun");
        assert_eq!((store.stats().owed_lost, store.stats().scopes, store.stats().overruns), (1, 64, 1));
        // A patient or resting one makes room, a stuck one does not.
        assert!(store.set_entry(place(r"\\srv0"), State::Resting { until: at(t0, 9) }, 1));
        assert!(store.set_entry(place(r"\\new"), State::Stuck, 1));
        assert!(!store.standing.contains_key(&place(r"\\srv0")) && store.standing.len() == 64);
    }

    #[test]
    fn the_owed_list_of_a_scope_and_the_list_of_the_refused_stop_at_their_bounds() {
        let mut store = Store::new(LIMITS);
        let nas = place(r"\\nas");
        // A key owed to a scope that has no entry is lost, and counted.
        store.owe(&nas, "k");
        assert_eq!(store.owed_lost, 1);
        assert!(store.set_entry(nas.clone(), State::Stuck, 1));
        for n in 0..300 {
            store.owe(&nas, &format!("k{n}"));
        }
        let owed = owed_by(&store, &nas);
        assert_eq!(owed.len(), 256);
        assert_eq!((owed[0].as_str(), owed[255].as_str()), ("k0", "k255"), "the new key is not taken; the oldest is never pushed out");
        assert_eq!(store.owed_lost, 1 + 44);
        store.owe(&nas, "k0");
        assert_eq!(store.owed_lost, 45, "a key already there is not lost");
        for n in 0..600 {
            store.busy(&format!("b{n}"), Why::Total);
        }
        assert_eq!(store.busy_owed.len(), 512);
        assert_eq!((store.owed_lost, store.busy_skips), (45 + 88, 600));
        assert_eq!(store.stats().owed, 256);
        assert_eq!(store.stats().owed_lost, 133);
    }

    // The test words (development builds) --------------------------------------------------------------------

    #[cfg(debug_assertions)]
    #[test]
    fn the_test_words_are_found_in_a_key_or_in_its_path() {
        assert_eq!(hook_word("x-wowos-stall-y"), Some(Hook::Stall));
        assert_eq!(hook_word("wowos-late"), Some(Hook::Late));
        assert_eq!(hook_word(r"\\wowos-gone-1\share"), Some(Hook::Gone));
        assert_eq!(hook_word("wowos-stal"), None);
        assert_eq!(hook_word(""), None);
        assert_eq!(hook_of("plain", Some(r"C:\a\wowos-late.exe")), Some(Hook::Late));
        assert_eq!(hook_of("wowos-stall", Some(r"C:\a\wowos-late.exe")), Some(Hook::Stall), "the key first");
        assert_eq!(hook_of("plain", None), None);
        assert!(hooked("plain", Some("wowos-gone")) && !hooked("plain", Some("plain")));
        assert!(hooked_path(Some("wowos-gone")) && !hooked_path(Some("plain")) && !hooked_path(None));
        assert!(hooked_text("a wowos-stall b") && !hooked_text("a stall b"));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_test_stall_applies_only_when_it_is_set_to_a_number() {
        assert_eq!(stall_seconds(Some("30")), 30);
        assert_eq!(stall_seconds(Some(" 5 ")), 5);
        assert_eq!(stall_seconds(Some("soon")), 0);
        assert_eq!(stall_seconds(Some("-3")), 0);
        assert_eq!(stall_seconds(Some("")), 0);
        assert_eq!(stall_seconds(None), 0);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_hooked_key_or_path_never_reaches_windows_for_its_picture_or_for_its_place() {
        let known = Mutex::new(HashMap::new());
        let path_of: PathOf = Arc::new(|key| match key {
            "late-by-path" => Some(r"\\wowos-late-srv\share\a.exe".to_owned()),
            "gone-by-path" => Some(r"Z:\wowos-gone\a.exe".to_owned()),
            _ => None,
        });
        let began = Instant::now();
        // `wowos-late` finds a real picture that is made in code: Windows has none for a made-up name.
        for key in ["wowos-late-a", "late-by-path"] {
            let found = lookup_key(key, 32, AppIcons::Plain, &known, &path_of);
            assert!(found.real, "{key}");
            assert_eq!(&found.picture.bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        }
        for key in ["wowos-gone-a", "wowos-stall-a", "gone-by-path"] {
            let found = lookup_key(key, 32, AppIcons::Plain, &known, &path_of);
            assert!(!found.real && found.picture.stand_in, "{key}");
        }
        // The question whether a place answers, for a made-up server, is answered here and not by the network.
        assert!(!ask_place(r"\\wowos-stall-srv\share\a.exe"));
        assert!(!ask_place(r"\\wowos-gone-srv\share\a.exe"));
        assert!(ask_place(r"\\wowos-late-srv\share\a.exe"));
        assert!(began.elapsed() < Duration::from_secs(2), "nothing waited for a network");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_png_made_in_code_is_well_formed_from_its_signature_to_its_end() {
        // A table-driven checksum, made differently from the one under test.
        fn crc32(bytes: &[u8]) -> u32 {
            let table: Vec<u32> = (0..256u32).map(|n| (0..8).fold(n, |c, _| if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 })).collect();
            !bytes.iter().fold(0xffff_ffffu32, |c, b| table[((c ^ u32::from(*b)) & 0xff) as usize] ^ (c >> 8))
        }
        fn adler32(bytes: &[u8]) -> u32 {
            let (a, b) = bytes.iter().fold((1u64, 0u64), |(a, b), byte| {
                let a = (a + u64::from(*byte)) % 65521;
                (a, (b + a) % 65521)
            });
            ((b << 16) | a) as u32
        }
        for side in [1u32, 16, 200] {
            let colour = [0x3b, 0x82, 0xf6, 0xff];
            let bytes = tiny_png(side, colour);
            assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
            let mut chunks: Vec<([u8; 4], Vec<u8>)> = Vec::new();
            let mut pos = 8;
            while pos < bytes.len() {
                let length = u32::from_be_bytes(bytes[pos..pos + 4].try_into().expect("four bytes")) as usize;
                let body = &bytes[pos + 4..pos + 8 + length];
                let crc = u32::from_be_bytes(bytes[pos + 8 + length..pos + 12 + length].try_into().expect("four bytes"));
                assert_eq!(crc32(body), crc, "the checksum of a chunk");
                chunks.push((body[..4].try_into().expect("four bytes"), body[4..].to_vec()));
                pos += 12 + length;
            }
            assert_eq!(pos, bytes.len());
            assert_eq!(chunks.iter().map(|(kind, _)| *kind).collect::<Vec<_>>(), [*b"IHDR", *b"IDAT", *b"IEND"]);
            let mut header = Vec::new();
            header.extend_from_slice(&side.to_be_bytes());
            header.extend_from_slice(&side.to_be_bytes());
            header.extend_from_slice(&[8, 6, 0, 0, 0]);
            assert_eq!(chunks[0].1, header);
            assert!(chunks[2].1.is_empty());
            // The data: a zlib stream of stored blocks.
            let zlib = &chunks[1].1;
            assert_eq!((u32::from(zlib[0]) * 256 + u32::from(zlib[1])) % 31, 0, "a zlib header");
            let (mut raw, mut at_byte, mut last) = (Vec::new(), 2, false);
            while !last {
                last = zlib[at_byte] == 1;
                assert!(zlib[at_byte] <= 1, "stored blocks only");
                let len = u16::from_le_bytes([zlib[at_byte + 1], zlib[at_byte + 2]]);
                let not_len = u16::from_le_bytes([zlib[at_byte + 3], zlib[at_byte + 4]]);
                assert_eq!(len, !not_len);
                raw.extend_from_slice(&zlib[at_byte + 5..at_byte + 5 + usize::from(len)]);
                at_byte += 5 + usize::from(len);
            }
            assert_eq!(u32::from_be_bytes(zlib[at_byte..at_byte + 4].try_into().expect("four bytes")), adler32(&raw));
            assert_eq!(at_byte + 4, zlib.len());
            let row = 1 + 4 * side as usize;
            assert_eq!(raw.len(), row * side as usize);
            for line in raw.chunks(row) {
                assert_eq!(line[0], 0, "no filter");
                assert!(line[1..].chunks(4).all(|pixel| pixel == colour));
            }
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    #[ignore = "asks Windows"]
    fn live_the_png_made_in_code_is_one_that_windows_can_read() {
        use wowos_shell::imaging;
        let _com = ComGuard::apartment();
        let path = std::env::temp_dir().join(format!("wowos-tiny-png-test-{}.png", std::process::id()));
        std::fs::write(&path, tiny_png(16, [0x3b, 0x82, 0xf6, 0xff])).expect("a file in the temporary folder");
        let size = imaging::dimensions(&path.to_string_lossy());
        let _ = std::fs::remove_file(&path);
        assert_eq!(size.expect("Windows reads it"), (16, 16));
    }

    #[test]
    #[ignore = "asks Windows"]
    fn live_the_kinds_of_file_are_made_by_windows() {
        let _com = ComGuard::apartment();
        let known = Mutex::new(HashMap::new());
        for key in ["folder", "ext:txt", "ext:", "ext:zzzzunknown", "ext:Odd!"] {
            let found = make(key, 48, AppIcons::Plain, &known);
            assert!(found.real, "{key}");
            assert_eq!(found.picture.mime, "image/png");
            assert_eq!(&found.picture.bytes[..4], &[0x89, b'P', b'N', b'G'], "{key}");
        }
    }

    // The worker and its helpers, with lookups the test controls ------------------------------------------------

    /// Small numbers for a test to wait through. The rests are a fifth of a second, not a minute.
    const QUICK: Limits = Limits {
        lookup: Duration::from_millis(300),
        short_wait: Duration::from_millis(80),
        retry_after: Duration::from_millis(500),
        slow_for: Duration::from_millis(200),
        patient_for: Duration::from_millis(400),
        rest_cap: Duration::from_millis(800),
        tell_gap: Duration::from_millis(20),
        sweep_every: Duration::from_millis(50),
        class_for: Duration::from_secs(5),
        ceiling: 1 << 20,
        ..LIMITS
    };

    /// What the test's seams do, and what they saw.
    #[derive(Default)]
    struct Script {
        /// Keys whose lookup waits to be released: with a real picture (true) or without (false).
        held: Mutex<HashMap<String, Receiver<bool>>>,
        /// Keys whose lookup finds no picture at once.
        empty: Mutex<HashSet<String>>,
        /// Keys whose lookup takes this long first.
        slow: Mutex<HashMap<String, Duration>>,
        /// The keys looked up, in the order the lookups began.
        asked: Mutex<Vec<String>>,
        /// How many rows the store held when a lookup began (its own among them).
        rows_at_lookup: Mutex<Vec<usize>>,
        /// Whether a place answers when it is asked, and the paths it was asked about.
        place_answers: AtomicBool,
        places_asked: Mutex<Vec<String>>,
        /// The letters Windows was asked about, and whether that was on the worker's own thread.
        classes_asked: Mutex<Vec<(char, bool)>>,
        /// What was told, event by event.
        told: Mutex<Vec<Vec<String>>>,
        /// Whether the store's lock was free during each call that must not hold it.
        lock_free: Mutex<Vec<(&'static str, bool)>>,
        inner: OnceLock<Arc<Inner>>,
    }

    /// The rows the store holds, once its lock is free: a call that held it all the way through would
    /// never see this answered.
    fn rows_when_free(inner: &Inner) -> Option<usize> {
        for _ in 0..300 {
            if let Ok(store) = inner.store.try_lock() {
                return Some(store.helpers.len());
            }
            thread::sleep(Duration::from_millis(1));
        }
        None
    }

    fn lock_is_free(inner: &Inner) -> bool {
        rows_when_free(inner).is_some()
    }

    impl Script {
        fn saw_lock_free(&self, what: &'static str) {
            if let Some(inner) = self.inner.get() {
                let free = lock_is_free(inner);
                lock(&self.lock_free).push((what, free));
            }
        }

        fn told_count(&self) -> usize {
            lock(&self.told).len()
        }

        fn told_keys(&self) -> Vec<String> {
            lock(&self.told).iter().flatten().cloned().collect()
        }

        fn assert_no_lock_was_held(&self) {
            for (what, free) in lock(&self.lock_free).iter() {
                assert!(*free, "the store's lock was held during {what}");
            }
        }
    }

    /// Where a made-up key's program is: `net-<server>-<name>` is on a share of a server (three shares in
    /// turn), `drv-<letter>-<name>` is on a drive, `hooked-...` is under a test word on drive q, and any
    /// other key has no path.
    fn test_path(key: &str) -> Option<String> {
        if let Some(rest) = key.strip_prefix("net-") {
            let (server, name) = rest.split_once('-')?;
            return Some(format!(r"\\{server}\share{}\{name}.exe", name.len() % 3));
        }
        if let Some(rest) = key.strip_prefix("drv-") {
            let (letter, name) = rest.split_once('-')?;
            return Some(format!(r"{letter}:\apps\{name}.exe"));
        }
        key.starts_with("hooked-").then(|| r"Q:\wowos-stall\a.exe".to_owned())
    }

    fn seams(script: &Arc<Script>) -> Seams {
        let lookup: Lookup = {
            let script = script.clone();
            Arc::new(move |key: &str, _size: u32, look: AppIcons| {
                lock(&script.asked).push(key.to_owned());
                if let Some(inner) = script.inner.get() {
                    let rows = rows_when_free(inner).unwrap_or(usize::MAX);
                    lock(&script.rows_at_lookup).push(rows);
                }
                let gate = lock(&script.held).remove(key);
                let delay = lock(&script.slow).get(key).copied();
                if let Some(delay) = delay {
                    thread::sleep(delay);
                }
                let real = match gate {
                    // Until released, or until the sender is dropped.
                    Some(gate) => gate.recv().unwrap_or(false),
                    None => !lock(&script.empty).contains(key),
                };
                // The look is in the bytes, so that a test can tell which one it was given.
                let marker = if look == AppIcons::Shape { 2 } else { 1 };
                if real { Found { picture: png(vec![marker; 10]), real: true } } else { Found { picture: placeholder(), real: false } }
            })
        };
        let path_of: PathOf = Arc::new(|key: &str| test_path(key));
        let answers: Answers = {
            let script = script.clone();
            Arc::new(move |path: &str| {
                lock(&script.places_asked).push(path.to_owned());
                script.place_answers.load(Ordering::SeqCst)
            })
        };
        let drive_class: ClassOf = {
            let script = script.clone();
            Arc::new(move |letter: char| {
                lock(&script.classes_asked).push((letter, thread::current().name() == Some("wowos-icons")));
                script.saw_lock_free("a question about a drive");
                if letter == 'n' { DriveClass::MayNotAnswer } else { DriveClass::Local }
            })
        };
        let announce: Announce = {
            let script = script.clone();
            Arc::new(move |keys: Vec<String>| {
                script.saw_lock_free("a telling");
                lock(&script.told).push(keys);
            })
        };
        Seams { lookup, path_of, answers, drive_class, announce }
    }

    /// The inside of the icon server with no worker, for a test that makes the worker's turns itself.
    fn inner_without_worker(limits: Limits, script: &Arc<Script>) -> Arc<Inner> {
        let Seams { lookup, path_of, answers, drive_class, announce } = seams(script);
        let inner = Arc::new(Inner { store: Mutex::new(Store::new(limits)), lookup, path_of, answers, drive_class, announce });
        let _ = script.inner.set(inner.clone());
        inner
    }

    struct Rig {
        icons: Icons,
        script: Arc<Script>,
    }

    fn rig(limits: Limits) -> Rig {
        let script = Arc::new(Script::default());
        let icons = Icons::with(limits, seams(&script));
        let _ = script.inner.set(icons.inner.clone());
        Rig { icons, script }
    }

    /// What a page was answered with, and whether the store's lock was free while it was.
    struct Reply {
        picture: Arc<Picture>,
        keep: bool,
        lock_free: bool,
    }

    impl Rig {
        fn ask(&self, key: &str, size: u32) -> Receiver<Reply> {
            self.ask_as(key, size, AppIcons::Plain)
        }

        fn ask_as(&self, key: &str, size: u32, look: AppIcons) -> Receiver<Reply> {
            let (tx, rx) = mpsc::channel();
            let inner = self.icons.inner.clone();
            self.icons.get(key, size, look, move |picture, keep| {
                let _ = tx.send(Reply { picture, keep, lock_free: lock_is_free(&inner) });
            });
            rx
        }

        /// Holds the next lookup of `key` until the sender is used (true: a picture, false: none).
        fn hold(&self, key: &str) -> mpsc::Sender<bool> {
            let (tx, rx) = mpsc::channel();
            lock(&self.script.held).insert(key.to_owned(), rx);
            tx
        }
    }

    fn reply(rx: &Receiver<Reply>) -> Reply {
        rx.recv_timeout(Duration::from_secs(10)).expect("an answer within ten seconds")
    }

    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let by = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < by, "gave up waiting for {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_two_looks_of_an_app_are_two_lookups_and_two_pictures_and_any_other_key_has_one() {
        let rig = rig(QUICK);
        let shape = reply(&rig.ask_as("app-look", 64, AppIcons::Shape));
        let plain = reply(&rig.ask_as("app-look", 64, AppIcons::Plain));
        assert_eq!((shape.picture.bytes[0], plain.picture.bytes[0]), (2, 1), "each look has its own picture");
        assert!(shape.keep && plain.keep);
        // Each is kept for the session: asking again for either looks nothing up.
        assert_eq!(reply(&rig.ask_as("app-look", 64, AppIcons::Shape)).picture.bytes[0], 2);
        assert_eq!(reply(&rig.ask_as("app-look", 64, AppIcons::Plain)).picture.bytes[0], 1);
        assert_eq!(lock(&rig.script.asked).len(), 2);
        // A kind of file, the dock's own picture and a kept folder are one picture whichever look is asked, and are made in the usual one.
        for key in ["ext:txt", ICON_DOWNLOADS, "folder:0123"] {
            let first = reply(&rig.ask_as(key, 48, AppIcons::Shape));
            let second = reply(&rig.ask_as(key, 48, AppIcons::Plain));
            assert_eq!((first.picture.bytes[0], second.picture.bytes[0]), (1, 1), "{key}");
        }
        assert_eq!(lock(&rig.script.asked).len(), 5, "three more lookups, one for each of those keys, whichever look came first");
    }

    #[test]
    fn two_keys_of_one_dead_server_use_one_helper_and_the_other_keys_go_on() {
        let rig = rig(QUICK);
        let release = rig.hold("net-dead-a");
        let began = Instant::now();
        let first = reply(&rig.ask("net-dead-a", 64));
        assert!(first.picture.stand_in && !first.keep && first.lock_free);
        assert!(began.elapsed() >= QUICK.short_wait && began.elapsed() < Duration::from_secs(3), "the wait of a place, and no more");
        // The others of that server, whichever share, are answered before `get` returns.
        for key in ["net-dead-bb", "net-dead-ccc"] {
            let at_once = rig.ask(key, 64).try_recv().expect("answered at once");
            assert!(at_once.picture.stand_in && !at_once.keep && at_once.lock_free, "{key}");
        }
        let stats = rig.icons.stats();
        assert_eq!((stats.lookups, stats.helpers, stats.overruns, stats.slow_skips), (1, 1, 1, 2));
        assert_eq!((stats.stuck, stats.owed, stats.overdue), (1, 3, 1));
        // Another server, and a local key, are looked up as usual meanwhile.
        assert!(!reply(&rig.ask("net-live-d", 64)).picture.stand_in);
        assert!(!reply(&rig.ask("plain-e", 64)).picture.stand_in);
        assert_eq!(lock(&rig.script.asked).as_slice(), ["net-dead-a", "net-live-d", "plain-e"]);
        // While the helper waits, nothing is told.
        thread::sleep(QUICK.sweep_every * 4);
        assert_eq!(rig.script.told_count(), 0);
        // It ends with no picture, and the place does not answer: one rest, and then, with no request at
        // all, the keys that were owed are told, once.
        release.send(false).expect("the helper waits");
        wait_until("the owed keys to be told", || rig.script.told_count() == 1);
        assert_eq!(lock(&rig.script.told)[0], ["net-dead-a", "net-dead-bb", "net-dead-ccc"]);
        thread::sleep(QUICK.rest_cap);
        assert_eq!(rig.script.told_count(), 1, "once for a rest, and not otherwise");
        assert_eq!(rig.icons.stats().told, 3);
        assert_eq!(lock(&rig.script.places_asked).len(), 1, "the one question, by the helper that had no picture");
        rig.script.assert_no_lock_was_held();
    }

    #[test]
    fn a_place_that_comes_back_is_asked_as_usual_after_the_probe() {
        let rig = rig(QUICK);
        let release = rig.hold("net-dead-a");
        assert!(reply(&rig.ask("net-dead-a", 64)).picture.stand_in);
        release.send(false).expect("the helper waits");
        wait_until("the owed key to be told", || rig.script.told_count() == 1);
        // The rest is over: the next request is the probe, and this time the place answers.
        let probe = reply(&rig.ask("net-dead-b", 64));
        assert!(!probe.picture.stand_in && probe.keep);
        let stats = rig.icons.stats();
        assert_eq!((stats.scopes, stats.resting, stats.helpers), (0, 0, 0));
        assert!(!reply(&rig.ask("net-dead-c", 64)).picture.stand_in);
        assert_eq!(rig.icons.stats().lookups, 3);
    }

    #[test]
    fn the_pages_are_told_soon_after_the_network_came_back_however_long_the_rest_is() {
        let long = Duration::from_secs(600);
        let rig = rig(Limits { slow_for: long, rest_cap: long, sweep_every: Duration::from_secs(60), ..QUICK });
        let release = rig.hold("net-dead-a");
        assert!(reply(&rig.ask("net-dead-a", 64)).picture.stand_in);
        release.send(false).expect("the helper waits");
        wait_until("the place to rest", || rig.icons.stats().resting == 1);
        thread::sleep(QUICK.sweep_every * 2);
        assert_eq!(rig.script.told_count(), 0, "it rests for ten minutes");
        rig.icons.network_came();
        wait_until("the owed key to be told", || rig.script.told_count() == 1);
        assert_eq!(lock(&rig.script.told)[0], ["net-dead-a"]);
        // The probe: this time the server answers.
        let probe = reply(&rig.ask("net-dead-b", 64));
        assert!(!probe.picture.stand_in && probe.keep);
        assert_eq!(rig.icons.stats().scopes, 0);
        rig.script.assert_no_lock_was_held();
    }

    #[test]
    fn a_slow_place_that_answers_is_told_together_and_then_waited_for_with_patience() {
        let rig = rig(Limits { patient_for: Duration::from_millis(500), ..QUICK });
        let release = rig.hold("net-slow-a");
        assert!(reply(&rig.ask("net-slow-a", 64)).picture.stand_in);
        assert!(rig.ask("net-slow-bb", 64).try_recv().expect("at once").picture.stand_in);
        release.send(true).expect("the helper waits");
        wait_until("the owed keys to be told", || rig.script.told_count() == 1);
        assert_eq!(lock(&rig.script.told)[0], ["net-slow-a", "net-slow-bb"], "together");
        let stats = rig.icons.stats();
        assert_eq!((stats.patient, stats.stuck, stats.owed, stats.helpers), (1, 0, 0, 0));
        // The late picture is kept, for the page too.
        let kept = rig.ask("net-slow-a", 64).try_recv().expect("from the cache");
        assert!(!kept.picture.stand_in && kept.keep);
        // The next key of the place takes longer than a place is usually waited for, and less than
        // patience is: it is waited for.
        lock(&rig.script.slow).insert("net-slow-c".to_owned(), Duration::from_millis(150));
        assert!(!reply(&rig.ask("net-slow-c", 64)).picture.stand_in);
        // When the patience is over the entry is gone, and the short wait is the rule again.
        wait_until("the patient entry to go", || rig.icons.stats().scopes == 0);
        lock(&rig.script.slow).insert("net-slow-d".to_owned(), Duration::from_millis(150));
        assert!(reply(&rig.ask("net-slow-d", 64)).picture.stand_in);
    }

    #[test]
    fn the_class_of_a_drive_is_asked_by_the_worker_with_no_lock_held_and_not_again_soon() {
        let rig = rig(QUICK);
        assert!(!reply(&rig.ask("drv-n-a", 64)).picture.stand_in);
        assert!(!reply(&rig.ask("drv-n-b", 64)).picture.stand_in);
        assert!(!reply(&rig.ask("drv-l-c", 64)).picture.stand_in);
        assert!(!reply(&rig.ask("drv-l-d", 64)).picture.stand_in);
        assert_eq!(*lock(&rig.script.classes_asked), [('n', true), ('l', true)], "once for each letter, and on the worker's own thread");
        // A drive that may not answer is a place: waited for briefly, and its other keys answered at once.
        lock(&rig.script.slow).insert("drv-n-slow".to_owned(), Duration::from_millis(150));
        assert!(reply(&rig.ask("drv-n-slow", 64)).picture.stand_in);
        let other = rig.ask("drv-n-other", 64).try_recv().expect("at once");
        assert!(other.picture.stand_in && other.lock_free);
        // A local drive is waited for as any local program is.
        lock(&rig.script.slow).insert("drv-l-slow".to_owned(), Duration::from_millis(150));
        assert!(!reply(&rig.ask("drv-l-slow", 64)).picture.stand_in);
        assert_eq!(lock(&rig.script.classes_asked).len(), 2);
        rig.script.assert_no_lock_was_held();
        assert!(!lock(&rig.script.lock_free).is_empty());
    }

    #[test]
    fn a_drive_called_local_that_overran_is_asked_about_again() {
        let rig = rig(QUICK);
        let release = rig.hold("drv-l-a");
        assert!(reply(&rig.ask("drv-l-a", 64)).picture.stand_in, "waited for as a local program is, then a stand-in");
        assert_eq!(lock(&rig.script.classes_asked).len(), 1);
        assert_eq!(rig.icons.inner.with_store(|store| store.class_of('l')), None, "forgotten after the overrun");
        assert!(!reply(&rig.ask("drv-l-b", 64)).picture.stand_in);
        assert_eq!(lock(&rig.script.classes_asked).len(), 2, "so the next key of that drive asks Windows again");
        assert_eq!(rig.icons.inner.with_store(|store| store.class_of('l')), Some(DriveClass::Local));
        // And only its own key is stuck.
        assert_eq!((rig.icons.stats().stuck, rig.icons.stats().scopes), (1, 1));
        release.send(true).expect("the helper waits");
    }

    #[test]
    fn the_row_is_there_before_the_lookup_and_gone_before_the_worker_hears_of_the_end() {
        let rig = rig(QUICK);
        assert!(!reply(&rig.ask("plain-a", 64)).picture.stand_in);
        assert_eq!(*lock(&rig.script.rows_at_lookup), [1], "the row was in the store when the lookup began, and the lock was free");
        let stats = rig.icons.stats();
        assert_eq!((stats.helpers, stats.lookups, stats.cached), (0, 1, 1));
    }

    #[test]
    fn a_real_picture_may_be_kept_by_the_page_and_a_stand_in_may_not() {
        let rig = rig(QUICK);
        lock(&rig.script.empty).insert("plain-none".to_owned());
        let first = reply(&rig.ask("plain-a", 64));
        assert!(!first.picture.stand_in && first.keep && first.lock_free);
        let cached = rig.ask("plain-a", 64).try_recv().expect("from the cache");
        assert!(!cached.picture.stand_in && cached.keep);
        assert!(rig.ask("plain-a", 50).try_recv().is_ok(), "50 pixels is the 64 picture");
        let none = reply(&rig.ask("plain-none", 64));
        assert!(none.picture.stand_in && !none.keep && none.lock_free);
        let none_cached = rig.ask("plain-none", 64).try_recv().expect("from the cache");
        assert!(none_cached.picture.stand_in && !none_cached.keep);
        let grid = rig.ask(ICON_GRID, 64).try_recv().expect("at once");
        assert!(!grid.picture.stand_in && grid.keep);
        assert_eq!(rig.icons.stats().lookups, 2);
        // The stand-in is good for `retry_after`, and then the key is looked up again.
        thread::sleep(QUICK.retry_after + Duration::from_millis(100));
        reply(&rig.ask("plain-none", 64));
        assert_eq!(rig.icons.stats().lookups, 3);
        assert_eq!(lock(&rig.script.asked).iter().filter(|key| *key == "plain-none").count(), 2);
        rig.script.assert_no_lock_was_held();
    }

    #[test]
    fn a_lookup_that_cannot_have_a_helper_is_a_stand_in_at_once_and_told_when_one_ends() {
        let rig = rig(Limits { max_helpers: 2, lookup: Duration::from_millis(60), ..QUICK });
        let (release_a, release_b) = (rig.hold("plain-a"), rig.hold("plain-b"));
        assert!(reply(&rig.ask("plain-a", 64)).picture.stand_in);
        assert!(reply(&rig.ask("plain-b", 64)).picture.stand_in);
        assert_eq!(rig.icons.stats().helpers, 2);
        let refused = reply(&rig.ask("plain-c", 64));
        assert!(refused.picture.stand_in && !refused.keep);
        let stats = rig.icons.stats();
        assert_eq!((stats.busy_skips, stats.lookups), (1, 2));
        assert!(!lock(&rig.script.asked).iter().any(|key| key == "plain-c"), "nothing was started for it");
        // A helper ends: the refused key is told with what that helper owed, in one telling.
        release_a.send(true).expect("the helper waits");
        wait_until("the keys to be told", || rig.script.told_count() == 1);
        assert_eq!(lock(&rig.script.told)[0], ["plain-a", "plain-c"]);
        // Asked again, the key has its picture: when it is, and not at the first ask, which a machine that is busy answers a moment too late.
        wait_until("the key to have its picture", || !reply(&rig.ask("plain-c", 64)).picture.stand_in);
        release_b.send(true).expect("the helper waits");
    }

    #[test]
    fn the_sweep_runs_with_no_request_at_all() {
        let rig = rig(QUICK);
        let nas = place(r"\\nas");
        rig.icons.inner.with_store(|store| {
            assert!(store.set_entry(nas.clone(), State::Resting { until: Instant::now() + Duration::from_millis(100) }, 1));
            store.owe(&nas, "k1");
        });
        wait_until("the key to be told", || rig.script.told_count() == 1);
        assert_eq!(lock(&rig.script.told)[0], ["k1"]);
        rig.script.assert_no_lock_was_held();
    }

    #[test]
    fn a_hundred_and_thirty_keys_go_out_as_three_events_and_the_next_telling_waits_for_the_gap() {
        let script = Arc::new(Script::default());
        let inner = inner_without_worker(LIMITS, &script);
        inner.with_store(|store| {
            for n in 0..130 {
                store.tell_one(format!("k{n}"));
            }
        });
        let t0 = Instant::now();
        inner.turn(t0);
        let sizes: Vec<usize> = lock(&script.told).iter().map(Vec::len).collect();
        assert_eq!(sizes, [MOST_KEYS_IN_AN_EVENT, MOST_KEYS_IN_AN_EVENT, 2]);
        let all = script.told_keys();
        assert_eq!((all.len(), all[0].as_str(), all[129].as_str()), (130, "k0", "k129"), "in the order they became so");
        // More keys at once: not before the gap, and the worker is told how long to sleep.
        inner.with_store(|store| {
            for n in 0..3 {
                store.tell_one(format!("m{n}"));
            }
        });
        let wait = inner.turn(t0 + Duration::from_millis(100));
        assert_eq!(script.told_count(), 3);
        assert_eq!(wait, Duration::from_millis(400));
        inner.turn(t0 + Duration::from_millis(500));
        assert_eq!(script.told_count(), 4);
        assert_eq!(lock(&script.told)[3], ["m0", "m1", "m2"]);
        assert_eq!(lock(&inner.store).stats().told, 133);
        script.assert_no_lock_was_held();
        assert_eq!(lock(&script.lock_free).len(), 4, "every telling was made with the lock free");
    }

    #[test]
    fn the_guard_removes_the_row_of_a_thread_that_never_started_or_never_finished() {
        let script = Arc::new(Script::default());
        let inner = inner_without_worker(QUICK, &script);
        let (wake, queue) = mpsc::channel::<Item>();
        let make_row = |key: &str, scope: Scope| started(inner.with_store(|store| store.begin(key, &slot(key, 64), scope, Instant::now()))).0;
        let rows = || lock(&inner.store).helpers.len();
        // The thread was not started: the row goes with the closure and the guard in it.
        let row = make_row("plain-a", alone("plain-a"));
        assert_eq!(rows(), 1, "the row is there before any thread");
        drop(RowGuard { inner: inner.clone(), row, wake: wake.clone(), done: false });
        assert_eq!(rows(), 0);
        assert!(queue.try_recv().is_err(), "nothing for the worker to look at");
        // One the worker had stopped waiting for: its scope is let out of the stuck state, and the worker
        // is told, as the rest has keys owed.
        let row = make_row("net-a-x", place(r"\\nas"));
        assert!(inner.with_store(|store| store.overran(row)));
        drop(RowGuard { inner: inner.clone(), row, wake: wake.clone(), done: false });
        let stats = lock(&inner.store).stats();
        assert_eq!((stats.helpers, stats.stuck, stats.resting), (0, 0, 1));
        assert!(matches!(queue.try_recv(), Ok(Item::Wake)));
        // A guard whose helper finished its own hold does nothing.
        let row = make_row("plain-b", alone("plain-b"));
        drop(RowGuard { inner: inner.clone(), row, wake, done: true });
        assert_eq!(rows(), 1);
        assert!(queue.try_recv().is_err());
    }

    #[test]
    fn dropping_the_icons_ends_the_worker_and_a_timeout_does_not() {
        let Rig { icons, script: _script } = rig(QUICK);
        // Several sweeps go by with nothing to do: the worker is still there.
        thread::sleep(QUICK.sweep_every * 4);
        let worker = lock(&icons.worker).take().expect("a worker");
        assert!(!worker.is_finished());
        drop(icons);
        wait_until("the worker to end", || worker.is_finished());
        worker.join().expect("it ended on its own");
    }

    #[test]
    fn a_helper_still_waiting_keeps_the_worker_until_it_ends() {
        let rig = rig(QUICK);
        let release = rig.hold("plain-a");
        assert!(reply(&rig.ask("plain-a", 64)).picture.stand_in);
        let Rig { icons, script: _script } = rig;
        let worker = lock(&icons.worker).take().expect("a worker");
        drop(icons);
        thread::sleep(QUICK.sweep_every * 4);
        assert!(!worker.is_finished(), "the helper's way back to the queue is still open");
        release.send(true).expect("the helper waits");
        wait_until("the worker to end", || worker.is_finished());
        worker.join().expect("it ended on its own");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_path_with_a_test_word_is_a_place_and_windows_is_not_asked_about_its_drive() {
        let rig = rig(Limits { slow_for: Duration::from_secs(5), rest_cap: Duration::from_secs(10), ..QUICK });
        lock(&rig.script.empty).insert("hooked-a".to_owned());
        assert!(reply(&rig.ask("hooked-a", 64)).picture.stand_in);
        wait_until("the place to rest", || rig.icons.stats().resting == 1);
        let at_once = rig.ask("hooked-b", 64).try_recv().expect("the place is resting: at once");
        assert!(at_once.picture.stand_in);
        assert!(lock(&rig.script.classes_asked).is_empty(), "no question about the drive of a path that holds a test word");
        assert_eq!(rig.icons.stats().owed, 2);
    }

    #[test]
    #[ignore = "asks Windows"]
    fn live_the_real_server_answers_kinds_of_file_and_a_made_up_app() {
        let icons = Icons::start(Arc::new(Mutex::new(HashMap::new())), Arc::new(Mutex::new(HashMap::new())), Arc::new(|_| {}));
        let ask = |key: &str, size: u32| {
            let (tx, rx) = mpsc::channel();
            icons.get(key, size, AppIcons::Plain, move |picture, keep| {
                let _ = tx.send((picture, keep));
            });
            rx.recv_timeout(Duration::from_secs(20)).expect("an answer")
        };
        for key in ["folder", "ext:txt", "ext:"] {
            for size in [48, 256] {
                let (picture, keep) = ask(key, size);
                assert!(!picture.stand_in && keep, "{key} {size}");
                assert_eq!(&picture.bytes[..4], &[0x89, b'P', b'N', b'G']);
            }
        }
        let (picture, keep) = ask("Made.Up.App.Id", 48);
        assert!(picture.stand_in && !keep);
        let stats = icons.stats();
        assert_eq!((stats.stuck, stats.overruns), (0, 0));
    }
}
