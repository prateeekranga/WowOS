//! What Search is used to open, and how often, so that it puts the habits of the person a little higher.
//!
//! Only what is harmless is kept: known apps, the dock's three places, pages of Windows Settings and a few actions, never a file, a window,
//! a sum, something typed, a power action or quitting. At most 300 entries are kept, each `{what, weight, day}`; every use makes the weight
//! of an entry half of what it had been after thirty days and adds one. The file is `used.json` in the folder for this computer's own
//! files, and switching learning off, or `forget_used`, deletes it. Nothing is read at start: the file is read the first time it is
//! needed, and a file that cannot be read is an empty list.
//!
//! A dry run (`WOWOS_DRY`) keeps what it is told in memory and writes and deletes nothing, because the file is the person's.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use wowos_shell::settings;
use serde::{Deserialize, Serialize};
use tauri::{State, WebviewWindow};

use crate::commands::{blocking, note_thread};
use crate::store::{Shared, lock};
use crate::{dry, wallpapers};

/// The most entries that are kept.
pub const MOST_KEPT: usize = 300;
/// The most that Search is told of when it opens: the heaviest.
pub const MOST_SHOWN: usize = 100;
/// How many days it takes for what has not been used since to be worth half as much.
const HALF_LIFE_DAYS: f64 = 30.0;
/// What weighs less than this has been forgotten by its own age, and is not told or kept.
const FORGOTTEN: f64 = 0.05;
/// The most that a file of this kind can be: far more than 300 short entries.
const MOST_FILE_BYTES: u64 = 256 * 1024;

/// The dock's own places that a row can stand for.
const PLACES: [&str; 3] = ["files", "downloads", "bin"];
/// The actions that can be learned: each only opens something of WowOS's or changes the look, and none of them can lose anything.
const ACTIONS: [&str; 8] =
    ["toggle-theme", "show-desktop", "open-grid", "open-overview", "open-app-overview", "open-hub", "open-today", "next-wallpaper"];
/// The longest `what` there can be, so that nothing long is ever written down.
const MOST_WHAT: usize = 200;

/// Whether this is something that may be learned. `known_app` says whether an id is that of an app that is installed or in the dock.
pub fn allowed(what: &str, known_app: impl Fn(&str) -> bool) -> bool {
    if what.is_empty() || what.len() > MOST_WHAT || what.chars().any(char::is_control) {
        return false;
    }
    match what.split_once(':') {
        Some(("app", id)) => !id.is_empty() && known_app(id),
        Some(("item", id)) => PLACES.contains(&id),
        // Only the pages of Windows' own Settings, in their short form: `ms-settings:display`.
        Some(("setting", uri)) => uri
            .strip_prefix("ms-settings:")
            .is_some_and(|page| !page.is_empty() && page.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))),
        Some(("action", id)) => ACTIONS.contains(&id),
        _ => false,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    what: String,
    weight: f64,
    /// The day of the last use, counted from 1 January 1970.
    day: u32,
}

/// One entry as Search is told of it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Weighted {
    pub what: String,
    pub weight: f64,
}

/// The whole file.
#[derive(Default, Serialize, Deserialize)]
struct OnDisk {
    #[serde(default)]
    used: Vec<Entry>,
}

/// The weight of an entry on `today`.
fn weight_on(entry: &Entry, today: u32) -> f64 {
    let days = f64::from(today.saturating_sub(entry.day));
    if entry.weight.is_finite() { entry.weight.max(0.0) * 0.5_f64.powf(days / HALF_LIFE_DAYS) } else { 0.0 }
}

/// One more use of `what` on `today`: the weight it had, aged to today, and one more. A new entry weighs one. The lightest go when there are
/// more than [`MOST_KEPT`].
fn bump(entries: &mut Vec<Entry>, what: &str, today: u32) {
    match entries.iter_mut().find(|entry| entry.what == what) {
        Some(entry) => {
            entry.weight = weight_on(entry, today) + 1.0;
            entry.day = today;
        }
        None => entries.push(Entry { what: what.to_owned(), weight: 1.0, day: today }),
    }
    if entries.len() > MOST_KEPT {
        // The lightest, and of those the oldest, go first.
        entries.sort_by(|a, b| weight_on(b, today).total_cmp(&weight_on(a, today)).then(b.day.cmp(&a.day)).then(a.what.cmp(&b.what)));
        entries.truncate(MOST_KEPT);
    }
}

/// The heaviest `most` of the entries, aged to `today`, the heaviest first. What has been forgotten by its age is not among them.
fn heaviest(entries: &[Entry], today: u32, most: usize) -> Vec<Weighted> {
    let mut all: Vec<Weighted> =
        entries.iter().map(|entry| Weighted { what: entry.what.clone(), weight: weight_on(entry, today) }).filter(|w| w.weight >= FORGOTTEN).collect();
    all.sort_by(|a, b| b.weight.total_cmp(&a.weight).then(a.what.cmp(&b.what)));
    all.truncate(most);
    all
}

/// What is in a file: the entries that are well made. A file that cannot be read, is too large, or is not what it should be is an empty list.
fn read(path: &Path) -> Vec<Entry> {
    let Ok(meta) = std::fs::metadata(path) else { return Vec::new() };
    if meta.len() > MOST_FILE_BYTES {
        return Vec::new();
    }
    let Some(file) = std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str::<OnDisk>(&text).ok()) else { return Vec::new() };
    let mut seen = std::collections::HashSet::new();
    let mut entries: Vec<Entry> = file
        .used
        .into_iter()
        .filter(|entry| entry.weight.is_finite() && entry.weight > 0.0 && allowed(&entry.what, |_| true) && seen.insert(entry.what.clone()))
        .collect();
    entries.truncate(MOST_KEPT);
    entries
}

/// Where the entries are written first, beside the file. A cut between the two steps of [`write`] leaves it behind with the whole list in it, so
/// that forgetting takes it away too.
fn beside(path: &Path) -> PathBuf {
    path.with_extension("json.tmp")
}

/// Writes the entries, all at once to a file beside it and then into place, so that a failure leaves the old file.
fn write(path: &Path, entries: &[Entry]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let text = serde_json::to_string(&OnDisk { used: entries.to_vec() }).map_err(std::io::Error::other)?;
    let beside = beside(path);
    std::fs::write(&beside, text)?;
    std::fs::rename(&beside, path)
}

/// The day number now: whole days since 1 January 1970, as Windows' clock says.
fn today() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| (since.as_secs() / 86_400) as u32)
}

struct Held {
    entries: Vec<Entry>,
    /// Whether the file has been read.
    loaded: bool,
}

/// What Search has been used to open.
pub struct Used {
    /// Where the file is: the usual place when there is none.
    path: Option<PathBuf>,
    state: Mutex<Held>,
}

impl Default for Used {
    fn default() -> Self {
        Used { path: None, state: Mutex::new(Held { entries: Vec::new(), loaded: false }) }
    }
}

impl Used {
    /// A list kept in this file: for the tests, which never use the person's own.
    #[cfg(test)]
    pub fn at(path: PathBuf) -> Used {
        Used { path: Some(path), ..Used::default() }
    }

    fn path(&self) -> PathBuf {
        self.path.clone().unwrap_or_else(|| settings::local_dir().join("used.json"))
    }

    /// Runs `work` on the entries, reading the file first if that has not been done.
    fn with<T>(&self, work: impl FnOnce(&mut Vec<Entry>) -> T) -> T {
        let mut state = lock(&self.state);
        if !state.loaded {
            state.entries = read(&self.path());
            state.loaded = true;
        }
        work(&mut state.entries)
    }

    /// Notes one more use of `what`, which the caller has judged with [`allowed`], and keeps it.
    pub fn note(&self, what: &str) {
        self.note_on(what, today());
    }

    fn note_on(&self, what: &str, today: u32) {
        self.note_through(what, today, write);
    }

    /// [`note_on`](Used::note_on) with the way of keeping given. The keeping is done while the list is held, not after it has been copied: a
    /// Forget that came between the two would find the list empty and the file gone, and then the old list would be written back to the disk.
    fn note_through(&self, what: &str, today: u32, keep: impl FnOnce(&Path, &[Entry]) -> std::io::Result<()>) {
        self.with(|entries| {
            bump(entries, what, today);
            if dry::would("keep what Search is used to open") {
                return;
            }
            if let Err(error) = keep(&self.path(), entries) {
                log::warn!("what Search is used to open could not be kept: {error}");
            }
        });
    }

    /// What Search is told when it opens: the heaviest [`MOST_SHOWN`] while learning is on, and nothing while it is off.
    pub fn shown(&self, learning: bool) -> Vec<Weighted> {
        if !learning {
            return Vec::new();
        }
        self.top(MOST_SHOWN)
    }

    fn top(&self, most: usize) -> Vec<Weighted> {
        let today = today();
        self.with(|entries| heaviest(entries, today, most))
    }

    /// Forgets everything, in memory and on disk.
    pub fn forget(&self) {
        let mut state = lock(&self.state);
        state.entries.clear();
        state.loaded = true;
        if dry::would("forget what Search is used to open") {
            return;
        }
        // The file, and what a write that was cut short left beside it: that holds the whole list as well.
        for file in [self.path(), beside(&self.path())] {
            match std::fs::remove_file(&file) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => log::warn!("the file of what Search is used to open could not be deleted: {error}"),
            }
        }
    }

    /// How many entries there are. For the tests.
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.with(|entries| entries.len())
    }
}

type Core<'a> = State<'a, Arc<Shared>>;

/// The only window that can say what was used: Search's.
const SEARCH: &str = "search";

/// Why a row that was run is not learned: the page is told, and nothing is kept.
const NOT_LEARNED: &str = "not learned";

/// Search says that a row has been run, by its own key: `app:<id>`, `item:<id>`, `setting:<uri>` or `action:<id>`. Ignored while learning is
/// off; anything that may not be learned is refused. Only Search may say it.
#[tauri::command]
pub async fn note_used(window: WebviewWindow, shared: Core<'_>, what: String) -> Result<(), &'static str> {
    if window.label() != SEARCH {
        return Err("search only");
    }
    let shared: Arc<Shared> = shared.inner().clone();
    if !shared.learns() {
        return Ok(());
    }
    if !allowed(&what, |id| shared.is_listed(id) || shared.in_dock(id)) {
        return Err(NOT_LEARNED);
    }
    // The file is written on a thread of its own: a command that is asked on the main thread does not wait for the disk.
    blocking(move || {
        note_thread("note_used");
        shared.used.note(&what);
    })
    .await
    .map_err(|_| NOT_LEARNED)
}

/// Settings has the list of what Search is used to open forgotten, in memory and on disk. Only Settings may.
#[tauri::command]
pub async fn forget_used(window: WebviewWindow, shared: Core<'_>) -> Result<(), &'static str> {
    if window.label() != wallpapers::WINDOW {
        return Err("settings only");
    }
    let shared: Arc<Shared> = shared.inner().clone();
    blocking(move || {
        note_thread("forget_used");
        shared.used.forget();
    })
    .await
    .map_err(|_| "failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of this test's own in the temporary folder, empty.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("wowos-used-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn entry(what: &str, weight: f64, day: u32) -> Entry {
        Entry { what: what.into(), weight, day }
    }

    #[test]
    fn only_what_is_harmless_may_be_learned() {
        let known = |id: &str| id == "Contoso.Notes";
        for what in [
            "app:Contoso.Notes",
            "item:files",
            "item:downloads",
            "item:bin",
            "setting:ms-settings:display",
            "setting:ms-settings:network-wifi",
            "action:toggle-theme",
            "action:next-wallpaper",
        ] {
            assert!(allowed(what, known), "{what}");
        }
        for what in [
            "",
            "app:",
            "app:Unknown.App",
            "item:folder",
            "item:kept-folder-id",
            "file:C:\\a.txt",
            "window:12",
            "setting:https://example.com",
            "setting:ms-settings:",
            "setting:ms-settings:a b",
            "setting:ms-settings:display&calc",
            "action:shut-down",
            "action:sleep",
            "action:quit",
            "action:lock",
            "action:restart",
            "action:sign-out",
            "action:empty-bin",
            "own:general",
            "sum:1+1",
            "typed text",
            "app:Contoso.Notes\n",
        ] {
            assert!(!allowed(what, known), "{what:?}");
        }
        assert!(!allowed(&format!("setting:ms-settings:{}", "a".repeat(300)), known), "nothing long");
    }

    #[test]
    fn every_use_adds_one_and_what_was_there_loses_half_in_thirty_days() {
        let mut entries = Vec::new();
        bump(&mut entries, "app:a", 100);
        assert_eq!(entries, [entry("app:a", 1.0, 100)]);
        bump(&mut entries, "app:a", 100);
        assert_eq!(entries, [entry("app:a", 2.0, 100)]);
        bump(&mut entries, "app:a", 130);
        assert_eq!(entries, [entry("app:a", 2.0, 130)], "half of 2, and one");
        bump(&mut entries, "app:a", 190);
        assert!((entries[0].weight - 1.5).abs() < 1e-9, "{}", entries[0].weight);
    }

    #[test]
    fn what_is_told_is_aged_to_today_heaviest_first_and_never_more_than_asked() {
        let entries = [entry("a", 4.0, 100), entry("b", 1.0, 160), entry("c", 3.0, 130), entry("d", 1.0, 0)];
        let told = heaviest(&entries, 160, 100);
        // a: 4 x 0.25 = 1 (as heavy as b, which comes second by name), c: 1.5, d: forgotten.
        assert_eq!(told.iter().map(|w| w.what.as_str()).collect::<Vec<_>>(), ["c", "a", "b"]);
        assert!((told[0].weight - 1.5).abs() < 1e-9);
        assert_eq!(heaviest(&entries, 160, 2).len(), 2);
        assert!(heaviest(&[entry("x", f64::NAN, 1)], 5, 10).is_empty());
    }

    #[test]
    fn at_most_three_hundred_are_kept_and_the_lightest_go() {
        let mut entries: Vec<Entry> = (0..MOST_KEPT).map(|n| entry(&format!("app:{n}"), 2.0, 50)).collect();
        entries[7].weight = 0.5;
        bump(&mut entries, "app:new", 50);
        assert_eq!(entries.len(), MOST_KEPT);
        assert!(entries.iter().all(|entry| entry.what != "app:7"), "the lightest went");
        assert!(entries.iter().any(|entry| entry.what == "app:new"));
    }

    #[test]
    fn it_is_kept_in_a_file_and_read_again_by_the_next_run() {
        let folder = folder("kept");
        let path = folder.join("used.json");
        let used = Used::at(path.clone());
        used.note_on("app:a", 10);
        used.note_on("app:a", 10);
        used.note_on("item:bin", 10);
        assert!(path.exists());
        let again = Used::at(path);
        let told = again.with(|entries| heaviest(entries, 10, 100));
        assert_eq!(told.iter().map(|w| (w.what.as_str(), w.weight)).collect::<Vec<_>>(), [("app:a", 2.0), ("item:bin", 1.0)]);
        let _ = std::fs::remove_dir_all(folder);
    }

    /// An uninstall that has to leave the folder for a record deletes the list by name: by the names that are written here.
    #[test]
    fn the_uninstaller_deletes_the_list_by_both_names_that_it_can_have() {
        let script = include_str!("../installer/hooks.nsh");
        let list = Used::default().path();
        for file in [list.clone(), beside(&list)] {
            let line = format!("Delete \"$LOCALAPPDATA\\WowOS\\{}\"", file.file_name().unwrap().to_string_lossy());
            assert!(script.lines().any(|at| at.trim() == line), "the script has no line `{line}`");
        }
    }

    #[test]
    fn a_file_that_is_wrong_is_an_empty_list_and_a_good_one_is_cleaned() {
        let folder = folder("wrong");
        let path = folder.join("used.json");
        assert!(read(&path).is_empty(), "no file");
        std::fs::write(&path, "not json").unwrap();
        assert!(read(&path).is_empty());
        std::fs::write(&path, vec![b' '; MOST_FILE_BYTES as usize + 1]).unwrap();
        assert!(read(&path).is_empty(), "too large");
        // What cannot be learned is dropped even from a file, and so is a second line for the same thing, and a weight that is no number.
        let text = r#"{"used":[
            {"what":"app:a","weight":2.5,"day":9},
            {"what":"app:a","weight":9,"day":9},
            {"what":"action:shut-down","weight":3,"day":9},
            {"what":"item:bin","weight":-1,"day":9},
            {"what":"item:files","weight":1,"day":9}
        ]}"#;
        std::fs::write(&path, text).unwrap();
        let entries = read(&path);
        assert_eq!(entries, [entry("app:a", 2.5, 9), entry("item:files", 1.0, 9)]);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn forgetting_empties_the_list_and_deletes_the_file_and_asking_again_finds_nothing() {
        let folder = folder("forget");
        let path = folder.join("used.json");
        let used = Used::at(path.clone());
        used.note_on("app:a", today());
        assert!(path.exists() && used.count() == 1);
        used.forget();
        assert!(!path.exists() && used.count() == 0);
        // Not there to begin with is no failure.
        used.forget();
        assert!(Used::at(path).top(10).is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn forgetting_takes_away_what_a_write_that_was_cut_short_left_beside_the_file() {
        let folder = folder("forget-tmp");
        let path = folder.join("used.json");
        let used = Used::at(path.clone());
        used.note_on("app:a", today());
        // The power went between the two steps of a write: the whole list stands in the file beside the real one.
        std::fs::write(beside(&path), r#"{"used":[{"what":"app:a","weight":3,"day":9}]}"#).unwrap();
        used.forget();
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0, "nothing of what was learned is left on the disk");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_forget_that_comes_while_a_use_is_being_kept_waits_for_it_and_is_not_undone_by_it() {
        let folder = folder("forget-during");
        let path = folder.join("used.json");
        let used = Used::at(path.clone());
        used.note_on("app:a", today());
        let finished = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            used.note_through("app:b", today(), |path, entries| {
                let (started, wait_for_it) = std::sync::mpsc::channel::<()>();
                let (finished, used) = (&finished, &used);
                scope.spawn(move || {
                    started.send(()).unwrap();
                    used.forget();
                    finished.store(true, std::sync::atomic::Ordering::SeqCst);
                });
                wait_for_it.recv().unwrap();
                // Time for a Forget that is not held up to be done: a wait for what must not happen, which a slow computer cannot make wrong.
                std::thread::sleep(std::time::Duration::from_millis(150));
                assert!(!finished.load(std::sync::atomic::Ordering::SeqCst), "the Forget was done in the middle of keeping");
                write(path, entries)
            });
        });
        assert!(finished.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!path.exists(), "what the Forget deleted was not written back");
        assert_eq!(used.count(), 0);
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn while_learning_is_off_search_is_told_nothing() {
        let folder = folder("off");
        let used = Used::at(folder.join("used.json"));
        used.note_on("app:a", today());
        assert_eq!(used.shown(true).len(), 1);
        assert!(used.shown(false).is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_dry_run_keeps_it_in_memory_and_writes_and_deletes_nothing() {
        let folder = folder("dry");
        let path = folder.join("used.json");
        let used = Used::at(path.clone());
        dry::forced(|| used.note_on("app:a", 5));
        assert!(!path.exists());
        assert_eq!(used.count(), 1);
        used.note_on("app:b", 5);
        assert!(path.exists());
        dry::forced(|| used.forget());
        assert!(path.exists(), "the file stays");
        assert_eq!(used.count(), 0, "what is in memory goes");
        let _ = std::fs::remove_dir_all(folder);
    }
}
