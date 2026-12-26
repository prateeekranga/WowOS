//! Files and folders found by name, for Search: asking, keeping what was found, and opening it.
//!
//! The library module `files` asks Windows' own index. Its `search` blocks for up to 1.3 seconds and
//! assumes ONE caller, whose every call replaces a running one. So the page does not call it: the page
//! leaves a numbered request (`find_files`, a command that only puts it in a one-place mailbox and
//! returns) and ONE thread of ours, `wowos-find`, takes the newest request, searches, and tells the Search
//! page what it found in an event (`search://files`) that carries the request's number and text back, so
//! that an answer for words the person has changed is known for what it is.
//!
//! What was found is kept here, as a numbered SET: the newest only. The page never sends a path; it sends
//! (set, row) and the program looks the hit up in its own list, so that a page cannot make the program
//! open anything it was not shown. The set is thrown away when a newer answer is sent (also an empty or a
//! failed one), when Search is dismissed, and when finding files is turned off.
//!
//! Nothing here logs a query, a name or a path: counts and kinds only.

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

use wowos_shell::files::{self, FileHit, SearchError};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::opener::{Job, Outcome, Refused};
use crate::store::{Shared, lock};

/// How many rows Search shows for files.
pub const MOST_HITS: usize = 5;

/// How many characters of a query are used. A longer text is cut.
const MOST_QUERY_CHARS: usize = 256;

/// The fewest characters (after trimming) that are looked for.
const LEAST_QUERY_CHARS: usize = 2;

/// The longest an extension is taken to be, as in the library and in the icon keys.
const MOST_EXT_CHARS: usize = 20;

// What the page is told -------------------------------------------------------------------------------------

/// Why an answer has no rows to show, in the words the page has strings for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    Busy,
    Slow,
    Unavailable,
    Failed,
    Off,
}

impl Note {
    fn word(self) -> &'static str {
        match self {
            Note::Busy => "busy",
            Note::Slow => "slow",
            Note::Unavailable => "unavailable",
            Note::Failed => "failed",
            Note::Off => "off",
        }
    }
}

/// The word for the report: the note of the last answer, or `none`.
fn note_word(code: u8) -> &'static str {
    match code {
        1 => Note::Busy.word(),
        2 => Note::Slow.word(),
        3 => Note::Unavailable.word(),
        4 => Note::Failed.word(),
        5 => Note::Off.word(),
        _ => "none",
    }
}

fn note_code(note: Option<Note>) -> u8 {
    match note {
        None => 0,
        Some(Note::Busy) => 1,
        Some(Note::Slow) => 2,
        Some(Note::Unavailable) => 3,
        Some(Note::Failed) => 4,
        Some(Note::Off) => 5,
    }
}

/// One row of what was found, as the page draws it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    /// Its place in the set: what `open_file` takes.
    pub row: u32,
    pub name: String,
    /// The folder it is in, as the program wants it shown (the profile folder as `~`).
    pub place: String,
    /// The whole path, to be SHOWN (a title on the row). It is never sent back.
    pub path: String,
    pub folder: bool,
    /// Seconds since 1 January 1970 (UTC).
    pub modified: Option<i64>,
    pub ext: String,
    pub runs: bool,
    /// The key for the icon protocol.
    pub icon: String,
}

/// The event `search://files`: the answer to one request.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Answer {
    /// The request's own number and text, as they came.
    pub ask: f64,
    pub query: String,
    /// Names the list for `open_file`; 0 when there is nothing to open.
    pub set: u64,
    pub hits: Vec<Row>,
    pub note: Option<&'static str>,
}

/// A request as the finder keeps it: the page's number, and its text trimmed and cut.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub ask: f64,
    pub query: String,
}

impl Request {
    pub fn new(ask: f64, text: &str) -> Request {
        Request { ask, query: clean_query(text) }
    }
}

/// The text of a query as it is used and echoed: trimmed, cut to 256 characters (not bytes), and trimmed
/// once more where the cut fell on a space.
pub fn clean_query(text: &str) -> String {
    let cut: String = text.trim().chars().take(MOST_QUERY_CHARS).collect();
    cut.trim_end().to_owned()
}

// Showing a hit -------------------------------------------------------------------------------------------------

/// The folder a hit is in, as it is to be shown: the path without its last part; when that is the profile
/// folder or below it, the profile part is `~`.
pub fn place(path: &str, profile: Option<&str>) -> String {
    shorten(&parent_of(path), profile)
}

/// A path without its last part. A drive's root keeps its separator (`D:\`), and a path with no separator
/// has no folder. Nothing is cut by byte position but where a separator was found.
fn parent_of(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let Some(at) = trimmed.rfind(['\\', '/']) else { return String::new() };
    let parent = trimmed.get(..at).unwrap_or("");
    if parent.is_empty() {
        return "\\".to_owned();
    }
    if parent.ends_with(':') { format!("{parent}\\") } else { parent.to_owned() }
}

/// Whether a profile folder can stand for a `~`: a folder with something above it, and not a drive's root.
fn usable_profile(profile: &str) -> bool {
    !profile.is_empty() && profile.contains(['\\', '/']) && !profile.ends_with(':')
}

/// Two characters of a path are the same when they are the same letter in any case, or both separators.
fn same_char(a: char, b: char) -> bool {
    let separator = |c: char| c == '\\' || c == '/';
    (separator(a) && separator(b)) || a == b || a.to_lowercase().eq(b.to_lowercase())
}

/// What follows the profile folder at the start of `folder`, when `folder` is the profile folder or below
/// it: nothing, or a separator and more. Not when it only starts with the same letters.
fn below_profile<'a>(folder: &'a str, profile: &str) -> Option<&'a str> {
    let mut chars = folder.char_indices().peekable();
    for wanted in profile.chars() {
        let (_, found) = chars.next()?;
        if !same_char(found, wanted) {
            return None;
        }
    }
    let start = chars.peek().map_or(folder.len(), |(at, _)| *at);
    let rest = folder.get(start..)?;
    (rest.is_empty() || rest.starts_with(['\\', '/'])).then_some(rest)
}

fn shorten(folder: &str, profile: Option<&str>) -> String {
    let profile = profile.map(|p| p.trim_end_matches(['\\', '/'])).filter(|p| usable_profile(p));
    let Some(profile) = profile else { return folder.to_owned() };
    match below_profile(folder.trim_end_matches(['\\', '/']), profile) {
        Some(rest) => format!("~{rest}"),
        None => folder.to_owned(),
    }
}

/// The key of a row's icon: `folder`, or `ext:` and the extension when it is 1 to 20 characters of
/// `a-z 0-9 _ + -`, else `ext:`.
pub fn icon_key(folder: bool, ext: &str) -> String {
    if folder {
        return "folder".to_owned();
    }
    let usable =
        !ext.is_empty() && ext.chars().count() <= MOST_EXT_CHARS && ext.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '+' | '-'));
    if usable { format!("ext:{ext}") } else { "ext:".to_owned() }
}

/// A hit as a row.
pub fn row_of(row: usize, hit: &FileHit, profile: Option<&str>) -> Row {
    Row {
        row: u32::try_from(row).unwrap_or(u32::MAX),
        name: hit.name.clone(),
        place: place(&hit.path, profile),
        path: hit.path.clone(),
        folder: hit.folder,
        modified: hit.modified,
        ext: hit.ext.clone(),
        runs: hit.runs,
        icon: icon_key(hit.folder, &hit.ext),
    }
}

// What the engine's answer comes to --------------------------------------------------------------------------

/// What an answer of the engine means for the page.
#[derive(Debug, PartialEq, Eq)]
enum Heard {
    /// A newer call took over: nothing is told.
    Nothing,
    Hits(Vec<FileHit>),
    Note(Note),
}

/// The engine's sentences are not passed on: the page has its own words for each kind.
fn heard(result: Result<Vec<FileHit>, SearchError>) -> Heard {
    match result {
        Ok(mut hits) => {
            hits.truncate(MOST_HITS);
            Heard::Hits(hits)
        }
        Err(SearchError::Replaced) => Heard::Nothing,
        Err(SearchError::Busy) => Heard::Note(Note::Busy),
        Err(SearchError::TooSlow) => Heard::Note(Note::Slow),
        Err(SearchError::Unavailable(_)) => Heard::Note(Note::Unavailable),
        Err(SearchError::Failed(_)) => Heard::Note(Note::Failed),
    }
}

// The finder --------------------------------------------------------------------------------------------------

/// What the finder needs from outside, so that its rules can be tried without the engine, a window or a
/// setting.
pub trait Port: Send + Sync + 'static {
    /// `files::search`: blocks, and is only ever called from the finder's thread.
    fn search(&self, query: &str, limit: usize) -> Result<Vec<FileHit>, SearchError>;
    fn warm_up(&self);
    /// Whether finding files is switched on.
    fn files_on(&self) -> bool;
    /// Tells the Search page. Called with no lock held.
    fn tell(&self, answer: &Answer);
}

/// The port of the running program: the library's engine, the setting, and the event to the Search window.
pub struct AppPort {
    app: AppHandle,
}

impl AppPort {
    pub fn new(app: AppHandle) -> AppPort {
        AppPort { app }
    }
}

/// Test hook, development builds only: with `WOWOS_SEARCH_FOLDER=<folder>` Search finds what lies in that folder and nothing else, so that
/// a test never shows what the person has. The index is not asked at all.
#[cfg(debug_assertions)]
fn test_only(query: &str, limit: usize) -> Option<Vec<FileHit>> {
    let folder = std::env::var("WOWOS_SEARCH_FOLDER").ok()?;
    let words = files::query_words(query);
    let mut found = wowos_shell::newest::newest_in(std::path::Path::new(&folder), usize::MAX).unwrap_or_default().files;
    found.retain(|one| words.iter().all(|word| one.hit.name.to_lowercase().contains(word)));
    Some(found.into_iter().take(limit).map(|one| one.hit).collect())
}

#[cfg(not(debug_assertions))]
fn test_only(_: &str, _: usize) -> Option<Vec<FileHit>> {
    None
}

impl Port for AppPort {
    fn search(&self, query: &str, limit: usize) -> Result<Vec<FileHit>, SearchError> {
        test_only(query, limit).map_or_else(|| files::search(query, limit), Ok)
    }

    fn warm_up(&self) {
        if test_only("", 0).is_none() {
            files::warm_up();
        }
    }

    fn files_on(&self) -> bool {
        self.app.try_state::<Arc<Shared>>().is_some_and(|shared| shared.files_on())
    }

    fn tell(&self, answer: &Answer) {
        let _ = self.app.emit_to("search", "search://files", answer);
    }
}

/// The mailbox: ONE request (a newer one replaces one the finder has not taken yet), whether a warm-up
/// is wanted, and whether the thread is up.
#[derive(Default)]
struct Mail {
    request: Option<Request>,
    warm: bool,
    up: bool,
    closing: bool,
}

/// The newest set: its number and its hits.
struct Kept {
    set: u64,
    hits: Vec<FileHit>,
}

struct Inner {
    port: Arc<dyn Port>,
    /// The profile folder, read once.
    profile: Option<String>,
    mail: Mutex<Mail>,
    wake: Condvar,
    kept: Mutex<Option<Kept>>,
    /// The number of the last set made. The next is one more; none repeats in a run.
    last_set: AtomicU64,
    asked: AtomicU64,
    replaced: AtomicU64,
    taken: AtomicU64,
    searches: AtomicU64,
    sent: AtomicU64,
    stale: AtomicU64,
    warm_ups: AtomicU64,
    last_note: AtomicU8,
    spawn: fn(Arc<Inner>) -> std::io::Result<()>,
}

/// What the finder has done, for the report: no text of any kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counts {
    pub asked: u64,
    pub replaced: u64,
    pub taken: u64,
    pub searches: u64,
    pub sent: u64,
    pub stale: u64,
    pub warm_ups: u64,
    /// The number of the kept set (0 when there is none) and how many hits it holds.
    pub set: u64,
    pub kept: usize,
    pub note: &'static str,
}

impl Counts {
    /// The line of `--report`. It is the last one.
    pub fn line(&self) -> String {
        format!(
            "find taken={} searches={} sent={} stale={} set={} kept={} note={} asked={} replaced={} warm-ups={}",
            self.taken, self.searches, self.sent, self.stale, self.set, self.kept, self.note, self.asked, self.replaced, self.warm_ups
        )
    }
}

/// The finder. Cheap to copy: the copies are the same finder.
#[derive(Clone)]
pub struct Finder {
    inner: Arc<Inner>,
}

enum Work {
    Ask(Request),
    Warm,
}

/// The profile folder of the person this runs for.
fn profile_folder() -> Option<String> {
    std::env::var_os("USERPROFILE").and_then(|value| value.into_string().ok()).filter(|text| !text.is_empty())
}

fn start_thread(inner: Arc<Inner>) -> std::io::Result<()> {
    thread::Builder::new().name("wowos-find".into()).spawn(move || run(inner)).map(drop)
}

impl Finder {
    pub fn new(port: Arc<dyn Port>) -> Finder {
        Finder::with_parts(port, profile_folder(), start_thread)
    }

    fn with_parts(port: Arc<dyn Port>, profile: Option<String>, spawn: fn(Arc<Inner>) -> std::io::Result<()>) -> Finder {
        Finder {
            inner: Arc::new(Inner {
                port,
                profile,
                mail: Mutex::new(Mail::default()),
                wake: Condvar::new(),
                kept: Mutex::new(None),
                last_set: AtomicU64::new(0),
                asked: AtomicU64::new(0),
                replaced: AtomicU64::new(0),
                taken: AtomicU64::new(0),
                searches: AtomicU64::new(0),
                sent: AtomicU64::new(0),
                stale: AtomicU64::new(0),
                warm_ups: AtomicU64::new(0),
                last_note: AtomicU8::new(0),
                spawn,
            }),
        }
    }

    /// Leaves a request for the finder and returns at once: it looks at nothing and waits for nothing.
    /// A request the finder has not taken yet is replaced by this one.
    pub fn ask(&self, ask: f64, text: &str) {
        self.inner.asked.fetch_add(1, Ordering::Relaxed);
        {
            let mut mail = lock(&self.inner.mail);
            if mail.request.replace(Request::new(ask, text)).is_some() {
                self.inner.replaced.fetch_add(1, Ordering::Relaxed);
            }
        }
        if self.ensure_thread() {
            self.inner.wake.notify_one();
            return;
        }
        // No thread to do it: say so, on this one, which only builds the answer and hands it over.
        let request = lock(&self.inner.mail).request.take();
        if let Some(request) = request {
            self.inner.taken.fetch_add(1, Ordering::Relaxed);
            self.inner.answer(&request, Vec::new(), Some(Note::Unavailable));
        }
    }

    /// Asks the engine to get ready, when finding files is on, so that the first search is as quick as the
    /// later ones. Through the mailbox: whoever calls this never touches the engine.
    pub fn warm(&self) {
        lock(&self.inner.mail).warm = true;
        if self.ensure_thread() {
            self.inner.wake.notify_one();
        }
    }

    /// Starts the thread if it is not up. False when it could not be started (it is tried again with the
    /// next request).
    fn ensure_thread(&self) -> bool {
        {
            let mut mail = lock(&self.inner.mail);
            if mail.up {
                return true;
            }
            // Claimed before the thread is made, so that two callers make one.
            mail.up = true;
        }
        match (self.inner.spawn)(self.inner.clone()) {
            Ok(()) => true,
            Err(error) => {
                lock(&self.inner.mail).up = false;
                log::warn!("find: the thread for finding files could not be started ({error})");
                false
            }
        }
    }

    /// The hit at `row` of the set `set`, if that is the kept set and the row is in it. Set 0 names no set.
    pub fn pick(&self, set: u64, row: u64) -> Option<FileHit> {
        if set == 0 {
            return None;
        }
        let kept = lock(&self.inner.kept);
        let kept = kept.as_ref().filter(|kept| kept.set == set)?;
        kept.hits.get(usize::try_from(row).ok()?).cloned()
    }

    /// Throws the kept set away. True if there was one.
    pub fn drop_set(&self) -> bool {
        lock(&self.inner.kept).take().is_some()
    }

    /// Called now and then by a thread that is awake anyway: the kept set does not outlive the Search
    /// that asked for it.
    pub fn sweep(&self, search_is_shown: bool) {
        if !search_is_shown {
            self.drop_set();
        }
    }

    pub fn counts(&self) -> Counts {
        let inner = &self.inner;
        let (set, kept) = lock(&inner.kept).as_ref().map_or((0, 0), |kept| (kept.set, kept.hits.len()));
        Counts {
            asked: inner.asked.load(Ordering::Relaxed),
            replaced: inner.replaced.load(Ordering::Relaxed),
            taken: inner.taken.load(Ordering::Relaxed),
            searches: inner.searches.load(Ordering::Relaxed),
            sent: inner.sent.load(Ordering::Relaxed),
            stale: inner.stale.load(Ordering::Relaxed),
            warm_ups: inner.warm_ups.load(Ordering::Relaxed),
            set,
            kept,
            note: note_word(inner.last_note.load(Ordering::Relaxed)),
        }
    }

    /// Ends the thread, for a test that made its own finder.
    #[cfg(test)]
    fn close(&self) {
        lock(&self.inner.mail).closing = true;
        self.inner.wake.notify_all();
    }
}

/// Says that the finder's thread is not up any more, however it ends. A panic ends the whole program in a
/// release build, but only the thread in a development build: without this the mailbox would go on
/// saying that a thread is there, and no later request would ever be taken.
struct Up<'a>(&'a Inner);

impl Drop for Up<'_> {
    fn drop(&mut self) {
        lock(&self.0.mail).up = false;
    }
}

/// The finder's thread: takes the newest request (a request before a warm-up), does it, and waits again.
/// It holds no lock while it searches or tells.
fn run(inner: Arc<Inner>) {
    // Dropped last, when no lock is held.
    let _up = Up(&inner);
    loop {
        let work = {
            let mut mail = lock(&inner.mail);
            loop {
                if mail.closing {
                    return;
                }
                if let Some(request) = mail.request.take() {
                    break Work::Ask(request);
                }
                if mail.warm {
                    mail.warm = false;
                    break Work::Warm;
                }
                mail = inner.wake.wait(mail).unwrap_or_else(PoisonError::into_inner);
            }
        };
        match work {
            Work::Ask(request) => inner.serve(&request),
            Work::Warm => inner.warm_up(),
        }
    }
}

impl Inner {
    fn warm_up(&self) {
        if self.port.files_on() {
            self.warm_ups.fetch_add(1, Ordering::Relaxed);
            self.port.warm_up();
        }
    }

    /// Whether a request has come in while the last one was being served.
    fn newer_waits(&self) -> bool {
        lock(&self.mail).request.is_some()
    }

    fn serve(&self, request: &Request) {
        self.taken.fetch_add(1, Ordering::Relaxed);
        if !self.port.files_on() {
            lock(&self.kept).take();
            self.answer(request, Vec::new(), Some(Note::Off));
            return;
        }
        if request.query.chars().count() < LEAST_QUERY_CHARS {
            // Nothing to look for: the engine is not touched.
            self.answer(request, Vec::new(), None);
            return;
        }
        self.searches.fetch_add(1, Ordering::Relaxed);
        let result = self.port.search(&request.query, MOST_HITS);
        // The newest request wins: a result for words that have been replaced is thrown away unseen.
        if self.newer_waits() {
            self.stale.fetch_add(1, Ordering::Relaxed);
            return;
        }
        // Switched off while the engine was working: what it found is not kept.
        if !self.port.files_on() {
            lock(&self.kept).take();
            self.answer(request, Vec::new(), Some(Note::Off));
            return;
        }
        match heard(result) {
            Heard::Nothing => {
                self.stale.fetch_add(1, Ordering::Relaxed);
            }
            Heard::Hits(hits) => self.answer(request, hits, None),
            Heard::Note(note) => self.answer(request, Vec::new(), Some(note)),
        }
    }

    /// Keeps the hits as the new set (or no set when there are none: the old one goes either way) and
    /// tells the page, with no lock held while telling.
    fn answer(&self, request: &Request, hits: Vec<FileHit>, note: Option<Note>) {
        let (set, rows) = {
            let mut kept = lock(&self.kept);
            if hits.is_empty() {
                *kept = None;
                (0, Vec::new())
            } else {
                let set = self.last_set.fetch_add(1, Ordering::Relaxed).saturating_add(1);
                let rows: Vec<Row> = hits.iter().enumerate().map(|(row, hit)| row_of(row, hit, self.profile.as_deref())).collect();
                *kept = Some(Kept { set, hits });
                (set, rows)
            }
        };
        let answer = Answer { ask: request.ask, query: request.query.clone(), set, hits: rows, note: note.map(Note::word) };
        self.sent.fetch_add(1, Ordering::Relaxed);
        self.last_note.store(note_code(note), Ordering::Relaxed);
        self.port.tell(&answer);
    }
}

// Opening what was found --------------------------------------------------------------------------------------------

/// What is done with a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// A folder: open it in the file manager.
    OpenFolder,
    /// Show it selected in its folder. Never starts it.
    Show,
    /// Open it with what Windows has registered for its kind.
    Open,
}

/// The one decision. A folder is opened. Anything asked to be shown, anything the hit said runs, and
/// anything that the library's rule says runs when asked again about the path as it is now (`runs_now`),
/// is shown in its folder and never started. Anything else is opened. The page can only ask for `reveal`,
/// which only ever makes it safer.
pub fn decide(hit: &FileHit, reveal: bool, runs_now: bool) -> Do {
    if hit.folder {
        Do::OpenFolder
    } else if reveal || hit.runs || runs_now {
        Do::Show
    } else {
        Do::Open
    }
}

/// Why a path is not handed to Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Empty,
    TooLong,
    /// A control character, which no name holds and which could cut or hide the rest of the path.
    Control,
    /// Not a drive path (`C:\...`) nor a share path (`\\server\share\...`): a relative path, a scheme
    /// (`https:`, `file:`, `shell:`), a `::{...}` form, a device path.
    NotAbsolute,
    /// A character no file name holds (`< > " | * ?`, a slash, a colon past the drive, which is a stream).
    Illegal,
    /// A `.` or `..` part.
    DotPart,
    /// A last part that ends in a dot or a space, which Windows takes off: `x.exe.` is `x.exe`.
    EndsBad,
}

/// The most characters a path may have: what Windows takes at the most.
const MOST_PATH_CHARS: usize = 32_767;

/// Checks a path before it is handed to Windows, whatever the list it came from said: it must be an
/// absolute drive path or share path, hold no control character and no character no name has, no `.` or
/// `..` part, and its last part must not end in a dot or a space.
pub fn check_path(path: &str) -> Result<(), Problem> {
    if path.is_empty() {
        return Err(Problem::Empty);
    }
    if path.chars().count() > MOST_PATH_CHARS {
        return Err(Problem::TooLong);
    }
    if path.chars().any(char::is_control) {
        return Err(Problem::Control);
    }
    let rest = if let Some(share_path) = path.strip_prefix(r"\\") {
        // A share path: a host that is a name (not `?` or `.`, the long forms) and a share after it.
        let mut parts = share_path.split('\\');
        let host = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        if host.is_empty() || host == "?" || host == "." || share.is_empty() {
            return Err(Problem::NotAbsolute);
        }
        share_path
    } else {
        let mut chars = path.chars();
        let drive = chars.next();
        if !(drive.is_some_and(|c| c.is_ascii_alphabetic()) && chars.next() == Some(':') && chars.next() == Some('\\')) {
            return Err(Problem::NotAbsolute);
        }
        // After `X:`: the colon of the drive was the only one.
        path.get(2..).unwrap_or("")
    };
    if rest.chars().any(|c| matches!(c, '<' | '>' | '"' | '|' | '*' | '?' | '/' | ':')) {
        return Err(Problem::Illegal);
    }
    if rest.split('\\').any(|part| part == "." || part == "..") {
        return Err(Problem::DotPart);
    }
    let last = rest.trim_end_matches('\\').rsplit('\\').next().unwrap_or("");
    if last.ends_with(['.', ' ']) {
        return Err(Problem::EndsBad);
    }
    Ok(())
}

/// The kinds the dry run's line names. Only these: the text after the last dot of a name can be anything,
/// a person's name or a customer's, and no part of a name belongs in the log.
const KINDS: [&str; 44] = [
    "txt", "md", "rtf", "pdf", "doc", "docx", "odt", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp", "html", "htm", "xml", "json", "log", "png", "jpg",
    "jpeg", "gif", "webp", "svg", "bmp", "heic", "mp3", "wav", "m4a", "flac", "mp4", "mov", "mkv", "avi", "zip", "7z", "rar", "exe", "msi", "bat", "ps1",
    "lnk", "url",
];

/// What kind a hit is, for the dry run's line: `folder`, a well-known extension, `none` for a name without
/// one, `other` for anything else.
pub fn kind_word(hit: &FileHit) -> &'static str {
    if hit.folder {
        "folder"
    } else if hit.ext.is_empty() {
        "none"
    } else {
        KINDS.into_iter().find(|kind| *kind == hit.ext).unwrap_or("other")
    }
}

/// What to hand to the opener for a hit, and why the page cannot ask for anything else.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub job: Job,
    /// The key that names the item in the opener's places: the path in lower case. In memory only.
    pub key: String,
    /// The words of the dry run's line (the opener adds the place).
    pub what: String,
    pub action: Do,
}

/// The decision and the checks, for the kept hit `hit`: the job for the opener, or the problem with the
/// path. `runs_now` is the library's rule asked again about the path as it is now.
pub fn plan(hit: &FileHit, reveal: bool, runs_now: bool) -> Result<Plan, Problem> {
    check_path(&hit.path)?;
    let action = decide(hit, reveal, runs_now);
    let path = hit.path.clone();
    let kind = kind_word(hit);
    let (job, what) = match action {
        Do::OpenFolder => (Job::Open { target: path, check: true, folder: true }, format!("open a file, kind={kind}")),
        Do::Open => (Job::Open { target: path, check: true, folder: false }, format!("open a file, kind={kind}")),
        Do::Show => (Job::Reveal { path, check: true }, format!("show a file in its folder, kind={kind}")),
    };
    Ok(Plan { job, key: hit.path.to_lowercase(), what, action })
}

/// A number a page sent that must be a whole, non-negative number to be a set or a row.
pub fn whole(number: f64) -> Option<u64> {
    // 2^53 is where a number of a page stops being exact.
    (number.is_finite() && number >= 0.0 && number.fract() == 0.0 && number <= 9_007_199_254_740_992.0).then_some(number as u64)
}

/// The answer of `open_file` when it went well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Did {
    pub did: &'static str,
}

/// What the page is told of a call's end: `opened`, `revealed`, or, when no outcome came within the wait,
/// `started` (the open goes on by itself); or why not, as the word the page knows.
pub fn answer_for(outcome: Option<Outcome>) -> Result<Did, &'static str> {
    match outcome {
        Some(Outcome::Done) => Ok(Did { did: "opened" }),
        Some(Outcome::Revealed) => Ok(Did { did: "revealed" }),
        Some(Outcome::Gone) => Err("gone"),
        Some(Outcome::Failed(_)) => Err("failed"),
        // The person ended it in a box of Windows' own: there is nothing to say to them, and Search is
        // put away as after any open.
        Some(Outcome::Declined) => Ok(Did { did: "started" }),
        None => Ok(Did { did: "started" }),
    }
}

/// What the page is told when the opener had no place: the same thing is being opened already (a second
/// Enter), or too many things are.
pub fn answer_for_refusal(refused: Refused) -> Result<Did, &'static str> {
    match refused {
        Refused::Same => Ok(Did { did: "started" }),
        Refused::Full => Err("failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::OnceLock;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::time::{Duration, Instant};

    const PROFILE: &str = r"C:\Users\ann";

    fn hit(name: &str, folder: bool) -> FileHit {
        let ext = if folder { "" } else { name.rsplit_once('.').map_or("", |(_, ext)| ext) };
        FileHit {
            name: name.to_owned(),
            path: format!(r"C:\Users\ann\Documents\{name}"),
            folder,
            modified: Some(1_700_000_000),
            ext: ext.to_lowercase(),
            runs: false,
        }
    }

    fn hits(n: usize) -> Vec<FileHit> {
        (0..n).map(|i| hit(&format!("Notes {i}.txt"), false)).collect()
    }

    // place --------------------------------------------------------------------------------------------------

    #[test]
    fn the_place_of_a_hit_is_its_folder_with_the_profile_folder_as_a_tilde() {
        for (path, expected) in [
            // Below the profile folder.
            (r"C:\Users\ann\Documents\Reports\Budget.xlsx", r"~\Documents\Reports"),
            (r"C:\Users\ann\Documents\Notes.txt", r"~\Documents"),
            // In the profile folder itself.
            (r"C:\Users\ann\Notes.txt", "~"),
            // The folder is the profile folder: its place is the folder above, which is not the profile.
            (r"C:\Users\ann", r"C:\Users"),
            // A folder that only starts with the same letters.
            (r"C:\Users\anna\Notes.txt", r"C:\Users\anna"),
            (r"C:\Users\ann2\Docs\Notes.txt", r"C:\Users\ann2\Docs"),
            (r"C:\Users\an\Notes.txt", r"C:\Users\an"),
            // Another drive, and a network path.
            (r"D:\Work\Notes.txt", r"D:\Work"),
            (r"\\server\share\dir\Notes.txt", r"\\server\share\dir"),
            (r"\\server\share\Notes.txt", r"\\server\share"),
            // The root of a drive keeps its separator.
            (r"D:\Notes.txt", r"D:\"),
            // A trailing separator is no part of the name.
            (r"C:\Users\ann\Documents\Reports\", r"~\Documents"),
            (r"D:\Work\Archive\", r"D:\Work"),
            // Case is ignored in the profile.
            (r"c:\users\ANN\Documents\Notes.txt", r"~\Documents"),
            (r"C:\USERS\Ann\Notes.txt", "~"),
        ] {
            assert_eq!(place(path, Some(PROFILE)), expected, "{path}");
        }
    }

    #[test]
    fn without_a_profile_or_with_one_that_cannot_stand_for_a_tilde_nothing_is_shortened() {
        assert_eq!(place(r"C:\Users\ann\Documents\Notes.txt", None), r"C:\Users\ann\Documents");
        assert_eq!(place(r"C:\Users\ann\Documents\Notes.txt", Some("")), r"C:\Users\ann\Documents");
        // A drive root is no profile: `C:\` would turn every path on the drive into a `~`.
        assert_eq!(place(r"C:\Work\Notes.txt", Some(r"C:\")), r"C:\Work");
        assert_eq!(place(r"C:\Work\Notes.txt", Some("C:")), r"C:\Work");
        // A profile spelled with a trailing separator is the same profile.
        assert_eq!(place(r"C:\Users\ann\Documents\Notes.txt", Some(r"C:\Users\ann\")), r"~\Documents");
    }

    #[test]
    fn the_place_works_on_letters_outside_ascii_and_never_cuts_inside_one() {
        let profile = "C:\\Users\\Zo\u{eb}";
        assert_eq!(place("C:\\Users\\Zo\u{eb}\\Documents\\Notes.txt", Some(profile)), "~\\Documents");
        assert_eq!(place("C:\\Users\\ZO\u{cb}\\Documents\\Notes.txt", Some(profile)), "~\\Documents", "a capital with a diaeresis");
        assert_eq!(place("C:\\Users\\Zo\u{eb}x\\Notes.txt", Some(profile)), "C:\\Users\\Zo\u{eb}x");
        assert_eq!(place("C:\\\u{65e5}\u{672c}\\\u{6587}.txt", Some(r"C:\Users\ann")), "C:\\\u{65e5}\u{672c}");
        // Odd text must not panic whatever its shape.
        for path in ["", "\\", "\\\\", "C:", "C:\\", "x", "\u{202e}\\\u{1f600}", "\\\\\\\\", "/", "a/b/c"] {
            let _ = place(path, Some(PROFILE));
            let _ = place(path, Some("\u{1f600}\\\u{1f600}"));
        }
    }

    #[test]
    fn a_path_with_no_separator_has_no_folder_and_forward_slashes_are_read_as_separators() {
        assert_eq!(place("Notes.txt", Some(PROFILE)), "");
        assert_eq!(place("C:/Users/ann/Documents/Notes.txt", Some(PROFILE)), "~/Documents");
    }

    // The icon key -----------------------------------------------------------------------------------------------

    #[test]
    fn the_icon_key_is_folder_or_ext_and_the_extension_when_it_is_one() {
        assert_eq!(icon_key(true, ""), "folder");
        assert_eq!(icon_key(true, "txt"), "folder");
        for ext in ["txt", "pdf", "7z", "c++", "a_b", "x-y", "tar", "searchconnector-ms", &"a".repeat(20)] {
            assert_eq!(icon_key(false, ext), format!("ext:{ext}"));
        }
        for ext in ["", "TXT", "a b", "a.b", "\u{e9}", "a/b", "a:b", &"a".repeat(21)] {
            assert_eq!(icon_key(false, ext), "ext:", "{ext:?}");
        }
    }

    #[test]
    fn a_row_carries_what_the_page_needs_and_its_icon() {
        let mut found = hit("Budget.XLSX", false);
        found.ext = "xlsx".into();
        found.runs = true;
        let row = row_of(3, &found, Some(PROFILE));
        assert_eq!(row.row, 3);
        assert_eq!(row.name, "Budget.XLSX");
        assert_eq!(row.place, r"~\Documents");
        assert_eq!(row.path, found.path);
        assert!(!row.folder && row.runs);
        assert_eq!(row.modified, Some(1_700_000_000));
        assert_eq!((row.ext.as_str(), row.icon.as_str()), ("xlsx", "ext:xlsx"));
        let folder = row_of(0, &hit("Reports", true), Some(PROFILE));
        assert_eq!((folder.icon.as_str(), folder.ext.as_str(), folder.folder), ("folder", "", true));
        let json = serde_json::to_value(&row).unwrap();
        for field in ["row", "name", "place", "path", "folder", "modified", "ext", "runs", "icon"] {
            assert!(json.get(field).is_some(), "{field}");
        }
        assert_eq!(json.as_object().unwrap().len(), 9, "no other field reaches the page");
    }

    // The query and the answer ---------------------------------------------------------------------------------

    #[test]
    fn a_query_is_trimmed_and_cut_to_256_characters_not_bytes() {
        assert_eq!(clean_query("  notes  "), "notes");
        assert_eq!(clean_query(""), "");
        assert_eq!(clean_query(" \t\n "), "");
        let long = "x".repeat(300);
        assert_eq!(clean_query(&long).chars().count(), 256);
        // Letters of several bytes: 256 of them, not 256 bytes.
        let wide = "\u{e9}".repeat(300);
        assert_eq!(clean_query(&wide).chars().count(), 256);
        let emoji = "\u{1f600}".repeat(300);
        assert_eq!(clean_query(&emoji).chars().count(), 256);
        // A cut that falls on a space leaves no space at the end.
        let spaced = format!("{} {}", "a".repeat(255), "b".repeat(10));
        assert_eq!(clean_query(&spaced), "a".repeat(255));
        assert_eq!(Request::new(7.0, "  ab ").query, "ab");
    }

    #[test]
    fn the_answer_has_the_names_the_page_expects_and_a_note_that_is_null_or_a_word() {
        let answer = Answer { ask: 4.0, query: "ab".into(), set: 2, hits: vec![row_of(0, &hit("a.txt", false), None)], note: None };
        let json = serde_json::to_value(&answer).unwrap();
        assert_eq!(json["ask"], 4.0);
        assert_eq!(json["query"], "ab");
        assert_eq!(json["set"], 2);
        assert_eq!(json["note"], serde_json::Value::Null);
        assert_eq!(json["hits"][0]["icon"], "ext:txt");
        let off = Answer { ask: 5.0, query: "q".into(), set: 0, hits: vec![], note: Some(Note::Off.word()) };
        assert_eq!(serde_json::to_value(&off).unwrap()["note"], "off");
        for (note, word) in [(Note::Busy, "busy"), (Note::Slow, "slow"), (Note::Unavailable, "unavailable"), (Note::Failed, "failed"), (Note::Off, "off")] {
            assert_eq!(note.word(), word);
            assert_eq!(note_word(note_code(Some(note))), word);
        }
        assert_eq!(note_word(note_code(None)), "none");
    }

    #[test]
    fn what_the_engine_answers_comes_to_hits_a_note_or_nothing() {
        assert_eq!(heard(Ok(vec![])), Heard::Hits(vec![]));
        assert_eq!(heard(Ok(hits(2))), Heard::Hits(hits(2)));
        assert_eq!(heard(Ok(hits(9))), Heard::Hits(hits(MOST_HITS)), "never more rows than the page shows");
        assert_eq!(heard(Err(SearchError::Replaced)), Heard::Nothing);
        assert_eq!(heard(Err(SearchError::Busy)), Heard::Note(Note::Busy));
        assert_eq!(heard(Err(SearchError::TooSlow)), Heard::Note(Note::Slow));
        assert_eq!(heard(Err(SearchError::Unavailable("The service is off.".into()))), Heard::Note(Note::Unavailable));
        assert_eq!(heard(Err(SearchError::Failed("It broke.".into()))), Heard::Note(Note::Failed));
    }

    // A port of its own ------------------------------------------------------------------------------------------

    /// A stand-in for the engine, the setting and the page. A search waits for its turn when a test asks it
    /// to (`hold`), so that a request can arrive while one is under way.
    struct Fake {
        on: AtomicBool,
        searched: Mutex<Vec<String>>,
        answers: Mutex<VecDeque<Result<Vec<FileHit>, SearchError>>>,
        told: Mutex<Vec<Answer>>,
        warmed: AtomicU64,
        /// When set: each search sends its query on `entered` and waits for a message on `release`.
        entered: Mutex<Option<Sender<String>>>,
        release: Mutex<Option<Receiver<()>>>,
        /// Called with every answer, with no lock of the fake held.
        on_tell: Mutex<Option<Box<dyn Fn(&Answer) + Send>>>,
    }

    impl Fake {
        fn new() -> Arc<Fake> {
            Arc::new(Fake {
                on: AtomicBool::new(true),
                searched: Mutex::new(Vec::new()),
                answers: Mutex::new(VecDeque::new()),
                told: Mutex::new(Vec::new()),
                warmed: AtomicU64::new(0),
                entered: Mutex::new(None),
                release: Mutex::new(None),
                on_tell: Mutex::new(None),
            })
        }

        fn will_answer(&self, result: Result<Vec<FileHit>, SearchError>) {
            lock(&self.answers).push_back(result);
        }

        fn hold_searches(&self) -> (Receiver<String>, Sender<()>) {
            let (entered, saw) = mpsc::channel();
            let (let_go, release) = mpsc::channel();
            *lock(&self.entered) = Some(entered);
            *lock(&self.release) = Some(release);
            (saw, let_go)
        }

        fn told(&self) -> Vec<Answer> {
            lock(&self.told).clone()
        }
    }

    impl Port for Fake {
        fn search(&self, query: &str, limit: usize) -> Result<Vec<FileHit>, SearchError> {
            assert_eq!(limit, MOST_HITS);
            lock(&self.searched).push(query.to_owned());
            let entered = lock(&self.entered).clone();
            if let Some(entered) = entered {
                let _ = entered.send(query.to_owned());
                let release = lock(&self.release).take();
                if let Some(release) = release {
                    let _ = release.recv_timeout(Duration::from_secs(20));
                    *lock(&self.release) = Some(release);
                }
            }
            lock(&self.answers).pop_front().unwrap_or_else(|| Ok(hits(1)))
        }

        fn warm_up(&self) {
            self.warmed.fetch_add(1, Ordering::SeqCst);
        }

        fn files_on(&self) -> bool {
            self.on.load(Ordering::SeqCst)
        }

        fn tell(&self, answer: &Answer) {
            lock(&self.told).push(answer.clone());
            // With no lock of ours held: the callback may call back into the finder.
            let call = lock(&self.on_tell).take();
            if let Some(call) = call {
                call(answer);
                *lock(&self.on_tell) = Some(call);
            }
        }
    }

    fn finder_with(fake: &Arc<Fake>) -> Finder {
        Finder::with_parts(fake.clone(), Some(PROFILE.to_owned()), start_thread)
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let began = Instant::now();
        while !done() {
            assert!(began.elapsed() < Duration::from_secs(20), "waited too long for: {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    // The mailbox --------------------------------------------------------------------------------------------------

    #[test]
    fn a_newer_request_replaces_one_that_has_not_been_taken_and_only_the_newest_is_answered() {
        let fake = Fake::new();
        let (entered, let_go) = fake.hold_searches();
        let finder = finder_with(&fake);
        finder.ask(1.0, "first");
        // The finder takes it and is inside the search; meanwhile three more arrive.
        assert_eq!(entered.recv_timeout(Duration::from_secs(20)).unwrap(), "first");
        finder.ask(2.0, "second");
        finder.ask(3.0, "third");
        finder.ask(4.0, "fourth");
        let counts = finder.counts();
        assert_eq!(counts.asked, 4);
        assert_eq!(counts.replaced, 2, "the second and the third were replaced before they were taken");
        // The first search ends: its result is for words that have been replaced, and is thrown away.
        let_go.send(()).unwrap();
        assert_eq!(entered.recv_timeout(Duration::from_secs(20)).unwrap(), "fourth");
        let_go.send(()).unwrap();
        wait_until("the answer to the newest", || !fake.told().is_empty());
        let told = fake.told();
        assert_eq!(told.len(), 1, "nothing was told for the others");
        assert_eq!((told[0].ask, told[0].query.as_str()), (4.0, "fourth"));
        assert_eq!(*lock(&fake.searched), ["first", "fourth"], "the engine was never asked about the replaced ones");
        let counts = finder.counts();
        assert_eq!((counts.taken, counts.searches, counts.sent, counts.stale), (2, 2, 1, 1));
        finder.close();
    }

    #[test]
    fn a_thread_that_ended_by_a_panic_is_replaced_by_the_next_request() {
        let fake = Fake::new();
        // The fake takes the callback out before it calls it, so only the first answer panics.
        *lock(&fake.on_tell) = Some(Box::new(|_| panic!("a panic of this test's own, on the finder's thread")));
        let finder = finder_with(&fake);
        finder.ask(1.0, "first");
        wait_until("the thread to end", || fake.told().len() == 1 && !lock(&finder.inner.mail).up);
        finder.ask(2.0, "second");
        wait_until("an answer from a new thread", || fake.told().len() == 2);
        assert!(lock(&finder.inner.mail).up);
        finder.close();
        wait_until("the thread to end when it is told to", || !lock(&finder.inner.mail).up);
    }

    #[test]
    fn a_result_is_thrown_away_when_a_newer_request_came_in_while_it_was_being_found() {
        let fake = Fake::new();
        let (entered, let_go) = fake.hold_searches();
        let finder = finder_with(&fake);
        finder.ask(1.0, "old words");
        entered.recv_timeout(Duration::from_secs(20)).unwrap();
        finder.ask(2.0, "new words");
        let_go.send(()).unwrap();
        entered.recv_timeout(Duration::from_secs(20)).unwrap();
        let_go.send(()).unwrap();
        wait_until("one answer", || !fake.told().is_empty());
        thread::sleep(Duration::from_millis(50));
        let told = fake.told();
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].query, "new words");
        assert_eq!(finder.counts().stale, 1);
        finder.close();
    }

    #[test]
    fn a_request_the_engine_says_was_replaced_is_not_told_and_counts_as_stale() {
        let fake = Fake::new();
        fake.will_answer(Err(SearchError::Replaced));
        let finder = finder_with(&fake);
        finder.ask(1.0, "words");
        wait_until("the search", || finder.counts().taken == 1 && finder.counts().stale == 1);
        assert!(fake.told().is_empty());
        assert_eq!(finder.counts().sent, 0);
        finder.close();
    }

    #[test]
    fn fewer_than_two_characters_after_trimming_are_answered_empty_and_the_engine_is_not_touched() {
        let fake = Fake::new();
        let finder = finder_with(&fake);
        for (n, text) in ["", "a", "  a  ", " \t "].iter().enumerate() {
            finder.ask(n as f64, text);
            wait_until("an answer", || fake.told().len() == n + 1);
        }
        for answer in fake.told() {
            assert_eq!((answer.set, answer.hits.len(), answer.note), (0, 0, None));
        }
        assert!(lock(&fake.searched).is_empty());
        assert_eq!(finder.counts().searches, 0);
        // Two characters are enough; the text is echoed as trimmed.
        finder.ask(9.0, "  ab ");
        wait_until("the search", || fake.told().len() == 5);
        assert_eq!(*lock(&fake.searched), ["ab"]);
        assert_eq!(fake.told()[4].query, "ab");
        // Two characters that are one letter each of several bytes count as two.
        finder.ask(10.0, "\u{e9}\u{e9}");
        wait_until("the search", || fake.told().len() == 6);
        assert_eq!(lock(&fake.searched).len(), 2);
        finder.close();
    }

    #[test]
    fn with_the_setting_off_the_answer_is_off_with_no_hits_no_set_and_no_search() {
        let fake = Fake::new();
        let finder = finder_with(&fake);
        finder.ask(1.0, "notes");
        wait_until("an answer", || fake.told().len() == 1);
        assert_ne!(fake.told()[0].set, 0);
        assert!(finder.pick(fake.told()[0].set, 0).is_some());
        fake.on.store(false, Ordering::SeqCst);
        finder.ask(2.0, "notes");
        wait_until("an answer", || fake.told().len() == 2);
        let off = &fake.told()[1];
        assert_eq!((off.set, off.hits.len(), off.note, off.ask), (0, 0, Some("off"), 2.0));
        assert_eq!(lock(&fake.searched).len(), 1, "no search while it is off");
        assert!(finder.pick(fake.told()[0].set, 0).is_none(), "the kept set went with it");
        assert_eq!(finder.counts().note, "off");
        finder.close();
    }

    #[test]
    fn a_result_that_comes_back_after_finding_files_was_switched_off_is_not_kept() {
        let fake = Fake::new();
        let (entered, let_go) = fake.hold_searches();
        let finder = finder_with(&fake);
        finder.ask(1.0, "words");
        entered.recv_timeout(Duration::from_secs(20)).unwrap();
        fake.on.store(false, Ordering::SeqCst);
        let_go.send(()).unwrap();
        wait_until("the answer", || !fake.told().is_empty());
        let told = fake.told();
        assert_eq!((told[0].set, told[0].hits.len(), told[0].note), (0, 0, Some("off")));
        assert_eq!(finder.counts().kept, 0);
        finder.close();
    }

    #[test]
    fn the_engines_answers_are_told_in_the_page_s_words_and_a_failure_keeps_no_set() {
        let fake = Fake::new();
        for result in [
            Err(SearchError::Busy),
            Err(SearchError::TooSlow),
            Err(SearchError::Unavailable("The index is off.".into())),
            Err(SearchError::Failed("The index said no.".into())),
            Ok(vec![]),
        ] {
            fake.will_answer(result);
        }
        let finder = finder_with(&fake);
        let mut notes = Vec::new();
        for n in 0..5 {
            finder.ask(f64::from(n), "words");
            wait_until("an answer", || fake.told().len() == n as usize + 1);
            let answer = &fake.told()[n as usize];
            assert_eq!((answer.set, answer.hits.len()), (0, 0));
            assert_eq!(answer.query, "words");
            notes.push(answer.note);
        }
        assert_eq!(notes, [Some("busy"), Some("slow"), Some("unavailable"), Some("failed"), None]);
        // The engine's sentences are nowhere in what the page is told.
        let all = serde_json::to_string(&fake.told()).unwrap_or_default();
        assert!(!all.contains("The index"), "{all}");
        finder.close();
    }

    // The set -----------------------------------------------------------------------------------------------------------

    #[test]
    fn the_set_is_numbered_from_one_never_repeats_and_only_the_newest_is_kept() {
        let fake = Fake::new();
        for n in [2, 3, 1] {
            fake.will_answer(Ok(hits(n)));
        }
        let finder = finder_with(&fake);
        let mut sets = Vec::new();
        for n in 0..3 {
            finder.ask(f64::from(n), "words");
            wait_until("an answer", || fake.told().len() == n as usize + 1);
            sets.push(fake.told()[n as usize].set);
        }
        assert_eq!(sets, [1, 2, 3]);
        assert!(finder.pick(1, 0).is_none() && finder.pick(2, 0).is_none(), "an older set is gone");
        assert!(finder.pick(3, 0).is_some());
        assert!(finder.pick(3, 1).is_none(), "the newest set holds one hit");
        let counts = finder.counts();
        assert_eq!((counts.set, counts.kept), (3, 1));
        finder.close();
    }

    #[test]
    fn an_empty_or_failed_answer_throws_the_kept_set_away_and_set_zero_never_names_one() {
        let fake = Fake::new();
        fake.will_answer(Ok(hits(3)));
        fake.will_answer(Ok(vec![]));
        fake.will_answer(Ok(hits(2)));
        fake.will_answer(Err(SearchError::TooSlow));
        let finder = finder_with(&fake);
        finder.ask(1.0, "words");
        wait_until("answer 1", || fake.told().len() == 1);
        assert_eq!(fake.told()[0].hits.len(), 3);
        assert!(finder.pick(1, 2).is_some());
        assert!(finder.pick(1, 3).is_none(), "a row past the end");
        assert!(finder.pick(1, u64::MAX).is_none(), "and a row that is no index");
        assert!(finder.pick(0, 0).is_none());
        finder.ask(2.0, "words");
        wait_until("answer 2", || fake.told().len() == 2);
        assert!(finder.pick(1, 0).is_none(), "an empty answer throws the set away");
        assert_eq!(finder.counts().kept, 0);
        finder.ask(3.0, "words");
        wait_until("answer 3", || fake.told().len() == 3);
        assert!(finder.pick(2, 0).is_some());
        finder.ask(4.0, "words");
        wait_until("answer 4", || fake.told().len() == 4);
        assert!(finder.pick(2, 0).is_none(), "so does a failed one");
        assert!(finder.pick(0, 0).is_none(), "set 0 names no set even when no set is kept");
        finder.close();
    }

    #[test]
    fn the_set_is_thrown_away_when_search_is_dismissed_and_kept_while_it_is_shown() {
        let fake = Fake::new();
        let finder = finder_with(&fake);
        finder.ask(1.0, "words");
        wait_until("an answer", || fake.told().len() == 1);
        let set = fake.told()[0].set;
        finder.sweep(true);
        assert!(finder.pick(set, 0).is_some(), "Search is still up");
        finder.sweep(false);
        assert!(finder.pick(set, 0).is_none(), "Search was dismissed");
        assert!(!finder.drop_set(), "nothing left to throw away");
        // A new showing gets a new set with a new number.
        finder.ask(2.0, "words");
        wait_until("an answer", || fake.told().len() == 2);
        assert_eq!(fake.told()[1].set, set + 1);
        assert!(finder.drop_set());
        assert!(finder.pick(set + 1, 0).is_none());
        finder.close();
    }

    #[test]
    fn the_answer_is_told_with_no_lock_held_so_the_page_s_next_step_cannot_wait_for_it() {
        let fake = Fake::new();
        let finder = finder_with(&fake);
        let (seen, saw) = mpsc::channel();
        let inside = OnceLock::new();
        let _ = inside.set(finder.clone());
        *lock(&fake.on_tell) = Some(Box::new(move |answer: &Answer| {
            // What a page does at once on an answer: opens a row, and asks again.
            let finder = inside.get().expect("set");
            let picked = finder.pick(answer.set, 0).is_some();
            finder.ask(99.0, "again");
            let counts = finder.counts();
            let _ = seen.send((picked, counts.set));
        }));
        finder.ask(1.0, "words");
        let (picked, set) = saw.recv_timeout(Duration::from_secs(20)).expect("no deadlock");
        assert!(picked);
        assert_eq!(set, 1);
        finder.close();
    }

    // The thread and the warm-up -------------------------------------------------------------------------------

    #[test]
    fn the_thread_is_started_with_the_first_request_and_only_once() {
        static STARTS: AtomicU64 = AtomicU64::new(0);
        fn counting(inner: Arc<Inner>) -> std::io::Result<()> {
            STARTS.fetch_add(1, Ordering::SeqCst);
            start_thread(inner)
        }
        let fake = Fake::new();
        let finder = Finder::with_parts(fake.clone(), None, counting);
        assert_eq!(STARTS.load(Ordering::SeqCst), 0, "nothing until there is something to do");
        for n in 0..5 {
            finder.ask(f64::from(n), "words");
        }
        finder.warm();
        wait_until("the last answer", || finder.counts().taken >= 1 && finder.counts().sent >= 1);
        assert_eq!(STARTS.load(Ordering::SeqCst), 1);
        finder.close();
    }

    #[test]
    fn when_the_thread_cannot_be_started_the_request_is_answered_as_unavailable_at_once() {
        fn failing(_: Arc<Inner>) -> std::io::Result<()> {
            Err(std::io::Error::other("no thread"))
        }
        let fake = Fake::new();
        let finder = Finder::with_parts(fake.clone(), None, failing);
        finder.ask(5.0, "words");
        let told = fake.told();
        assert_eq!(told.len(), 1, "told on the calling thread, which only builds the answer");
        assert_eq!((told[0].ask, told[0].set, told[0].note), (5.0, 0, Some("unavailable")));
        assert!(lock(&fake.searched).is_empty());
        // The next one tries again.
        finder.ask(6.0, "words");
        assert_eq!(fake.told().len(), 2);
        // A warm-up with no thread does nothing and says nothing.
        finder.warm();
        assert_eq!(fake.warmed.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_warm_up_asks_the_engine_to_get_ready_only_while_finding_files_is_on() {
        let fake = Fake::new();
        let finder = finder_with(&fake);
        finder.warm();
        wait_until("the warm-up", || fake.warmed.load(Ordering::SeqCst) == 1);
        assert_eq!(finder.counts().warm_ups, 1);
        fake.on.store(false, Ordering::SeqCst);
        finder.warm();
        // Give the thread time to have looked: a request after it is answered after the warm-up was judged.
        finder.ask(1.0, "words");
        wait_until("the answer", || fake.told().len() == 1);
        assert_eq!(fake.warmed.load(Ordering::SeqCst), 1, "off: no warm-up");
        assert!(lock(&fake.searched).is_empty());
        finder.close();
    }

    #[test]
    fn the_engine_is_only_ever_called_from_the_finders_own_thread() {
        struct Names(Mutex<Vec<Option<String>>>);
        impl Port for Names {
            fn search(&self, _: &str, _: usize) -> Result<Vec<FileHit>, SearchError> {
                lock(&self.0).push(thread::current().name().map(str::to_owned));
                Ok(vec![])
            }
            fn warm_up(&self) {
                lock(&self.0).push(thread::current().name().map(str::to_owned));
            }
            fn files_on(&self) -> bool {
                true
            }
            fn tell(&self, _: &Answer) {}
        }
        let port = Arc::new(Names(Mutex::new(Vec::new())));
        let finder = Finder::with_parts(port.clone(), None, start_thread);
        finder.warm();
        finder.ask(1.0, "words");
        wait_until("both calls", || finder.counts().searches == 1 && lock(&port.0).len() == 2);
        assert!(lock(&port.0).iter().all(|name| name.as_deref() == Some("wowos-find")));
        finder.close();
    }

    #[test]
    fn the_line_of_the_report_has_numbers_and_one_word_and_no_text() {
        let counts = Counts { asked: 9, replaced: 2, taken: 7, searches: 5, sent: 4, stale: 2, warm_ups: 1, set: 3, kept: 2, note: "slow" };
        assert_eq!(counts.line(), "find taken=7 searches=5 sent=4 stale=2 set=3 kept=2 note=slow asked=9 replaced=2 warm-ups=1");
    }

    // Opening ---------------------------------------------------------------------------------------------------------

    #[test]
    fn what_is_done_with_a_hit_is_decided_by_this_table_alone() {
        let file = hit("Notes.txt", false);
        let folder = hit("Reports", true);
        let mut program = hit("setup.exe", false);
        program.runs = true;
        for (found, reveal, runs_now, expected, why) in [
            (&folder, false, false, Do::OpenFolder, "a folder is opened"),
            (&folder, true, false, Do::OpenFolder, "also when a reveal was asked: a folder is opened"),
            (&folder, false, true, Do::OpenFolder, "a folder whose name ends like a program is still a folder"),
            (&file, false, false, Do::Open, "a document is opened"),
            (&file, true, false, Do::Show, "a reveal only ever makes it safer"),
            (&program, false, false, Do::Show, "a program is shown in its folder"),
            (&program, true, false, Do::Show, "also when asked"),
            // The hit said it does not run; the library's rule, asked again about the path, says it does.
            (&file, false, true, Do::Show, "an extension that the rule says runs although the hit said not"),
            (&program, false, true, Do::Show, "and the other way round"),
        ] {
            assert_eq!(decide(found, reveal, runs_now), expected, "{why}");
        }
    }

    #[test]
    fn a_plan_hands_the_opener_the_job_that_fits_the_decision() {
        let file = hit("Notes.txt", false);
        let plan_of = |found: &FileHit, reveal, runs_now| plan(found, reveal, runs_now).expect("a good path");
        let open = plan_of(&file, false, false);
        assert_eq!(open.job, Job::Open { target: file.path.clone(), check: true, folder: false });
        assert_eq!(open.what, "open a file, kind=txt");
        assert_eq!(open.key, file.path.to_lowercase());
        let show = plan_of(&file, true, false);
        assert_eq!(show.job, Job::Reveal { path: file.path.clone(), check: true });
        assert_eq!(show.what, "show a file in its folder, kind=txt");
        assert_eq!(show.key, open.key, "the same item has the same key whatever is done with it");
        let folder = hit("Reports", true);
        let opened = plan_of(&folder, false, false);
        assert_eq!(opened.job, Job::Open { target: folder.path.clone(), check: true, folder: true });
        assert_eq!(opened.what, "open a file, kind=folder");
        // No name and no path in the words.
        assert!(!open.what.contains("Notes") && !open.what.contains("Users"));
    }

    #[test]
    fn a_path_that_is_not_one_the_program_would_hand_over_is_refused_before_anything_is_decided() {
        let good = [
            r"C:\Users\ann\Documents\Notes.txt",
            r"c:\Notes.txt",
            r"D:\Work\Budget 2026 (final).xlsx",
            r"\\server\share\dir\Notes.txt",
            r"\\server\share",
            r"C:\Users\ann\Documents\Reports\",
            "C:\\Users\\ann\\\u{e9}t\u{e9}.txt",
            r"C:\a b\c.d\e.f.g",
            // A whole drive, which can be kept in the dock as a folder can.
            r"E:\",
        ];
        for path in good {
            assert_eq!(check_path(path), Ok(()), "{path}");
        }
        for (path, problem) in [
            ("", Problem::Empty),
            (r"Documents\Notes.txt", Problem::NotAbsolute),
            ("Notes.txt", Problem::NotAbsolute),
            (r"\Notes.txt", Problem::NotAbsolute),
            ("C:Notes.txt", Problem::NotAbsolute),
            ("C:", Problem::NotAbsolute),
            ("C:/Users/ann/Notes.txt", Problem::NotAbsolute),
            ("https://example.com/a.txt", Problem::NotAbsolute),
            ("http:\\\\example.com\\a.txt", Problem::NotAbsolute),
            ("file:///C:/Windows/System32/cmd.exe", Problem::NotAbsolute),
            ("shell:Downloads", Problem::NotAbsolute),
            (r"shell:AppsFolder\x", Problem::NotAbsolute),
            ("ms-settings:display", Problem::NotAbsolute),
            ("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", Problem::NotAbsolute),
            (r"\\?\C:\Windows\System32\cmd.exe", Problem::NotAbsolute),
            (r"\\.\pipe\x", Problem::NotAbsolute),
            (r"\\server", Problem::NotAbsolute),
            (r"\\server\", Problem::NotAbsolute),
            (r"\\\share\x", Problem::NotAbsolute),
            ("1:\\x.txt", Problem::NotAbsolute),
            ("C:\\Users\\ann\\a\nb.txt", Problem::Control),
            ("C:\\Users\\ann\\a\0b.txt", Problem::Control),
            ("C:\\Users\\ann\\a\tb.txt", Problem::Control),
            ("C:\\Users\\ann\\a\u{7f}b.txt", Problem::Control),
            ("C:\\Users\\ann\\a\u{85}b.txt", Problem::Control),
            (r"C:\Users\ann\a<b.txt", Problem::Illegal),
            (r"C:\Users\ann\a|b.txt", Problem::Illegal),
            (r"C:\Users\ann\a*.txt", Problem::Illegal),
            (r"C:\Users\ann\a?.txt", Problem::Illegal),
            ("C:\\Users\\ann\\a\"b.txt", Problem::Illegal),
            (r"C:\Users/ann\a.txt", Problem::Illegal),
            (r"C:\Users\ann\a.txt:stream", Problem::Illegal),
            (r"C:\Users\ann\setup.exe:Zone.Identifier", Problem::Illegal),
            (r"\\server\share\a:b.txt", Problem::Illegal),
            (r"C:\Users\ann\..\Windows\cmd.exe", Problem::DotPart),
            (r"C:\Users\.\ann\a.txt", Problem::DotPart),
            (r"C:\Users\ann\..", Problem::DotPart),
            (r"\\server\share\..\x", Problem::DotPart),
            (r"C:\Users\ann\setup.exe.", Problem::EndsBad),
            (r"C:\Users\ann\setup.exe ", Problem::EndsBad),
            (r"C:\Users\ann\setup.exe..", Problem::EndsBad),
            (r"C:\Users\ann\folder.\", Problem::EndsBad),
        ] {
            assert_eq!(check_path(path), Err(problem), "{path:?}");
        }
        assert_eq!(check_path(&format!("C:\\{}", "a".repeat(40_000))), Err(Problem::TooLong));
        // A refused path gets no plan at all.
        let mut odd = hit("Notes.txt", false);
        odd.path = "https://example.com/Notes.txt".into();
        assert_eq!(plan(&odd, false, false), Err(Problem::NotAbsolute));
    }

    #[test]
    fn the_kind_in_the_dry_line_is_a_short_word_and_never_a_name() {
        assert_eq!(kind_word(&hit("Notes.TXT", false)), "txt");
        assert_eq!(kind_word(&hit("Reports", true)), "folder");
        let mut none = hit("README", false);
        none.ext = String::new();
        assert_eq!(kind_word(&none), "none");
        // Whatever stands after the last dot of a name that is no well-known kind is not repeated.
        let mut odd = hit("x.txt", false);
        for ext in ["\u{e9}t\u{e9}", "a b", "smith", "acme2026", "searchconnector-ms", "TXT"] {
            odd.ext = ext.into();
            assert_eq!(kind_word(&odd), "other", "{ext}");
        }
        let mut sorted = KINDS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), KINDS.len(), "a repeated kind");
        assert!(KINDS.iter().all(|kind| kind.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())));
    }

    #[test]
    fn numbers_from_a_page_must_be_whole_and_not_negative_to_name_a_set_or_a_row() {
        assert_eq!(whole(0.0), Some(0));
        assert_eq!(whole(1.0), Some(1));
        assert_eq!(whole(4.0), Some(4));
        assert_eq!(whole(9_007_199_254_740_992.0), Some(9_007_199_254_740_992));
        for bad in [-1.0, -0.5, 0.5, 1.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, 9_007_199_254_740_994.0] {
            assert_eq!(whole(bad), None, "{bad}");
        }
        // Minus zero is zero.
        assert_eq!(whole(-0.0), Some(0));
    }

    #[test]
    fn how_a_call_ends_is_what_the_page_is_told() {
        assert_eq!(answer_for(Some(Outcome::Done)), Ok(Did { did: "opened" }));
        assert_eq!(answer_for(Some(Outcome::Revealed)), Ok(Did { did: "revealed" }));
        assert_eq!(answer_for(Some(Outcome::Gone)), Err("gone"));
        assert_eq!(answer_for(Some(Outcome::Failed(5))), Err("failed"));
        assert_eq!(answer_for(Some(Outcome::Failed(0))), Err("failed"));
        assert_eq!(answer_for(Some(Outcome::Declined)), Ok(Did { did: "started" }), "the person's own no is no failure");
        assert_eq!(answer_for(None), Ok(Did { did: "started" }), "no outcome in time: it goes on by itself");
        assert_eq!(answer_for_refusal(Refused::Same), Ok(Did { did: "started" }), "a second Enter on the same item");
        assert_eq!(answer_for_refusal(Refused::Full), Err("failed"));
        assert_eq!(serde_json::to_value(Did { did: "opened" }).unwrap(), serde_json::json!({ "did": "opened" }));
    }
}
