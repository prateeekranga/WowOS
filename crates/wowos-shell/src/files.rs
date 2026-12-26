//! Files and folders, found by name in the index Windows already keeps.
//!
//! Windows Search (the `WSearch` service, catalog `SystemIndex`) crawls the person's folders in
//! the background and can answer "which names contain this text" in a few milliseconds. This
//! module asks it, so WowOS needs no index of its own and uses no memory or disk for one.
//!
//! # How it asks, and why
//!
//! Through the index's OLE DB provider (`Search.CollatorDSO`) with a Windows Search SQL
//! statement over `SystemIndex`, and not through the WinRT `Windows.Storage.Search` classes.
//! Both work from an ordinary desktop program. The WinRT route needs a starting folder per
//! query, so one query reaches one root (the profile, but not the shared data folder or another
//! drive); it builds a storage object for every hit; and its search filter is a free-text
//! language that cannot say "the name starts with". The SQL route reaches everything indexed
//! in one statement, reads four columns per row and can ask for names that start with the text
//! separately from names that merely contain it. It costs more unsafe code, kept in the `ole`
//! sub-module with every handle owned by a guard that frees it.
//!
//! # What the caller gets
//!
//! [`search`] needs no COM set-up from the caller. The work is done on a thread of its own
//! (`wowos-files`) that keeps one connection to the index between searches and ends itself after
//! two idle minutes. The Windows Search service can stall, and a call to it cannot be taken back,
//! so the caller stops waiting instead: a call blocks for up to [`WORST_CASE`] (900 ms for the
//! index plus 400 ms for the answer to come back) and no longer. Every wait in a call is a timed
//! one, counted from the start of the call. What no timer covers is taking the lock that guards the
//! worker and starting a thread, which wait for nothing in Windows. Two things follow.
//!
//! * **Never call [`search`] on the program's main thread** (a Tauri command written as a plain
//!   `fn` runs there), nor on any thread that has to stay responsive. Call it from a thread of
//!   its own, or from a command that moves the call to one.
//! * **One logical caller.** One search runs at a time. A call made while an earlier one is still
//!   running or waiting stops the earlier one at its next batch of rows, and the earlier one returns
//!   [`SearchError::Replaced`], whatever else it was about to say (its hits, a slow answer or a
//!   failure): a person who keeps typing never queues up work for words they have already changed.
//!   A search that has already read its last batch when the newer call is made is not recalled.
//!   Every call counts as the newest, also one with nothing to look for (the text was cleared) and
//!   one that is refused with `Busy` or `Unavailable`: what an older call is looking for is no
//!   longer what the person has typed, and the refusal tells the caller to ask again. That is right
//!   for one person typing in one box. Two callers that are not the same typing would cancel each
//!   other's searches, since the numbering of the calls is shared by the whole program.
//!
//! What a call returns:
//!
//! * `Ok(vec![])`: the text was empty or the limit zero, or the index answered and nothing was
//!   found in what could be read. An index that is still being built answers with what it has so
//!   far, which is the honest answer, so a half-built index shows up as an empty or short list
//!   and not as an error. A search that was cut short with nothing to show is never this: that is
//!   [`SearchError::TooSlow`].
//! * `Ok(hits)`: best matches first. If the index was slow, or there were too many matches to
//!   read them all, the list may be shorter than it could be or lack a better match: the search
//!   was cut short and not abandoned with nothing. The hits of a round that finished are kept for
//!   the caller. If a later round is still running when the caller's wait ends, or fails in
//!   Windows, the call returns those hits.
//! * `Err(`[`SearchError`]`)`, with a plain sentence for the person (`Display`), never a step name
//!   or a code:
//!   * `Replaced`: a newer call took over. The answer is not wanted; drop it without a word.
//!   * `Busy`: more calls are waiting than the queue holds (eight, besides the one running), or
//!     the index has stopped responding and three threads are already stuck in it, so no new one
//!     is started.
//!   * `TooSlow`: nothing came back in time: the search was cut short with no hits, the wait ran
//!     out with no hits, the call waited so long behind something slow that its time was up
//!     before it began, or the worker it needed went away until the time was up.
//!   * `Unavailable`: the index is not there to ask: the service is off, missing or still
//!     starting, it could not be reached, or the thread for the search could not be started.
//!   * `Failed`: the index was asked and refused or failed, or the worker failed unexpectedly
//!     (a panic, in a build that catches one) or kept going away while there was time.
//!
//! The steps and codes of a failure go to the log (`log::warn!`, the step and the code only; when
//! the service is simply off, `log::debug!`), never the text searched for, a name or a path.
//!
//! # How the worker keeps going
//!
//! * A worker thread that has been inside one job for ten seconds is given up on and replaced
//!   by a new one the next time a call is made. At most three threads are alive at once; with three
//!   alive and the current one stuck, calls get `Busy` until one comes back from Windows. A thread
//!   that has decided to end (idle for too long) says so before it lets go of its connection, which
//!   can block, and closes its queue at the same moment: a job handed to it in the instant before
//!   is dropped at once, so its caller looks again, and no later job is accepted.
//! * If Windows fails a search, it is run again, each step at most once and none after the search's
//!   time is up: without the list of places left out of the statement, if the statement had one
//!   (the index may refuse one of the paths; the filter below still removes them), and on a new
//!   connection, if the one in use was kept from an earlier search and at least 100 ms remain (the
//!   service may have been restarted since). Otherwise the connection is dropped and the failure
//!   returned. A round after the first that fails once hits were found returns those hits and
//!   drops the connection, since it cannot be told whether the connection or the statement was at
//!   fault.
//! * A panic ends the whole program in a release build (the workspace sets `panic = "abort"`);
//!   only debug and test builds catch one on the worker. Nothing relies on that. The module is kept
//!   free of anything that can panic on what the index returns: no `unwrap`, `expect`, unchecked
//!   indexing or slicing on values from the provider.
//!
//! # What is matched
//!
//! The name of a file as it is on disk, extension and all (`notes.txt`), and the name File
//! Explorer shows for it, which leaves out the extensions the person hides (`notes`) and may be
//! another word for a folder Windows names in the person's language. Typing the extension works.
//!
//! # What is left out
//!
//! Hidden, system and temporary items, program internals (`AppData`, the Windows and program
//! folders, `ProgramData`), version-control and package folders, and anything inside a tool
//! folder whose name is a dot and a word (`.vscode`, `.cargo`). See [`is_noise`].

use std::cmp::Reverse;
use std::collections::HashSet;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::core::Error;

use self::ole::{Connection, Phase, explain, log_failure};
use self::reader::{Limits, Read, ReadEnd};
use crate::com::ComGuard;

#[cfg(test)]
mod live;
mod ole;
mod reader;

// The public side -------------------------------------------------------------------------------

/// One file or folder the index knows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHit {
    /// A file: its real name with its extension (what the path ends in).
    /// A folder: the name File Explorer shows.
    pub name: String,
    /// The full path, for example `C:\Users\someone\Documents\notes.txt`.
    pub path: String,
    pub folder: bool,
    /// When it last changed, in seconds since 1 January 1970 (UTC). `None` if the index has no date.
    pub modified: Option<i64>,
    /// Lower-case extension without the dot (`pdf`), as Windows reads it: the text after the last
    /// dot, so a dot file such as `.gitignore` has the extension `gitignore` (and a file called
    /// `.bat` runs as a script, see `runs`). Empty for folders and for names with no dot, nothing
    /// after the last dot, a space after it, or more than 20 characters after it.
    pub ext: String,
    /// True when opening the item RUNS it instead of showing it (programs, installers, scripts,
    /// shortcuts and the like): its kind is on the list of kinds that run, or Windows itself counts
    /// the kind as dangerous (`AssocIsDangerous`, asked once for each kind). The program shows such a
    /// hit in its folder instead of opening it.
    pub runs: bool,
}

/// Why a call to [`search`] has no list to give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchError {
    /// A newer call took over. The answer is not wanted; the caller drops it without a word.
    Replaced,
    /// Too many calls are waiting, or the index has stopped responding and no more workers may start.
    Busy,
    /// Nothing came back in time.
    TooSlow,
    /// The index is not there to ask: the service is off, missing, or could not be reached.
    /// The text is a plain sentence for the person, with no codes in it.
    Unavailable(String),
    /// The index was asked and refused or failed. Same kind of text.
    Failed(String),
}

impl fmt::Display for SearchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Replaced => f.write_str("A newer search replaced this one."),
            Self::Busy => f.write_str("The file search is busy. Try again in a moment."),
            Self::TooSlow => f.write_str("Windows Search took too long to answer."),
            Self::Unavailable(text) | Self::Failed(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for SearchError {}

/// The most hits one call returns, whatever the caller asks for.
pub const MAX_LIMIT: usize = 50;

/// The longest a [`search`] call can take: the time the index is given plus a short grace for
/// the answer to travel back. See [`call`] for why no wait in a call can add up to more, and the
/// module notes for what is not covered (the lock of the pool and the start of a thread, which
/// wait for nothing in Windows).
pub const WORST_CASE: Duration = Timing::REAL.worst_case();

/// How much of the typed text is used. Anything longer is cut.
const MAX_QUERY_CHARS: usize = 100;
/// How many separate words are used. Further words are ignored.
const MAX_WORDS: usize = 6;
/// What the index is given to answer. At this point a search is cut short and returns what it has.
const SEARCH_BUDGET: Duration = Duration::from_millis(900);
/// The time allowed on top of the budget for the worker to hand the answer back.
const REPLY_GRACE: Duration = Duration::from_millis(400);
/// An idle worker lets go of its connection and ends after this long.
const IDLE_EXIT: Duration = Duration::from_secs(120);
/// A worker still inside one search after this long is given up on and replaced.
const STUCK_AFTER: Duration = Duration::from_secs(10);
/// The most rows one statement may hand over, noise included. Reading stops earlier, once enough
/// rows that are worth ranking have been seen, and in any case when the time is up.
///
/// Measured on a real index: reading costs about 45 microseconds for each row the index hands over
/// (the program's own share is about 3), so 10 000 rows are about 450 ms of the 900 the search has.
/// That is far more than the 3000 there were, enough to get past a few big tool folders, and it
/// still leaves time for the exact-name round after a first round that stopped at the cap. At
/// 20 000 the cap would be later than the deadline and never reached. On a machine on which rows
/// cost more than that, the cap is not reached in the time the first round has either, and the
/// round is stopped by [`EXACT_RESERVE`] instead: the exact-name round follows either way.
const MAX_ROWS_READ: usize = 10_000;
/// How many rows worth ranking an exact-name round asks for. The names it looks for are few.
const EXACT_ROWS_WANTED: usize = MAX_LIMIT;
/// Kept back from the first round for the exact-name round that may follow it. That round is what
/// keeps the exact name from being lost among its longer neighbours, and it needs a statement to
/// begin to answer (15 to 150 ms on a real index) and a few rows. Without a reserve it would have
/// nothing to run in whenever the first round is slow enough to read to the end of the job's time,
/// which is the case it exists for: on a machine on which a row costs twice what it was measured to
/// (a busy indexer, a scanner, a cold disk), 10 000 rows no longer fit in 900 ms.
const EXACT_RESERVE: Duration = Duration::from_millis(250);
/// The least time left at which an exact-name round is begun.
const EXACT_MIN: Duration = Duration::from_millis(30);

/// Finds files and folders whose name matches `query`, best matches first, at most `limit`
/// (and never more than [`MAX_LIMIT`]).
///
/// Matching is on the name, case-insensitive; every word of the query has to appear in it. The
/// name is the file's own (`notes.txt`, so a typed extension finds it) or the one File Explorer
/// shows for it (`notes`, or a folder's name in the person's language). A name that is the text
/// (with or without its extension), then one that starts with it, then one where each word starts
/// a word of the name, then one that merely contains it come first, and within each group shorter
/// names come before longer ones and newer before older.
///
/// Names that start with the text are asked for first. If there are more of them than can be read
/// (or enough to rank, or the time kept back for it has run out), the name that is exactly the text
/// is asked for on its own, so that it is never lost among its longer neighbours. Names that merely
/// contain the text are asked for only when every name that starts with it has been read and there
/// is still room in the list.
///
/// A query whose words are all a single letter finds only names that start with the first one:
/// looking for one letter inside every name takes the index half a second, and the next letter
/// typed narrows it for free.
///
/// An empty or blank query, or a limit of zero, returns an empty list without touching the index.
/// It is still a newer call than any that is running, which that one is told by `Replaced`.
///
/// **This call blocks**, for up to [`WORST_CASE`]. Never make it on the program's main thread
/// (a Tauri command written as a plain `fn` runs there), nor on any thread that must stay
/// responsive. And it assumes one logical caller: a newer call replaces an older one, so two
/// callers that are not the same person typing in the same box would cancel each other's searches.
/// See the module notes for what `Ok` and `Err` mean.
pub fn search(query: &str, limit: usize) -> Result<Vec<FileHit>, SearchError> {
    search_on(&POOL, query, limit, Timing::REAL)
}

/// [`search`] on a pool and with times of the caller's choosing, so the tests can have their own.
fn search_on(pool: &Pool, query: &str, limit: usize, timing: Timing) -> Result<Vec<FileHit>, SearchError> {
    let words = query_words(query);
    if words.is_empty() || limit == 0 {
        // Nothing to look for, but the person has changed the text (cleared the box, say): a search
        // for the old text that is still running is no longer wanted. No worker is started for this.
        let _ = pool.ticket();
        return Ok(Vec::new());
    }
    call(pool, &words, limit.min(MAX_LIMIT), timing)
}

/// Starts connecting to the index in the background, so the first [`search`] after it is as
/// quick as the later ones. Returns at once; does nothing if the index is not there, or if the
/// index has stopped responding and no more threads may be started.
pub fn warm_up() {
    POOL.warm();
}

/// The words a query is matched by: lower case, at most [`MAX_WORDS`] of them, each different.
///
/// The text is cut at [`MAX_QUERY_CHARS`] first. Control characters, the characters a Windows
/// file name cannot contain (`\ / : * ? " < > |`) and the invisible ones that come with pasted text
/// (zero-width space, soft hyphen, word joiner, byte order mark) only separate words, since no
/// name has them. Letters are lower-cased one at a time, see [`fold`]. The interface can use the
/// same words to highlight what matched.
pub fn query_words(query: &str) -> Vec<String> {
    let spaced: String = query
        .chars()
        .take(MAX_QUERY_CHARS)
        .map(|c| if c.is_control() || NOT_IN_NAMES.contains(&c) || INVISIBLE.contains(&c) { ' ' } else { c })
        .collect();
    let mut words: Vec<String> = Vec::new();
    for word in spaced.split_whitespace() {
        let word = fold(word);
        if !words.contains(&word) {
            words.push(word);
        }
        if words.len() == MAX_WORDS {
            break;
        }
    }
    words
}

/// Characters Windows does not allow in a file name.
const NOT_IN_NAMES: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

/// Characters that print as nothing but are not white space: the zero-width space, the soft
/// hyphen, the word joiner and the byte order mark. Text pasted from a web page or a document
/// carries them; no file name does, so they separate words like a space does.
const INVISIBLE: &[char] = &['\u{200B}', '\u{00AD}', '\u{2060}', '\u{FEFF}'];

/// Lower case, one character at a time and without looking at the characters around it. The text
/// sent to the index and the names compared with it in the ranking go through this one mapping.
///
/// Not `str::to_lowercase`: that one has a context rule (a capital sigma at the end of a word
/// becomes the final form), which makes the text the person typed differ from the same letters in
/// the middle of a name. A capital I with a dot becomes what `char::to_lowercase` gives for it, an
/// `i` and a combining dot. No accent, width or other folding is done here; the index is left to
/// match as it does, and a hit that this comparison cannot see is still ranked (see [`tier`]).
fn fold(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

// The query language ----------------------------------------------------------------------------

/// Makes one word safe to put between quotes after `LIKE` in a Windows Search SQL statement.
///
/// Inside the quotes the language knows one special character, the quote itself, which is written
/// twice to mean itself. `LIKE` adds three more: `%` and `_` stand for any text and any single
/// character, and `[` opens a set of characters. The language has no `ESCAPE` clause; the way to
/// mean one of those literally is to put it in a set of its own, `[%]`, `[_]`, `[[]`.
fn like_literal(word: &str) -> String {
    let mut out = String::with_capacity(word.len() + 8);
    for c in word.chars() {
        match c {
            '\'' => out.push_str("''"),
            '%' | '_' | '[' => {
                out.push('[');
                out.push(c);
                out.push(']');
            }
            _ => out.push(c),
        }
    }
    out
}

/// The questions put to the index, one statement each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Round {
    /// The first word starts the name, the others are somewhere in it.
    Prefix,
    /// The name is the whole text (the words with one space between), with or without an extension.
    Exact,
    /// Every word is somewhere in the name.
    Contains,
}

/// The statement for one round of searching.
///
/// `excluded` is the output of [`exclusion_clause`]: places the index is told not to look in at all.
/// Each word is tested against the file's own name (`System.FileName`, with its extension) and the
/// name File Explorer shows (`System.ItemNameDisplay`, which leaves out the extensions the person
/// hides): `notes.txt` is found by typing either. In the prefix round the first word has to start
/// the name, which the index answers from its sorted names almost at once; in the contains round
/// the words only have to appear. The exact round asks for the words joined by one space, as a
/// file name with or without an extension and as a display name; it uses `LIKE` with the escaping
/// of [`like_literal`] and not `=`, since a bracket set means nothing after `=`. `top` caps the
/// rows the index hands over. `SCOPE='file:'` limits the search to files and folders, and with it
/// the index can use its path table.
fn build_sql(words: &[String], excluded: &str, round: Round, top: usize) -> String {
    let mut sql = format!(
        "SELECT TOP {top} System.ItemNameDisplay, System.ItemPathDisplay, System.FileAttributes, System.DateModified \
         FROM SystemIndex WHERE SCOPE='file:'{excluded}"
    );
    if round == Round::Exact {
        let phrase = like_literal(&words.join(" "));
        sql.push_str(&format!(" AND (System.FileName LIKE '{phrase}' OR System.FileName LIKE '{phrase}.%' OR System.ItemNameDisplay LIKE '{phrase}')"));
        return sql;
    }
    for (i, word) in words.iter().enumerate() {
        let literal = like_literal(word);
        let pattern = if round == Round::Prefix && i == 0 { format!("{literal}%") } else { format!("%{literal}%") };
        sql.push_str(&format!(" AND (System.FileName LIKE '{pattern}' OR System.ItemNameDisplay LIKE '{pattern}')"));
    }
    sql
}

// Places the index is not asked about --------------------------------------------------------------

/// The most places left out of a statement, so that it stays short.
const MAX_EXCLUDED_PLACES: usize = 48;

/// ` AND NOT SCOPE='file:...'` for each place, which tells the index to leave that folder and
/// everything under it out of the answer.
///
/// [`is_noise`] throws such hits away after the fact, but the index hands over only a sample of
/// the matches (the first few rows it finds, in no useful order). On a machine that has been used
/// for programming most of a sample can be program data and tool folders, and the hits the person
/// wanted would never be in it. Leaving the big, certain places out of the statement keeps the
/// sample made of things worth ranking. A place with a quote in its path (a user called O'Brien)
/// has the quote doubled like any other text in the statement.
///
/// A place with a `#` or a `%` in its path, or with U+FFFD (what a name that is not text becomes
/// when it is turned into a string), is not put in the statement at all. The index might read the
/// first two as part of an address (the start of a fragment, an escape) and U+FFFD matches no
/// name, so such a place could only make the statement fail or do nothing. It is left to
/// [`is_noise`] after the fact. (On the index this was measured on, statements with each of them
/// ran; this is insurance, and [`run_job`] has the other: it runs a failed search again without
/// any place left out.)
fn exclusion_clause(places: &[String]) -> String {
    let mut clause = String::new();
    for place in places.iter().take(MAX_EXCLUDED_PLACES) {
        let place = place.trim().trim_end_matches(['\\', '/']);
        if place.is_empty() || place.chars().any(|c| c.is_control() || matches!(c, '#' | '%' | '\u{FFFD}')) {
            continue;
        }
        let scope = place.replace('\\', "/").replace('\'', "''");
        clause.push_str(&format!(" AND NOT SCOPE='file:{scope}'"));
    }
    clause
}

/// The places to leave out for this person: Windows, the program folders, `ProgramData`, their
/// `AppData`, and the folders at the top of their profile that are tool folders by the dot rule of
/// [`is_noise`]: a dot directly followed by a letter or a digit, no space in the name (`.cargo`,
/// `.vscode` and the like, which tools fill with thousands of files). A folder such as
/// `.NET Projects` is the person's own and is not left out here, as it is not by the filter. Only
/// the names of folders at the top of the profile are read, and none of them leaves this function
/// except inside the statement sent to the index.
fn excluded_places() -> Vec<String> {
    let mut places = Vec::new();
    for variable in ["WINDIR", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"] {
        if let Some(path) = std::env::var_os(variable) {
            places.push(path.to_string_lossy().into_owned());
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let profile = std::path::PathBuf::from(profile);
        places.push(profile.join("AppData").to_string_lossy().into_owned());
        if let Ok(entries) = std::fs::read_dir(&profile) {
            let mut dotted: Vec<String> = entries
                .flatten()
                .filter(|entry| is_top_level_tool_folder(&entry.file_name().to_string_lossy(), entry.file_type().is_ok_and(|kind| kind.is_dir())))
                .map(|entry| entry.path().to_string_lossy().into_owned())
                .collect();
            dotted.sort();
            places.extend(dotted);
        }
    }
    places
}

/// Whether an entry at the top of the profile is a tool folder to be left out of the statement:
/// a folder, and one that [`is_tool_dot_folder`] says is a tool's. The same test as the filter's,
/// so that what the index is not asked about and what the filter would keep never disagree.
fn is_top_level_tool_folder(name: &str, is_dir: bool) -> bool {
    is_dir && is_tool_dot_folder(name)
}

// What nobody means ----------------------------------------------------------------------------

const ATTRIBUTE_HIDDEN: u32 = 0x2;
const ATTRIBUTE_SYSTEM: u32 = 0x4;
const ATTRIBUTE_DIRECTORY: u32 = 0x10;
const ATTRIBUTE_TEMPORARY: u32 = 0x100;

/// Names of files that exist only for the system or for another program's bookkeeping.
const NOISE_NAMES: &[&str] = &["desktop.ini", "thumbs.db", "ehthumbs.db", ".ds_store"];
/// Endings of files that are leftovers: temporary files and downloads that never finished, and the
/// connectors Windows keeps to its own search folders.
const NOISE_ENDINGS: &[&str] = &[".tmp", ".temp", ".crdownload", ".partial", ".part", ".searchconnector-ms"];
/// Folders (and files) with these names, anywhere in a path, hold program internals or leftovers.
///
/// Not the generic `temp`, `tmp`, `cache` and `caches`: people keep their own folders of those
/// names. The real temporary and cache places of Windows and of programs are under `AppData`,
/// `Windows` and `ProgramData`, which are left out already, and the statement leaves them out too.
const NOISE_FOLDERS: &[&str] = &[
    "appdata",
    "node_modules",
    "__pycache__",
    "site-packages",
    ".git",
    ".svn",
    ".hg",
    "$recycle.bin",
    "system volume information",
    "windows.old",
];
/// Folders at the top of a drive that belong to Windows and to installed programs.
const NOISE_TOP_LEVEL: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "windowsapps",
    "recovery",
    "perflogs",
    "msocache",
    "$windows.~bt",
    "$windows.~ws",
];

/// Whether an index entry is something nobody means when they search for a file, even though its
/// name matches: hidden, system and temporary items, program internals and leftovers.
///
/// The first three kinds are known from the attributes. The rest from the name and the path. `name`
/// is the file's real name (see [`RawHit::shown_name`]), since the name the index shows lacks the
/// extensions the person hides.
///
/// Anything inside a folder whose name is a dot followed directly by a letter or digit and has
/// no space in it (`.vscode`, `.cargo`, `.idea`, `.github`) is tool configuration and is left out
/// too; such a folder can still be found itself. A person's own folder called `.dotfiles` is left
/// out with them, which is the price of telling the two apart by name alone; `...And Justice for
/// All` and `.NET Projects` are kept. For a network path the server and the share are not folders
/// and are not tested; the share takes the place of the drive.
pub(crate) fn is_noise(name: &str, path: &str, attributes: u32) -> bool {
    if is_leftover(name, attributes) {
        return true;
    }
    let parts = place_parts(path);
    if parts.first().is_some_and(|top| NOISE_TOP_LEVEL.iter().any(|noise| top.eq_ignore_ascii_case(noise))) {
        return true;
    }
    if parts.iter().any(|part| NOISE_FOLDERS.iter().any(|noise| part.eq_ignore_ascii_case(noise))) {
        return true;
    }
    let folders = parts.len().saturating_sub(1);
    parts.iter().take(folders).any(|part| is_tool_dot_folder(part))
}

/// Whether the contents of something with these attributes are fetched only when they are read, from the cloud or from an archive.
pub(crate) fn is_elsewhere(attributes: u32) -> bool {
    attributes & (0x1000 | 0x4_0000 | 0x40_0000) != 0
}

/// Whether an item's own name and attributes say that nobody means it, wherever it is: it is hidden, the system's, temporary, another
/// program's bookkeeping, or a download that has not finished.
pub(crate) fn is_leftover(name: &str, attributes: u32) -> bool {
    attributes & (ATTRIBUTE_HIDDEN | ATTRIBUTE_SYSTEM | ATTRIBUTE_TEMPORARY) != 0
        || NOISE_NAMES.iter().any(|noise| name.eq_ignore_ascii_case(noise))
        || starts_with_ignore_case(name, "~$")
        || starts_with_ignore_case(name, ".~lock.")
        || NOISE_ENDINGS.iter().any(|ending| ends_with_ignore_case(name, ending))
}

/// The folders of a path and its last part, in order, leaving out the drive (`C:`) or, for a
/// network path (`\\server\share\...`), the server and the share, which are not folder names.
fn place_parts(path: &str) -> Vec<&str> {
    let network = path.starts_with("\\\\") || path.starts_with("//");
    let parts: Vec<&str> = path.split(['\\', '/']).filter(|part| !part.is_empty()).collect();
    let skip = if network { 2 } else { usize::from(parts.first().is_some_and(|part| part.ends_with(':'))) };
    parts.into_iter().skip(skip).collect()
}

/// A folder name that is a dot followed directly by a letter or a digit, with no space in it.
fn is_tool_dot_folder(part: &str) -> bool {
    let mut chars = part.chars();
    chars.next() == Some('.') && chars.next().is_some_and(char::is_alphanumeric) && !part.contains(char::is_whitespace)
}

fn starts_with_ignore_case(text: &str, start: &str) -> bool {
    text.get(..start.len()).is_some_and(|head| head.eq_ignore_ascii_case(start))
}

fn ends_with_ignore_case(text: &str, end: &str) -> bool {
    text.len().checked_sub(end.len()).and_then(|cut| text.get(cut..)).is_some_and(|tail| tail.eq_ignore_ascii_case(end))
}

// Names and extensions ---------------------------------------------------------------------------

/// The longest extension there is taken to be, in characters. The longest Windows itself has is
/// `searchconnector-ms`, 18.
const MAX_EXTENSION_CHARS: usize = 20;

/// The text after the last dot of a file's name, when it can be an extension: something is there,
/// no space is in it and it is not long. The case is as in the name.
fn raw_extension(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() && ext.chars().count() <= MAX_EXTENSION_CHARS && !ext.contains(char::is_whitespace) => ext,
        _ => "",
    }
}

/// The lower-case extension of a file name without the dot, or nothing. As Windows reads it: a name
/// that is only a dot and a word (`.gitignore`) has the extension `gitignore`.
fn extension_of(name: &str) -> String {
    fold(raw_extension(name))
}

/// The extension of the item at this path, lower case and without the dot.
pub(crate) fn extension_of_path(path: &str) -> String {
    extension_of(last_component(path))
}

/// The name without its extension. A name that is only a dot and a word (`.gitignore`) is
/// left as it is: there is nothing before the dot to call the name.
fn without_extension(name: &str) -> &str {
    let ext = raw_extension(name);
    match name.len().checked_sub(ext.len() + 1) {
        Some(cut) if !ext.is_empty() && cut > 0 => name.get(..cut).unwrap_or(name),
        _ => name,
    }
}

/// What the last part of a path is: the name of the item as it is on disk.
fn last_component(path: &str) -> &str {
    path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or("")
}

/// Extensions of items that RUN when they are opened instead of being shown: programs,
/// installers, scripts, shortcuts, registry files and the like. Lower case, no dot.
const RUNS_EXTENSIONS: &[&str] = &[
    "exe",
    "com",
    "scr",
    "pif",
    "cpl",
    "msc",
    "msi",
    "msp",
    "mst",
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "appinstaller",
    "bat",
    "cmd",
    "ps1",
    "psm1",
    "psd1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "wsc",
    "sct",
    "hta",
    "jar",
    "py",
    "pyw",
    "pyz",
    "rb",
    "pl",
    "sh",
    "lnk",
    "url",
    "website",
    "scf",
    "reg",
    "inf",
    "application",
    "appref-ms",
    "gadget",
    "chm",
    "hlp",
    "xbap",
    "diagcab",
    "settingcontent-ms",
    "library-ms",
    "search-ms",
    "searchconnector-ms",
    // Opening these starts a program all the same, or changes the desktop (a theme) or the machine
    // (an update, a sandbox, a remote session).
    "ahk",
    "au3",
    "theme",
    "themepack",
    "deskthemepack",
    "msu",
    "wsb",
    "rdp",
    "ps1xml",
    "psc1",
    "xll",
    "vb",
    "ws",
    "mde",
    "accde",
    "ade",
    "adp",
    "job",
    "air",
    "desklink",
    "mapimail",
    // A disk picture is put into the computer as a drive, and a provisioning package changes its settings.
    "iso",
    "img",
    "vhd",
    "vhdx",
    "ppkg",
    // Add-ins and queries of Office, and older forms that carry a program or fetch one.
    "wll",
    "xla",
    "xlam",
    "ppa",
    "ppam",
    "vsto",
    "iqy",
    "oqy",
    "rqy",
    "dqy",
    "jnlp",
    "shs",
    "shb",
];

/// The most extensions whose answer from Windows is kept. A person's files hold a few dozen kinds; past
/// this the list starts again, which only costs a question.
const MOST_ASKED: usize = 512;

/// What Windows said about extensions, so that each is asked about once: whether it counts a file of that
/// kind as one that may do harm when opened. A small map behind a lock, and the lock is never held across
/// the question.
struct Asked {
    answers: Mutex<std::collections::HashMap<String, bool>>,
}

impl Asked {
    fn new() -> Asked {
        Asked { answers: Mutex::new(std::collections::HashMap::new()) }
    }

    /// The answer for `ext`: from the map when it was asked before, else from `ask` (once, and kept).
    /// `ask` gives `None` when Windows cannot be asked, and that is not kept: the list alone decides, and
    /// a later call may ask again.
    fn dangerous(&self, ext: &str, ask: impl FnOnce(&str) -> Option<bool>) -> bool {
        if let Some(known) = self.answers.lock().unwrap_or_else(PoisonError::into_inner).get(ext) {
            return *known;
        }
        let Some(answer) = ask(ext) else { return false };
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        if answers.len() >= MOST_ASKED {
            answers.clear();
        }
        answers.insert(ext.to_owned(), answer);
        answer
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.answers.lock().unwrap_or_else(PoisonError::into_inner).len()
    }
}

static ASKED: LazyLock<Asked> = LazyLock::new(Asked::new);

/// Whether an extension is one Windows can be asked about: lower case letters and digits and `_ + -`, no
/// longer than an extension is taken to be. Anything else is no extension of a program, and is not
/// put to Windows (the question reads the registry under that name).
fn askable(ext: &str) -> bool {
    !ext.is_empty() && ext.chars().count() <= MAX_EXTENSION_CHARS && ext.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '+' | '-'))
}

/// Asks Windows (`AssocIsDangerous` of shlwapi) whether it counts files of the kind `ext` (lower case, no
/// dot) as dangerous: those it warns about before they are opened from a download. `None` when the
/// extension cannot be asked about. The call has no error to give: for a kind Windows does not know it
/// says no, and then the list alone decides.
fn windows_says_dangerous(ext: &str) -> Option<bool> {
    if !askable(ext) {
        return None;
    }
    let dotted = windows::core::HSTRING::from(format!(".{ext}"));
    // SAFETY: `dotted` is a valid, NUL-ended wide string that lives until after the call; the call only
    // reads the registry.
    Some(unsafe { windows::Win32::UI::Shell::AssocIsDangerous(&dotted) }.as_bool())
}

/// What the program asks Windows: the real question.
#[cfg(not(test))]
fn ask_windows(ext: &str) -> Option<bool> {
    windows_says_dangerous(ext)
}

/// This crate's own tests must give the same answers on every machine, so none is answered by the
/// registry of the one it runs on; the live test asks the real question by name.
#[cfg(test)]
fn ask_windows(_ext: &str) -> Option<bool> {
    None
}

/// Whether opening a file of the kind `ext` (lower case, no dot) RUNS it instead of showing it: the
/// extension is on the list above, or Windows itself counts the kind as dangerous. The one rule behind
/// `FileHit::runs` and behind the second look the program takes at a path when it is about to be opened.
fn runs_by_extension(ext: &str) -> bool {
    RUNS_EXTENSIONS.contains(&ext) || (!ext.is_empty() && ASKED.dangerous(ext, ask_windows))
}

/// Whether opening the item at `path` would run it, by the extension as it is read from the path now
/// (the text after the last dot of its last part, lower case), with the same rule that sets
/// [`FileHit::runs`]. The program asks this again when something is about to be opened, so that a hit
/// whose kind was judged otherwise is still shown in its folder and never started.
pub fn path_runs(path: &str) -> bool {
    runs_by_extension(&extension_of_path(path))
}

/// The item at `path`, of which nothing else is known, as one that the index has.
pub fn hit_at(path: &str, folder: bool) -> FileHit {
    hit(last_component(path).to_owned(), path.to_owned(), folder, None)
}

/// An item that was found by looking into its folder, as one that the index has.
pub(crate) fn hit(name: String, path: String, folder: bool, modified: Option<i64>) -> FileHit {
    let ext = if folder { String::new() } else { extension_of(&name) };
    FileHit { runs: runs_by_extension(&ext), name, path, folder, modified, ext }
}

// Ranking ---------------------------------------------------------------------------------------

/// How well a name fits the query. Earlier is better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tier {
    /// The name, with or without its extension, is the text.
    Exact,
    /// The name starts with the first word (and holds the others).
    Prefix,
    /// Each word starts a word of the name: after a space, dash, dot or underscore.
    WordStart,
    /// The words are somewhere inside the name. Also a name where our own comparison does not see
    /// them: the index vouched for it, perhaps because it is more forgiving than we are about
    /// accents, so it is not put below the names we can see them in.
    Contains,
}

/// How well `name` fits the words. `strip_extension` is true for the real name of a file, whose
/// extension is not part of what the person means (`notes` is `notes.txt`); a folder's name and the
/// name the index shows for a file have no extension to take off.
pub(crate) fn tier(name: &str, words: &[String], strip_extension: bool) -> Tier {
    let Some(first) = words.first() else { return Tier::Contains };
    let name = fold(name);
    let phrase = words.join(" ");
    if name == phrase || (strip_extension && without_extension(&name) == phrase) {
        return Tier::Exact;
    }
    if !words.iter().all(|word| name.contains(word.as_str())) {
        return Tier::Contains;
    }
    if name.starts_with(first.as_str()) {
        Tier::Prefix
    } else if words.iter().all(|word| starts_a_word(&name, word)) {
        Tier::WordStart
    } else {
        Tier::Contains
    }
}

/// Whether `word` occurs in `name` at the start or just after a character that is not a letter
/// or digit.
fn starts_a_word(name: &str, word: &str) -> bool {
    name.match_indices(word).any(|(at, _)| at == 0 || name.get(..at).and_then(|before| before.chars().next_back()).is_some_and(|c| !c.is_alphanumeric()))
}

/// One row as the index returned it, before anything is filtered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RawHit {
    /// `System.ItemNameDisplay`: the name File Explorer shows.
    pub name: String,
    /// `System.ItemPathDisplay`: the full path, which ends in the item's name on disk.
    pub path: String,
    pub attributes: u32,
    pub modified: Option<i64>,
}

impl RawHit {
    fn is_folder(&self) -> bool {
        self.attributes & ATTRIBUTE_DIRECTORY != 0
    }

    /// The name the rules and the ranking go by. For a file, its real name with the extension, the
    /// last part of its path (the name File Explorer shows leaves out the extensions the person
    /// hides). For a folder, the name File Explorer shows.
    fn shown_name(&self) -> &str {
        if self.is_folder() {
            return &self.name;
        }
        match last_component(&self.path) {
            "" => &self.name,
            real => real,
        }
    }
}

/// How well a row fits the words: the better of the names it has. For a file, its real name
/// (extension taken off for the exact match) and the one File Explorer shows; for a folder, the
/// one File Explorer shows and the one on disk, which differ for folders Windows names in the
/// person's language.
fn tier_of(hit: &RawHit, words: &[String]) -> Tier {
    let name = hit.shown_name();
    let mut best = tier(name, words, !hit.is_folder());
    if hit.name != name {
        best = best.min(tier(&hit.name, words, false));
    }
    if hit.is_folder() {
        let on_disk = last_component(&hit.path);
        if !on_disk.is_empty() && on_disk != name {
            best = best.min(tier(on_disk, words, false));
        }
    }
    best
}

/// Drops what nobody means and the same path seen twice, orders what is left best first and keeps
/// `limit` of it. See [`tier_of`] for how a row is ranked.
pub(crate) fn rank(raw: Vec<RawHit>, words: &[String], limit: usize) -> Vec<FileHit> {
    rank_with(raw, words, limit, &runs_by_extension)
}

/// [`rank`] with the rule for what runs given, so that a test can have its own second opinion.
fn rank_with(raw: Vec<RawHit>, words: &[String], limit: usize, runs_of: &dyn Fn(&str) -> bool) -> Vec<FileHit> {
    let mut seen = HashSet::new();
    let mut keyed: Vec<(Tier, usize, Reverse<Option<i64>>, String, FileHit)> = raw
        .into_iter()
        .filter(|hit| !hit.name.is_empty() && !hit.path.is_empty() && !is_noise(hit.shown_name(), &hit.path, hit.attributes))
        .filter(|hit| seen.insert(fold(&hit.path)))
        .map(|hit| {
            let folder = hit.is_folder();
            let best = tier_of(&hit, words);
            let name = hit.shown_name().to_string();
            let lower = fold(&name);
            let ext = if folder { String::new() } else { extension_of(&name) };
            let hit = FileHit { name, path: hit.path, folder, modified: hit.modified, ext, runs: false };
            (best, lower.chars().count(), Reverse(hit.modified), lower, hit)
        })
        .collect();
    keyed.sort_by(|a, b| (a.0, a.1, &a.2, &a.3).cmp(&(b.0, b.1, &b.2, &b.3)));
    // Whether a hit runs is judged for the hits that are kept and not for the thousands of rows that were
    // read: Windows is asked about each kind once (its answers are kept), and a folder is no kind of file.
    keyed
        .into_iter()
        .take(limit)
        .map(|(.., mut hit)| {
            hit.runs = !hit.folder && runs_of(&hit.ext);
            hit
        })
        .collect()
}

/// Windows file times count 100-nanosecond steps from 1 January 1601. Unix times count seconds
/// from 1970. Zero and anything before 1970 mean "no date".
pub(crate) fn filetime_to_unix(filetime: u64) -> Option<i64> {
    const SECONDS_1601_TO_1970: u64 = 11_644_473_600;
    let seconds = (filetime / 10_000_000).checked_sub(SECONDS_1601_TO_1970)?;
    i64::try_from(seconds).ok().filter(|&s| s > 0)
}

// The call ----------------------------------------------------------------------------------------

/// The time one call is given, as constants for the program and as small numbers for the tests of
/// the waiting rules.
#[derive(Clone, Copy)]
struct Timing {
    /// What the index is given to answer.
    budget: Duration,
    /// On top of the budget, for the worker to hand the answer back.
    grace: Duration,
}

impl Timing {
    const REAL: Timing = Timing { budget: SEARCH_BUDGET, grace: REPLY_GRACE };

    const fn worst_case(self) -> Duration {
        self.budget.saturating_add(self.grace)
    }
}

/// The hits of the rounds of one call that have finished, shared between the call and the worker:
/// the best list so far, which the call returns if its wait runs out before the worker is done.
type Partial = Mutex<Option<Vec<FileHit>>>;

/// A call's place in the order of calls. It is overtaken when a later call has taken a higher
/// number, and its answer would only be thrown away, so it is not finished.
#[derive(Clone)]
struct Ticket {
    number: u64,
    newest: Arc<AtomicU64>,
}

impl Ticket {
    fn overtaken(&self) -> bool {
        self.newest.load(Ordering::SeqCst) != self.number
    }
}

/// The text of the one failure that is neither slowness nor Windows: the worker went away every
/// time the call looked for it.
const STOPPED: &str = "The file search stopped unexpectedly.";
/// The text for a worker thread that could not be started.
const NOT_STARTED: &str = "The file search could not be started.";

/// One call to [`search`], with its own clock and, in the tests, its own pool and its own times.
///
/// Every wait here is `recv_timeout(worst case - time since the start of the call)`, from the one
/// start taken first, so the waits can not add up to more than the worst case (see [`WORST_CASE`]):
///
/// * `Pool::submit` takes the lock of the pool, makes a thread if there is none and puts the job
///   in a queue with `try_send`. None of that waits for Windows or for the worker, and the lock
///   is held by others only for the same few steps. Its time is part of the call's time, as the
///   waits that follow it are shortened by it.
/// * The wait for the answer ends with the answer, with the worker going away, or at the worst
///   case, whichever is first. It does not depend on what the worker is doing: it may be stuck
///   inside Windows, and the call still returns on time.
/// * A call that finds its worker gone looks again, but only while the budget lasts and at most
///   [`MAX_ATTEMPTS`] times in all. A call that finds the budget used up says `TooSlow` (or
///   returns the hits of the rounds that finished) and does not look for another worker.
/// * The lock of the shared list of hits is held by the worker only to put a list in it.
fn call(pool: &Pool, words: &[String], limit: usize, timing: Timing) -> Result<Vec<FileHit>, SearchError> {
    let started = Instant::now();
    let ticket = pool.ticket();
    let partial: Arc<Partial> = Arc::default();
    let mut attempts = 0;
    loop {
        attempts += 1;
        let (reply, answer) = mpsc::sync_channel(1);
        let job = Job { words: words.to_vec(), limit, deadline: started + timing.budget, ticket: ticket.clone(), partial: Arc::clone(&partial), reply };
        pool.submit(Message::Search(job))?;
        match answer.recv_timeout(timing.worst_case().saturating_sub(started.elapsed())) {
            // What a replaced call was about to say (a failure, "too slow") is not wanted any more
            // than its list: the worker decides this too, but a newer call can come at any moment
            // up to here, and a connection that took long to make can end a job `TooSlow` after the
            // call was replaced. A list that the worker finished is not recalled (see the module notes).
            Ok(Err(_)) if ticket.overtaken() => return Err(SearchError::Replaced),
            Ok(result) => return result,
            Err(RecvTimeoutError::Timeout) => return when_late(&partial, &ticket),
            // The worker went away with the job: it ended by itself (idle, say) between being found
            // and being used. Another is started, if there is still time for it to do anything.
            Err(RecvTimeoutError::Disconnected) => {
                if ticket.overtaken() {
                    return Err(SearchError::Replaced);
                }
                if started.elapsed() >= timing.budget {
                    return when_late(&partial, &ticket);
                }
                if attempts >= MAX_ATTEMPTS {
                    log::warn!("file search: the worker went away {attempts} times in a row with the job; giving up");
                    return Err(SearchError::Failed(STOPPED.to_string()));
                }
            }
        }
    }
}

/// What a call returns when its time is up and the worker has not answered: the hits of the rounds
/// that finished, if there are any, and otherwise `TooSlow`. A call that a newer one has replaced in
/// the meantime says so instead: its hits are for words the person has changed.
fn when_late(partial: &Partial, ticket: &Ticket) -> Result<Vec<FileHit>, SearchError> {
    if ticket.overtaken() {
        return Err(SearchError::Replaced);
    }
    let hits = lock(partial).take();
    match hits {
        Some(hits) if !hits.is_empty() => Ok(hits),
        _ => Err(SearchError::TooSlow),
    }
}

/// How many times one call looks for a worker that turns out to be gone. Time is the limit that
/// counts (see [`call`]); this one only keeps a worker that dies at once from being started over
/// and over for as long as that takes.
const MAX_ATTEMPTS: usize = 3;

// The worker ------------------------------------------------------------------------------------

/// One search, as the worker receives it.
struct Job {
    words: Vec<String>,
    limit: usize,
    /// When the index has had long enough. A job picked up after it is answered `TooSlow` without
    /// asking the index anything: it waited behind something slow.
    deadline: Instant,
    /// Its place in the order of calls.
    ticket: Ticket,
    /// Where the worker leaves the best list so far for the caller to take.
    partial: Arc<Partial>,
    reply: SyncSender<Result<Vec<FileHit>, SearchError>>,
}

enum Message {
    Search(Job),
    /// Only connect, so the next search finds the connection ready.
    Warm,
}

/// What a worker thread and the code that uses it both look at.
#[derive(Default)]
struct Shared {
    /// When the job in hand began, or `None` between jobs.
    busy_since: Mutex<Option<Instant>>,
    /// Set by the worker once it has decided to end (it was idle for too long, or nobody is left
    /// to send it work), before it lets go of its connection: letting go can take a long time when
    /// the service is wedged, and until it is done nothing else would say that this worker is not
    /// to be given any more work.
    ending: AtomicBool,
}

struct Worker {
    jobs: SyncSender<Message>,
    shared: Arc<Shared>,
}

impl Worker {
    fn is_ending(&self) -> bool {
        self.shared.ending.load(Ordering::SeqCst)
    }

    fn is_stuck(&self, after: Duration) -> bool {
        lock(&self.shared.busy_since).is_some_and(|since| since.elapsed() > after)
    }
}

/// Counts a worker thread as alive from before it is started until its thread function has
/// returned. It is moved into the closure of the thread, which drops it last of everything the
/// thread owns, or drops it unused if the thread could not be started.
struct AliveGuard(Arc<AtomicUsize>);

impl AliveGuard {
    fn new(count: &Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(Arc::clone(count))
    }
}

impl Drop for AliveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What a worker thread runs: the messages it is sent, and what it shares with the pool.
type Start = dyn Fn(Receiver<Message>, Arc<Shared>) + Send + Sync;

/// The worker thread, and the rules for starting, using and replacing it.
struct Pool {
    slot: Mutex<Option<Worker>>,
    /// How many worker threads are alive: the one in the slot and those given up on that have not
    /// come back from Windows yet.
    alive: Arc<AtomicUsize>,
    start: Arc<Start>,
    /// A worker inside one job for this long is given up on and replaced.
    stuck_after: Duration,
    /// The number of the newest call.
    newest: Arc<AtomicU64>,
    /// Set once the log has said that no more threads are started because too many are stuck, so a
    /// search on every keystroke does not write a line each. Cleared when a call finds room again.
    cap_logged: AtomicBool,
}

impl Pool {
    fn new(start: impl Fn(Receiver<Message>, Arc<Shared>) + Send + Sync + 'static, stuck_after: Duration) -> Self {
        Self {
            slot: Mutex::new(None),
            alive: Arc::new(AtomicUsize::new(0)),
            start: Arc::new(start),
            stuck_after,
            newest: Arc::new(AtomicU64::new(0)),
            cap_logged: AtomicBool::new(false),
        }
    }

    /// Takes the next number for a call. From now on every older call is overtaken.
    fn ticket(&self) -> Ticket {
        let number = self.newest.fetch_add(1, Ordering::SeqCst) + 1;
        Ticket { number, newest: Arc::clone(&self.newest) }
    }

    /// Asks for a connection to be made in the background. An answer of `Busy` (or any other) is
    /// of no interest: the next search starts the connection itself.
    fn warm(&self) {
        let _ = self.submit(Message::Warm);
    }

    fn spawn(&self) -> Result<Worker, SearchError> {
        // Room for a few waiting jobs. Those that a newer search has overtaken are answered in a
        // moment each, so the queue only fills when callers pile up faster than that.
        let (jobs, inbox) = mpsc::sync_channel(8);
        let shared = Arc::new(Shared::default());
        // Counted before the thread starts, so the count is never too low. The guard goes into the
        // closure of the thread: it is dropped with it when the thread has returned, or at once if
        // the thread could not be started.
        let alive = AliveGuard::new(&self.alive);
        let start = Arc::clone(&self.start);
        let thread_shared = Arc::clone(&shared);
        thread::Builder::new()
            .name("wowos-files".into())
            .spawn(move || {
                // Declared first, so dropped last: the thread is alive until it has let go of everything.
                let _alive = alive;
                (*start)(inbox, thread_shared);
            })
            .map_err(|error| {
                log::warn!("file search: a worker thread could not be started (operating system error {:?})", error.raw_os_error());
                SearchError::Unavailable(NOT_STARTED.to_string())
            })?;
        Ok(Worker { jobs, shared })
    }

    /// Hands a message to the worker, starting a worker if there is none, or if the one in the slot
    /// is ending or stuck.
    ///
    /// A worker that has been inside Windows for ten seconds is not coming back soon. It is left
    /// to finish (or not) on its own and a new one takes over, but never more than
    /// [`MAX_LIVE_WORKERS`] threads at once: when that many are alive, nothing new is started, the
    /// one in the slot (stuck as it may be) stays there, and the answer is `Busy`. It serves again
    /// by itself when its call comes back from Windows.
    fn submit(&self, mut message: Message) -> Result<(), SearchError> {
        let mut slot = lock(&self.slot);
        if self.alive.load(Ordering::SeqCst) < MAX_LIVE_WORKERS {
            self.cap_logged.store(false, Ordering::SeqCst);
        }
        for _ in 0..2 {
            let ending = slot.as_ref().is_some_and(Worker::is_ending);
            let stuck = slot.as_ref().is_some_and(|worker| worker.is_stuck(self.stuck_after));
            if slot.is_none() || ending || stuck {
                let alive = self.alive.load(Ordering::SeqCst);
                if alive >= MAX_LIVE_WORKERS {
                    // Said once for as long as it lasts: it is what a report of "busy" needs to be explained by.
                    if !self.cap_logged.swap(true, Ordering::SeqCst) {
                        log::warn!("file search: {alive} worker threads are stuck inside Windows, so no new one is started and searches are refused until one comes back");
                    }
                    return Err(SearchError::Busy);
                }
                if stuck {
                    log::warn!("file search: giving up on a worker that has been inside Windows for over {:?}; {alive} worker threads are alive", self.stuck_after);
                }
                *slot = Some(self.spawn()?);
            }
            let Some(worker) = slot.as_ref() else { break };
            match worker.jobs.try_send(message) {
                Ok(()) => return Ok(()),
                Err(TrySendError::Full(_)) => return Err(SearchError::Busy),
                Err(TrySendError::Disconnected(back)) => {
                    // The worker ended by itself (idle, or after a failure). Start another.
                    message = back;
                    *slot = None;
                }
            }
        }
        log::warn!("file search: a worker that had just been started went away before it took the job");
        Err(SearchError::Unavailable(NOT_STARTED.to_string()))
    }
}

/// How many worker threads may be alive at once, the one in use and those left behind inside a
/// call to Windows that has not come back.
const MAX_LIVE_WORKERS: usize = 3;

/// The pool of the program: the thread named `wowos-files`.
static POOL: LazyLock<Pool> = LazyLock::new(|| Pool::new(worker_main, STUCK_AFTER));

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The thread function of the worker of the program.
fn worker_main(inbox: Receiver<Message>, shared: Arc<Shared>) {
    // Declared first so it is dropped last: the connection must go before COM does.
    let _com = ComGuard::multithreaded();
    worker_loop(inbox, &shared, &open_session, IDLE_EXIT);
}

/// What the worker does with its messages: one at a time, keeping the session between them. Ends
/// when nobody is left to send it work or after `idle` without any, and lets go of the session
/// (the connection) as it returns.
///
/// It takes the queue by value so that it can close it, see below.
fn worker_loop<I: Index>(inbox: Receiver<Message>, shared: &Shared, open: Opener<'_, I>, idle: Duration) {
    let mut session: Option<Session<I>> = None;
    while let Ok(message) = inbox.recv_timeout(idle) {
        *lock(&shared.busy_since) = Some(Instant::now());
        serve(message, &mut session, open);
        *lock(&shared.busy_since) = None;
    }
    // Both before `session` is let go of, which is when this function returns and which can take a
    // long time when the service is wedged. Marked ending, so that no call picks this worker any
    // more; and the queue closed, so that a job handed over in the instant between the last wait and
    // the mark is dropped now (its caller sees the worker go and looks again) instead of sitting
    // here until the connection is gone, and a job sent later is refused at once.
    shared.ending.store(true, Ordering::SeqCst);
    drop(inbox);
}

/// What the worker keeps between searches: the connection, and the statement text that leaves
/// out the places nobody searches (worked out once, when the connection is made, and cleared if
/// the index refuses it).
struct Session<I = Connection> {
    index: I,
    excluded: String,
}

/// Makes a session, for a worker that has none.
type Opener<'a, I> = &'a dyn Fn() -> Result<Session<I>, SearchError>;

fn open_session() -> Result<Session, SearchError> {
    Ok(Session { index: Connection::open()?, excluded: exclusion_clause(&excluded_places()) })
}

/// Does what one message asks, and answers a search whatever happens to it.
fn serve<I: Index>(message: Message, session: &mut Option<Session<I>>, open: Opener<'_, I>) {
    // A panic is caught here only in builds that unwind (debug and test). The release profile sets
    // `panic = "abort"`, so there a panic ends the whole program and nothing may rely on this. What
    // keeps the module safe is that nothing in it can panic on what the index returns: no `unwrap`,
    // `expect`, unchecked indexing or slicing on provider values.
    match message {
        Message::Warm => {
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                if session.is_none() {
                    *session = open().ok();
                }
            }));
            if outcome.is_err() {
                *session = None;
            }
        }
        Message::Search(job) => {
            let result = if job.ticket.overtaken() {
                // Whether or not it is also late: a replaced call says so and nothing else.
                Err(SearchError::Replaced)
            } else if Instant::now() >= job.deadline {
                // The caller is still waiting (it gives up later than the job's time), so it is told.
                Err(SearchError::TooSlow)
            } else {
                catch_unwind(AssertUnwindSafe(|| run_job(session, &job, open))).unwrap_or_else(|_| {
                    *session = None;
                    Err(SearchError::Failed("The file search failed unexpectedly.".to_string()))
                })
            };
            let _ = job.reply.send(result);
        }
    }
}

/// Runs one search on the worker's session, making the session first if there is none.
///
/// When Windows fails the search there is one ladder, each step taken at most once and none
/// started after the job's time is up:
///
/// 1. If the statement carried the list of places to leave out, the list is cleared for the rest of
///    this session and the search is run again on the same session. (The index may refuse one of the
///    paths. [`is_noise`] still sets those places aside afterwards.)
/// 2. Otherwise, if the session was kept from an earlier search and at least [`RECONNECT_MIN`]
///    remains, it is dropped (the service may have been restarted since), a new one is made and the
///    search is run again.
/// 3. Otherwise the session is dropped, so the next search starts clean, and the failure is returned.
///
/// The steps are the job's, and an unanswered Windows call inside one of them cannot be taken back:
/// the caller does not wait for it (see [`call`]).
fn run_job<I: Index>(session: &mut Option<Session<I>>, job: &Job, open: Opener<'_, I>) -> Result<Vec<FileHit>, SearchError> {
    let overtaken = || job.ticket.overtaken();
    let kept = session.is_some();
    let (mut places_cleared, mut reconnected) = (false, false);
    loop {
        if overtaken() {
            return Err(SearchError::Replaced);
        }
        if session.is_none() {
            if Instant::now() >= job.deadline {
                return Err(SearchError::TooSlow);
            }
            // A call replaced while the connection was being made does not report that it failed.
            *session = Some(open().map_err(|error| if overtaken() { SearchError::Replaced } else { error })?);
        }
        // Making the connection takes time too.
        if Instant::now() >= job.deadline {
            return Err(SearchError::TooSlow);
        }
        let Some(current) = session.as_ref() else { return Err(SearchError::Unavailable(NOT_STARTED.to_string())) };
        match search_index(&current.index, &current.excluded, &job.words, job.limit, job.deadline, &overtaken, &job.partial) {
            Ok(found) => {
                if found.drop_session {
                    *session = None;
                }
                return Ok(found.hits);
            }
            // Neither of these says anything against the connection, which is kept.
            Err(Failure::Overtaken) => return Err(SearchError::Replaced),
            Err(Failure::TooSlow) => return Err(SearchError::TooSlow),
            Err(Failure::Windows(error)) => {
                let remaining = job.deadline.saturating_duration_since(Instant::now());
                if !places_cleared && !remaining.is_zero() && !current.excluded.is_empty() {
                    log_failure(&error);
                    if let Some(current) = session.as_mut() {
                        current.excluded.clear();
                    }
                    places_cleared = true;
                    continue;
                }
                if kept && !reconnected && remaining >= RECONNECT_MIN {
                    log_failure(&error);
                    *session = None;
                    reconnected = true;
                    continue;
                }
                *session = None;
                return Err(explain(&error, Phase::Asking));
            }
        }
    }
}

/// A kept connection that fails is replaced by a new one, and the search run again, only if at
/// least this long remains of the job's time.
const RECONNECT_MIN: Duration = Duration::from_millis(100);

#[derive(Debug)]
enum Failure {
    TooSlow,
    /// A newer search has been asked for; this one's answer is no longer wanted.
    Overtaken,
    Windows(Error),
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Windows(error)
    }
}

/// The answer of [`search_index`].
#[derive(Debug)]
struct Found {
    hits: Vec<FileHit>,
    /// A round after the first failed in Windows and the hits of the earlier rounds were returned
    /// instead. It cannot be told whether the connection or the statement was at fault, so the
    /// session is dropped and the next search makes a new one.
    drop_session: bool,
}

/// What the rounds ask of the index: run a statement and read its rows. The real one is a
/// connection; the tests have their own, which hand over rows from a list.
trait Index {
    fn run(&self, round: Round, sql: &str, limits: &Limits, stop: &dyn Fn() -> bool) -> Result<Read, Error>;
}

impl Index for Connection {
    fn run(&self, _round: Round, sql: &str, limits: &Limits, stop: &dyn Fn() -> bool) -> Result<Read, Error> {
        self.query(sql, limits, stop)
    }
}

/// How many rows worth ranking to read from a round before stopping. More than `limit`, because the
/// best of them is not necessarily the first the index finds; the deadline bounds the time it takes.
///
/// Not up to 1000: where noise comes in clusters, keeping 1000 rows took 520 to 610 ms on a real
/// index (12 800 rows read), most of the budget. 200 to 400 rows are a few dozen milliseconds, and
/// the exact name is asked for on its own anyway, so the rows read only have to be a fair sample.
fn rows_wanted(limit: usize) -> usize {
    limit.saturating_mul(20).clamp(200, 400)
}

/// Leaves `hits` where the caller can take them if its wait runs out. Nothing is left for an empty
/// list: the caller's own answer for that is `TooSlow`.
fn keep(partial: &Partial, hits: &[FileHit]) {
    if !hits.is_empty() {
        let copy = hits.to_vec();
        *lock(partial) = Some(copy);
    }
}

/// What a round after the first that failed in Windows comes to. The hits of the rounds before it
/// are good, and are the answer; with none, the failure is the answer.
fn after_a_failed_round(failure: Failure, hits: Vec<FileHit>) -> Result<Found, Failure> {
    match failure {
        Failure::Windows(error) if !hits.is_empty() => {
            log_failure(&error);
            Ok(Found { hits, drop_session: true })
        }
        other => Err(other),
    }
}

/// The rounds of searching.
///
/// 1. Names that start with the text. Rows are read until `rows_wanted` are kept, the rows run
///    out, the statement's row cap is reached or the time is up.
/// 2. If that stopped with rows left unread (enough kept, or the cap), the name that is exactly the
///    text is asked for on its own. There is no `ORDER BY` and the index hands rows over in the
///    order of its own tables, so without this the exact name could be among the rows never read.
/// 3. Names that merely contain the text, only when every name that starts with it was read, the
///    list still has room, a word is long enough to be worth looking for inside names and there is
///    time. A first round that stopped at the cap does not go on to this one: it would start at the
///    same head and read the same rows again.
///
/// A search cut short (time or cap) with nothing to show is `TooSlow`, never an empty answer.
///
/// The first round is not given all of the time: [`EXACT_RESERVE`] is kept back from it, so that a
/// first round that is slow (a big index, a busy machine, so many rows of noise that neither enough
/// good ones nor the cap come in time) still leaves room for the exact-name round, which is asked
/// for just so that the exact name is never lost among its neighbours. A first round that the
/// reserve stopped is followed by the exact round (if [`EXACT_MIN`] is left) and, like one that
/// reached the cap, not by the contains round. A job with less than twice the reserve left to begin
/// with keeps all of it for the first round.
///
/// Before a round that follows another, the hits so far are left in `partial` for the caller. If a
/// later round fails in Windows after hits were found, those hits are the answer (see [`Found`]). A
/// round that fails because the call was replaced meanwhile is `Overtaken`, not a failure.
fn search_index(
    index: &dyn Index,
    excluded: &str,
    words: &[String],
    limit: usize,
    deadline: Instant,
    overtaken: &dyn Fn() -> bool,
    partial: &Partial,
) -> Result<Found, Failure> {
    if overtaken() {
        return Err(Failure::Overtaken);
    }
    // A statement that fails after the call was replaced is not a failure of the index to report:
    // nobody wants its answer, and no step of the ladder is to be spent on it.
    let round = |round: Round, want: usize, until: Instant| -> Result<Read, Failure> {
        let sql = build_sql(words, excluded, round, MAX_ROWS_READ);
        let limits = Limits { deadline: until, want, cap: MAX_ROWS_READ };
        let read = index.run(round, &sql, &limits, overtaken).map_err(|error| if overtaken() { Failure::Overtaken } else { Failure::Windows(error) })?;
        if read.end == ReadEnd::Stopped || overtaken() { Err(Failure::Overtaken) } else { Ok(read) }
    };
    let want = rows_wanted(limit);
    let first_until = if deadline.saturating_duration_since(Instant::now()) >= EXACT_RESERVE * 2 { deadline.checked_sub(EXACT_RESERVE).unwrap_or(deadline) } else { deadline };
    let first = round(Round::Prefix, want, first_until)?;
    let first_end = first.end;
    // Stopped by the reserve and not by the end of the job's time: there is time for the exact round.
    let reserve_used = first_end == ReadEnd::Deadline && Instant::now() < deadline;
    let mut cut_short = matches!(first_end, ReadEnd::Deadline | ReadEnd::Capped);
    let mut raw = first.rows;
    let mut hits = rank(raw.clone(), words, limit);
    if matches!(first_end, ReadEnd::Enough | ReadEnd::Capped) || reserve_used {
        keep(partial, &hits);
        // A statement cannot be taken back once it is running and takes 15 to 150 ms to begin to
        // answer, so one begun with less than that left would only be answered after the time is up.
        if deadline.saturating_duration_since(Instant::now()) >= EXACT_MIN {
            match round(Round::Exact, EXACT_ROWS_WANTED, deadline) {
                Ok(exact) => {
                    cut_short |= matches!(exact.end, ReadEnd::Deadline | ReadEnd::Capped);
                    raw.extend(exact.rows);
                    hits = rank(raw.clone(), words, limit);
                }
                Err(failure) => return after_a_failed_round(failure, hits),
            }
        } else {
            cut_short = true;
        }
    }
    // Looking for a one-letter word inside names makes the index read nearly every name, which takes
    // half a second or more. Such a query is answered by names that start with it, and the next
    // letter typed makes the wider search affordable.
    let worth_widening = words.iter().any(|word| word.chars().count() >= 2);
    if first_end == ReadEnd::Exhausted && hits.len() < limit && worth_widening {
        keep(partial, &hits);
        if Instant::now() < deadline {
            match round(Round::Contains, want, deadline) {
                Ok(more) => {
                    cut_short |= matches!(more.end, ReadEnd::Deadline | ReadEnd::Capped);
                    raw.extend(more.rows);
                    hits = rank(raw, words, limit);
                }
                Err(failure) => return after_a_failed_round(failure, hits),
            }
        } else {
            // The round that was due had no time left, so what is here is only part of the answer.
            cut_short = true;
        }
    }
    if hits.is_empty() && cut_short { Err(Failure::TooSlow) } else { Ok(Found { hits, drop_session: false }) }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod worker_tests;
