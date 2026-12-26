//! The files that the person chooses in Windows' own windows: a settings file to write and to read, and the folder of pictures for the
//! wallpaper.
//!
//! A settings file is `{"wowos": "settings", "version": 1, "settings": {...}}` (one that was saved while the program was called Oriel has
//! `"oriel"` in the place of `"wowos"`, and is read all the same). It holds every setting that may travel: not the dock's apps,
//! what starts at sign-in, the taskbar, the address of the person's own web engine, what Search has learned, or anything of the wallpaper (the
//! picture on the desktop is this computer's, and a file that was made on another one, or sent by a friend, must not change it: `carry: false`
//! in the table). A file that is read is taken name by name through the same refusals as `set_setting`, so that what does not fit is left out
//! and the rest comes; what was taken can be taken back with one Undo. Nothing is ever taken from a file without the table's say-so, and a path
//! is never told to a page.
//!
//! Every window that has the person choose goes through [`ask`], which is the one place that shows one: a development build can answer it
//! (`WOWOS_CHOOSE`), and a dry run shows none.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use wowos_shell::folders::{self, Answer, Ask};
use wowos_shell::journal::{self, What};
use wowos_shell::model::{Settings, WallpaperSource};
use wowos_shell::settings::{self, table};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tauri::{State, WebviewWindow};

use crate::commands::{blocking, make_change, note_thread};
use crate::store::{Shared, lock};
use crate::{dry, finder, wallpapers};

type Core<'a> = State<'a, Arc<Shared>>;

/// What the file says about itself.
const KIND: &str = "settings";
/// The version of the file that this program writes and reads. A later one is not read: it may mean things that would be misread.
const VERSION: u64 = 1;
/// The most that a file may be and still be read.
pub const MOST_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// The code for a change to the folder source while no folder has been chosen: `wallpaper.source` = `folder` is refused until then.
pub const NO_FOLDER: &str = "wallpaper:no-folder";

/// What the person is told came of a command that has them choose.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "did", rename_all = "lowercase")]
pub enum Done {
    Saved,
    /// How many settings the file brought, and how many of what it holds were left out.
    Loaded { came: usize, left: usize },
    Chosen,
    Cancelled,
}

/// Has the person choose what `what` says, in Windows' own window: the one place that shows one. In a development build `WOWOS_CHOOSE` answers
/// in the person's place; a dry run shows no window and answers that nothing was chosen. Waits for the person, so only on a thread of its own.
pub(crate) fn ask(what: Ask) -> Answer {
    // This answer comes BEFORE the dry switch, on purpose: it is the way in which the person who tests a development build answers a file window
    // in a dry run (`WOWOS_DRY` with `WOWOS_CHOOSE=<path>`), and what follows writes only to the path that was named there, never anywhere else
    // (`may_be_kept` has judged it). A dry run without `WOWOS_CHOOSE` shows no window and writes nothing. A release build never reads it.
    if let Some(answer) = folders::answered_by_environment() {
        return answer;
    }
    if dry::would("have a file or a folder chosen") {
        return Answer::Cancelled;
    }
    let _com = wowos_shell::com::ComGuard::apartment();
    folders::choose(what)
}

// The file ----------------------------------------------------------------------------------------

/// The text of a settings file for `settings`: every setting that may travel, nothing else.
pub fn file_text(settings: &Settings) -> String {
    let mut tree = serde_json::to_value(settings).unwrap_or_default();
    for entry in table().entries().iter().filter(|entry| !entry.carry) {
        let mut parts: Vec<&str> = entry.name.split('.').collect();
        let last = parts.pop().unwrap_or_default();
        let parent = parts.iter().try_fold(&mut tree, |at, part| at.get_mut(*part));
        if let Some(parent) = parent.and_then(Value::as_object_mut) {
            parent.remove(last);
        }
    }
    // A group of which nothing travels (the wallpaper's) is not written as an empty one.
    if let Some(groups) = tree.as_object_mut() {
        groups.retain(|_, group| !group.as_object().is_some_and(Map::is_empty));
    }
    serde_json::to_string_pretty(&json!({ "wowos": KIND, "version": VERSION, "settings": tree })).unwrap_or_default()
}

/// Why a file is not read: the words of the codes the page is answered with.
fn refused(code: &'static str) -> String {
    code.to_owned()
}

/// The settings that a file holds, or why it is not read: `file:too-large`, `file:not-ours` (not JSON, not a settings file of ours, or with
/// no settings in it) or `file:newer` (of a later version).
pub fn parse(bytes: &[u8]) -> Result<Map<String, Value>, String> {
    if bytes.len() as u64 > MOST_FILE_BYTES {
        return Err(refused("file:too-large"));
    }
    let Ok(Value::Object(mut file)) = serde_json::from_slice::<Value>(bytes) else { return Err(refused("file:not-ours")) };
    // The mark of today, or the one from when the program was called Oriel: a file saved then is still ours to read.
    if file.get("wowos").or_else(|| file.get("oriel")).and_then(Value::as_str) != Some(KIND) {
        return Err(refused("file:not-ours"));
    }
    match file.get("version").and_then(Value::as_u64) {
        Some(version) if version > VERSION => return Err(refused("file:newer")),
        Some(_) => {}
        None => return Err(refused("file:not-ours")),
    }
    match file.remove("settings") {
        Some(Value::Object(settings)) => Ok(settings),
        _ => Err(refused("file:not-ours")),
    }
}

/// How many values there are in a tree that are not themselves a group.
fn leaves(value: &Value) -> usize {
    match value {
        Value::Object(group) => group.values().map(leaves).sum(),
        _ => 1,
    }
}

/// What taking a file came to.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Taken {
    /// The names that were taken, in the order of the table.
    pub names: Vec<String>,
    /// How many values the file holds that were not taken: names that no setting has, or that do not travel, or that were refused.
    pub left: usize,
}

/// Whether a change from `before` to `after` is a switch to the pictures of a folder where none has been chosen. `has_folder` is asked only
/// when it matters, because it may read a file. For a change by a page; a settings file brings nothing of the wallpaper.
pub fn without_folder(before: &Settings, after: &Settings, has_folder: impl FnOnce() -> bool) -> Result<(), String> {
    let switched = before.wallpaper.source != WallpaperSource::Folder && after.wallpaper.source == WallpaperSource::Folder;
    if switched && !has_folder() { Err(NO_FOLDER.to_owned()) } else { Ok(()) }
}

/// Takes into `current` what the `file` holds, name by name: a name goes through the same refusals as `set_setting`, and one that is refused
/// leaves the rest alone. Only names of the table that travel are taken, in its order (none of the wallpaper's: a file does not change what is on
/// the desktop). Never the dock's pins, which are not a setting's to change.
pub fn take(current: &mut Settings, file: &Map<String, Value>) -> Taken {
    let whole = Value::Object(file.clone());
    let total = leaves(&whole);
    let mut taken = Taken::default();
    for entry in table().entries().iter().filter(|entry| entry.carry) {
        let Some(value) = whole.pointer(&format!("/{}", entry.name.replace('.', "/"))).filter(|value| !value.is_object()) else { continue };
        let mut next = current.clone();
        let pins = next.dock.pins.clone();
        if settings::apply(&mut next, &entry.name, value.clone()).is_err() || next.dock.pins != pins {
            continue;
        }
        *current = next;
        taken.names.push(entry.name.clone());
    }
    taken.left = total.saturating_sub(taken.names.len());
    taken
}

/// What `from` holds, but never more than one byte past `MOST_FILE_BYTES`: enough for `parse` to say that it is too large. So a file of any size,
/// or one that grows while it is read, takes no more memory than the most, which a look at its size beforehand would not hold to.
fn read_bounded(from: impl Read) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    from.take(MOST_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Reads and parses the file at `path`. Waits for the disk.
fn read(path: &str) -> Result<Map<String, Value>, String> {
    let file = std::fs::File::open(path).map_err(|_| "failed".to_owned())?;
    parse(&read_bounded(file).map_err(|_| "failed".to_owned())?)
}

// The folder of pictures --------------------------------------------------------------------------

/// The folder of pictures that the person chose for the wallpaper, on this computer. Kept in a small file of its own beside the wallpaper's
/// record, and in memory: the record belongs to the worker that draws, which reads it and writes it in steps.
pub struct PicturesFolder {
    /// Where it is kept: the usual place when there is none.
    path: Option<PathBuf>,
    /// None while the file has not been read.
    state: Mutex<Option<Option<String>>>,
}

#[derive(Serialize, Deserialize)]
struct FolderFile {
    /// Written as `wowos`; a file from when the program was called Oriel has `oriel` here, and is read all the same.
    #[serde(alias = "oriel")]
    wowos: String,
    version: u32,
    folder: String,
}

impl Default for PicturesFolder {
    fn default() -> Self {
        PicturesFolder { path: None, state: Mutex::new(None) }
    }
}

impl PicturesFolder {
    #[cfg(test)]
    fn at(path: PathBuf) -> PicturesFolder {
        PicturesFolder { path: Some(path), state: Mutex::new(None) }
    }

    fn path(&self) -> PathBuf {
        self.path.clone().unwrap_or_else(|| settings::local_dir().join("wallpaper-pictures.json"))
    }

    /// The folder, if one was chosen. The file is read the first time it is asked for.
    pub fn get(&self) -> Option<String> {
        let mut state = lock(&self.state);
        state
            .get_or_insert_with(|| {
                let text = std::fs::read_to_string(self.path()).ok()?;
                let file: FolderFile = serde_json::from_str(&text).ok()?;
                (file.wowos == "wallpaper-pictures" && finder::check_path(&file.folder).is_ok()).then_some(file.folder)
            })
            .clone()
    }

    /// Whether a folder was chosen.
    pub fn has(&self) -> bool {
        self.get().is_some()
    }

    /// Keeps `folder` as the one that was chosen. In a dry run it is kept in memory only, because the file is the person's.
    pub fn set(&self, folder: &str) {
        *lock(&self.state) = Some(Some(folder.to_owned()));
        if dry::would("keep the folder of the wallpaper pictures") {
            return;
        }
        let file = FolderFile { wowos: "wallpaper-pictures".to_owned(), version: 1, folder: folder.to_owned() };
        let path = self.path();
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, serde_json::to_string(&file).unwrap_or_default()));
        if let Err(error) = written {
            log::warn!("the folder of the wallpaper pictures could not be kept: {error}");
        }
    }
}

// The commands ------------------------------------------------------------------------------------

/// Only Settings may have the person choose a file, or a folder of pictures.
fn may_choose(label: &str) -> bool {
    label == wallpapers::WINDOW
}

/// Writes the settings that travel into a file the person chooses. Rejects `busy` (a window of the kind is open already) and `failed`.
#[tauri::command]
pub async fn save_settings_file(window: WebviewWindow, shared: Core<'_>) -> Result<Done, String> {
    if !may_choose(window.label()) {
        return Err("settings only".into());
    }
    let shared: Arc<Shared> = shared.inner().clone();
    blocking(move || {
        note_thread("save_settings_file");
        let path = match ask(Ask::SaveSettings) {
            Answer::Path { path, .. } => path,
            Answer::Cancelled => return Ok(Done::Cancelled),
            Answer::Busy => return Err("busy".to_owned()),
        };
        write_file(Path::new(&path), &file_text(&shared.settings()))?;
        Ok(Done::Saved)
    })
    .await?
}

/// Writes `text` to the file at `path`, which the person has just chosen to write to, and has been asked in Windows' window whether to replace.
/// It is written to a new file beside it, flushed, and only then put in the place of the old one, so that a cut or a full disk leaves the file that
/// was there whole. Where nothing can be written beside it (a folder that takes no new file) it is written into the file itself.
fn write_file(path: &Path, text: &str) -> Result<(), String> {
    write_beside(path, text).or_else(|_| std::fs::write(path, text)).map_err(|error| {
        log::warn!("the settings file could not be written: {:?}", error.kind());
        "failed".to_owned()
    })
}

/// The first way of [`write_file`]. A link is not replaced by a file, and a file that is beside already is not touched: both are written into.
fn write_beside(path: &Path, text: &str) -> std::io::Result<()> {
    if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(std::io::Error::other("a link is written into, not replaced"));
    }
    let name = path.file_name().ok_or_else(|| std::io::Error::other("no name to put beside"))?;
    let beside = path.with_file_name(format!("{}.{}.wowos-new", name.to_string_lossy(), std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&beside)?;
    let written = file.write_all(text.as_bytes()).and_then(|()| file.sync_all());
    drop(file);
    let done = written.and_then(|()| std::fs::rename(&beside, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    done
}

/// Reads the settings from a file the person chooses, name by name; what was taken can be taken back. Rejects `busy`, `file:not-ours`,
/// `file:newer`, `file:too-large` and `failed`.
#[tauri::command]
pub async fn load_settings_file(window: WebviewWindow, shared: Core<'_>) -> Result<Done, String> {
    if !may_choose(window.label()) {
        return Err("settings only".into());
    }
    let shared: Arc<Shared> = shared.inner().clone();
    blocking(move || {
        note_thread("load_settings_file");
        let path = match ask(Ask::OpenSettings) {
            Answer::Path { path, .. } => path,
            Answer::Cancelled => return Ok(Done::Cancelled),
            Answer::Busy => return Err("busy".to_owned()),
        };
        let file = read(&path)?;
        let mut taken = Taken::default();
        make_change(&shared, |current| {
            let before = current.clone();
            taken = take(current, &file);
            journal::record(&before, current, What::File, &taken.names);
        });
        Ok(Done::Loaded { came: taken.names.len(), left: taken.left })
    })
    .await?
}

/// Has the person choose a folder of pictures for the wallpaper, keeps it, and switches the wallpaper to the pictures in it. Rejects `busy`
/// and `failed`.
#[tauri::command]
pub async fn choose_pictures(window: WebviewWindow, shared: Core<'_>) -> Result<Done, String> {
    if !may_choose(window.label()) {
        return Err("settings only".into());
    }
    let shared: Arc<Shared> = shared.inner().clone();
    blocking(move || {
        note_thread("choose_pictures");
        let folder = match ask(Ask::Folder) {
            Answer::Path { path, .. } => path,
            Answer::Cancelled => return Ok(Done::Cancelled),
            Answer::Busy => return Err("busy".to_owned()),
        };
        // The same check as for a folder that is kept in the dock: a path that Windows can be asked about.
        finder::check_path(&folder).map_err(|_| "failed".to_owned())?;
        shared.wallpaper_folder.set(&folder);
        make_change(&shared, |current| current.wallpaper.source = WallpaperSource::Folder);
        // The source may have been the folder already, and then the change above is none: the slideshow is set again from the folder just chosen.
        shared.wallpapers.folder_chosen(&shared);
        Ok(Done::Chosen)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use wowos_shell::model::DockPosition;

    use super::*;

    /// A folder of this test's own in the temporary folder, empty.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("wowos-settings-file-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// Settings that differ from the usual ones in a handful of places, among them some that do not travel.
    fn changed() -> Settings {
        let mut settings = Settings::default();
        settings.dock.size = 72;
        settings.dock.position = DockPosition::Left;
        settings.dock.pins = vec!["App.One".into(), "App.Two".into()];
        settings.search.learn = true;
        settings.search.web_address = "https://example.com/?q=%s".into();
        settings.general.start_at_login = true;
        settings.general.hide_taskbar = !Settings::default().general.hide_taskbar;
        settings.general.in_place = true;
        settings.appearance.glass = wowos_shell::model::GlassStep::Dense;
        settings.bar.items = vec!["battery".into(), "hub".into()];
        settings.dock.items.bin = wowos_shell::model::ItemPlace::Off;
        // The wallpaper is changed in every way that a page can change it: none of it may travel.
        settings.wallpaper.source = WallpaperSource::Drawn;
        settings.wallpaper.design = wowos_shell::model::WallpaperDesign::Silk;
        settings.wallpaper.change = wowos_shell::model::WallpaperChange::Day;
        settings.wallpaper.displays = wowos_shell::model::WallpaperDisplays::Own;
        settings.wallpaper.seed = 77;
        settings.wallpaper.hue = 90;
        settings
    }

    #[test]
    fn what_does_not_travel_is_not_in_the_file_and_what_does_is() {
        let text = file_text(&changed());
        let file: Value = serde_json::from_str(&text).unwrap();
        assert_eq!((file["wowos"].as_str(), file["version"].as_u64()), (Some("settings"), Some(1)));
        let inside = &file["settings"];
        for name in ["dock.pins", "general.startAtLogin", "general.hideTaskbar", "general.inPlace", "search.learn", "search.webAddress"] {
            assert!(inside.pointer(&format!("/{}", name.replace('.', "/"))).is_none(), "{name}");
        }
        // Nothing of the wallpaper, not even the empty group: the picture on the desktop is this computer's.
        assert!(inside.get("wallpaper").is_none(), "{inside}");
        assert!(!text.contains("\"silk\""), "nor a word of it in another place");
        assert_eq!((inside["dock"]["size"].as_u64(), inside["dock"]["position"].as_str()), (Some(72), Some("left")));
        assert_eq!(inside["dock"]["items"]["bin"], "off");
        assert_eq!(inside["bar"]["items"], json!(["battery", "hub"]));
        // What is not a setting is not there: the arrangement, the folders, the hidden apps, what can be taken back.
        for beside in ["grid", "folders", "gridHidden", "undo"] {
            assert!(inside.get(beside).is_none(), "{beside}");
        }
        assert!(!text.contains("App.One") && !text.contains("example.com"));
    }

    #[test]
    fn a_file_comes_back_as_the_settings_that_made_it_but_for_what_does_not_travel() {
        let mine = changed();
        let file = parse(file_text(&mine).as_bytes()).unwrap();
        let mut theirs = Settings::default();
        let taken = take(&mut theirs, &file);
        assert_eq!(taken.left, 0, "{:?}", taken);
        assert!(taken.names.len() > 60, "{}", taken.names.len());
        // The rest is what was not written: the pins, sign-in, the taskbar, what Search learned and the address of its own engine.
        let mut expected = mine.clone();
        expected.dock.pins = theirs.dock.pins.clone();
        let usual = Settings::default();
        (expected.search.learn, expected.search.web_address) = (usual.search.learn, usual.search.web_address);
        (expected.general.start_at_login, expected.general.hide_taskbar) = (usual.general.start_at_login, usual.general.hide_taskbar);
        expected.general.in_place = false;
        expected.wallpaper = usual.wallpaper;
        assert_eq!(theirs, expected);
        assert!(theirs.dock.pins.is_empty());
    }

    #[test]
    fn a_name_that_does_not_fit_is_left_and_the_rest_comes() {
        let file = parse(
            br#"{"wowos":"settings","version":1,"settings":{
                "dock":{"size":60,"position":"sideways","spacing":2.5,"pins":["x"]},
                "appearance":{"glass":"dense","nonsense":1},
                "search":{"learn":true,"webAddress":"https://evil.example/%s"},
                "general":{"startAtLogin":true,"inPlace":true},
                "wallpaper":{"source":"drawn","design":"silk","change":"day","displays":"own"},
                "madeup":{"a":[1,2],"b":{"c":3}}
            }}"#,
        )
        .unwrap();
        let mut now = Settings::default();
        let taken = take(&mut now, &file);
        assert_eq!((now.dock.size, now.dock.spacing, now.appearance.glass), (60, 2.5, wowos_shell::model::GlassStep::Dense));
        assert_eq!(now.dock.position, DockPosition::Bottom, "a word that is not one leaves the usual one");
        assert!(!now.search.learn && now.search.web_address.is_empty() && !now.general.start_at_login, "what does not travel is never taken");
        assert!(!now.general.in_place, "nobody's file takes the taskbar away: only Keep does, while the person tries it");
        assert!(now.dock.pins.is_empty());
        assert_eq!(now.wallpaper, Settings::default().wallpaper, "the picture on the desktop is not a file's to change");
        let mut names = taken.names.clone();
        names.sort();
        assert_eq!(names, ["appearance.glass", "dock.size", "dock.spacing"]);
        // Sixteen values in the file. Left: the sideways word, the pins, the unknown name, the two of Search, the two of General, the four of the
        // wallpaper and the made up two.
        assert_eq!(taken.left, 13);
    }

    #[test]
    fn a_file_that_is_not_ours_or_is_newer_or_is_too_large_is_refused_with_its_code() {
        let refuses = |text: &str| parse(text.as_bytes()).unwrap_err();
        assert_eq!(refuses("not json at all"), "file:not-ours");
        assert_eq!(refuses("[1,2,3]"), "file:not-ours");
        assert_eq!(refuses(r#"{"settings":{}}"#), "file:not-ours");
        assert_eq!(refuses(r#"{"wowos":"wallpaper","version":1,"settings":{}}"#), "file:not-ours");
        assert_eq!(refuses(r#"{"wowos":"settings","settings":{}}"#), "file:not-ours", "no version");
        assert_eq!(refuses(r#"{"wowos":"settings","version":"1","settings":{}}"#), "file:not-ours");
        assert_eq!(refuses(r#"{"wowos":"settings","version":1}"#), "file:not-ours", "no settings");
        assert_eq!(refuses(r#"{"wowos":"settings","version":1,"settings":[]}"#), "file:not-ours");
        assert_eq!(refuses(r#"{"wowos":"settings","version":2,"settings":{}}"#), "file:newer");
        assert!(parse(br#"{"wowos":"settings","version":1,"settings":{}}"#).is_ok());
        // A file that was saved while the program was called Oriel is read, and judged by the same rules.
        assert!(parse(br#"{"oriel":"settings","version":1,"settings":{}}"#).is_ok());
        assert_eq!(refuses(r#"{"oriel":"wallpaper","version":1,"settings":{}}"#), "file:not-ours");
        assert_eq!(refuses(r#"{"oriel":"settings","version":2,"settings":{}}"#), "file:newer");
        assert_eq!(refuses(r#"{"wowos":"wallpaper","oriel":"settings","version":1,"settings":{}}"#), "file:not-ours", "today's mark decides");
        let mut big = br#"{"wowos":"settings","version":1,"settings":{"a":""#.to_vec();
        big.resize(MOST_FILE_BYTES as usize + 1, b'x');
        assert_eq!(parse(&big).unwrap_err(), "file:too-large");
    }

    #[test]
    fn a_file_is_read_from_the_disk_with_the_same_refusals() {
        let folder = folder("read");
        let path = folder.join("mine.json");
        write_file(&path, &file_text(&Settings::default())).unwrap();
        assert!(read(&path.to_string_lossy()).is_ok());
        std::fs::write(&path, "{").unwrap();
        assert_eq!(read(&path.to_string_lossy()).unwrap_err(), "file:not-ours");
        assert_eq!(read(&folder.join("gone.json").to_string_lossy()).unwrap_err(), "failed");
        std::fs::write(&path, vec![b' '; MOST_FILE_BYTES as usize + 1]).unwrap();
        assert_eq!(read(&path.to_string_lossy()).unwrap_err(), "file:too-large");
        std::fs::write(&path, vec![b' '; MOST_FILE_BYTES as usize]).unwrap();
        assert_eq!(read(&path.to_string_lossy()).unwrap_err(), "file:not-ours", "exactly the most is read, and is no settings file");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn no_more_is_read_of_a_file_than_one_byte_past_the_most_whatever_its_size() {
        // A reader that never ends, as a file that is larger than the memory, or grows while it is read: it ends after the most and one byte.
        let read = read_bounded(std::io::repeat(b' ').take(MOST_FILE_BYTES * 4)).unwrap();
        assert_eq!(read.len() as u64, MOST_FILE_BYTES + 1);
        assert_eq!(parse(&read).unwrap_err(), "file:too-large");
        assert_eq!(read_bounded(&b"short"[..]).unwrap(), b"short");
        assert_eq!(read_bounded(std::io::repeat(b' ').take(MOST_FILE_BYTES)).unwrap().len() as u64, MOST_FILE_BYTES);
        // And it is the way a chosen file is read.
        let own = include_str!("settings_file.rs");
        let read = &own[own.find("\nfn read(path: &str)").unwrap()..];
        assert!(read[..read.find("\n}\n").unwrap()].contains("read_bounded(file)"));
    }

    #[test]
    fn a_file_that_is_written_over_is_replaced_whole_through_a_file_beside_it_that_is_not_left() {
        let folder = folder("write");
        let path = folder.join("mine.json");
        std::fs::write(&path, "what was there").unwrap();
        write_file(&path, "what is there now").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "what is there now");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "nothing is left beside it");
        // A file that is new is made.
        let fresh = folder.join("new.json");
        write_file(&fresh, "x").unwrap();
        assert_eq!(std::fs::read_to_string(&fresh).unwrap(), "x");
        // Not replaceable (read-only): it fails, what was there is whole and nothing is left beside it.
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&path, permissions.clone()).unwrap();
        assert_eq!(write_file(&path, "lost").unwrap_err(), "failed");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "what is there now");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "nothing is left beside it");
        permissions.set_readonly(false);
        std::fs::set_permissions(&path, permissions).unwrap();
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn where_a_file_cannot_be_written_beside_it_is_written_into_and_what_is_there_is_never_touched() {
        let folder = folder("write-into");
        let path = folder.join("mine.json");
        std::fs::write(&path, "what was there").unwrap();
        // The name that would be used beside it is taken already by something else: that is left as it is.
        let taken = folder.join(format!("mine.json.{}.wowos-new", std::process::id()));
        std::fs::write(&taken, "somebody's own").unwrap();
        write_file(&path, "what is there now").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "what is there now");
        assert_eq!(std::fs::read_to_string(&taken).unwrap(), "somebody's own");
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn what_a_file_brought_is_taken_back_with_one_undo() {
        let file = parse(br#"{"wowos":"settings","version":1,"settings":{"dock":{"size":40},"appearance":{"glass":"dense"}}}"#).unwrap();
        let mut now = Settings::default();
        let before = now.clone();
        let taken = take(&mut now, &file);
        journal::record(&before, &mut now, What::File, &taken.names);
        assert_eq!((now.dock.size, now.undo.as_ref().map(|journal| journal.what)), (40, Some(What::File)));
        journal::undo(&mut now);
        assert_eq!(now, before);
    }

    #[test]
    fn a_file_never_touches_the_wallpaper_whatever_it_holds() {
        // Every name of the wallpaper stays where it is: one by one, each with a value that is not the usual one, and all at once.
        let names: Vec<_> = table().entries().iter().filter(|entry| entry.name.starts_with("wallpaper.")).collect();
        assert!(names.len() >= 11 && names.iter().all(|entry| !entry.carry), "{}", names.len());
        let mut all = Map::new();
        let mut wallpaper = Map::new();
        for entry in &names {
            let usual = &entry.default;
            let other = match usual {
                Value::Bool(yes) => json!(!yes),
                Value::Number(_) => json!(entry.min.unwrap_or(0.0) + entry.step.unwrap_or(1.0) * 4.0),
                _ => json!(entry.words.iter().find(|word| usual.as_str() != Some(word.as_str())).expect("a word that is not the usual one")),
            };
            let key = entry.name.trim_start_matches("wallpaper.").to_owned();
            let file = parse(json!({ "wowos": "settings", "version": 1, "settings": { "wallpaper": { key.clone(): other.clone() } } }).to_string().as_bytes()).unwrap();
            let mut now = Settings::default();
            let taken = take(&mut now, &file);
            assert_eq!((&now, taken.names.len(), taken.left), (&Settings::default(), 0, 1), "{}", entry.name);
            wallpaper.insert(key, other);
        }
        all.insert("wallpaper".to_owned(), Value::Object(wallpaper));
        let mut now = Settings::default();
        assert_eq!(take(&mut now, &all).names, Vec::<String>::new());
        assert_eq!(now, Settings::default());
        // A file made on a computer where the source was a folder says nothing to this one.
        let file = parse(br#"{"wowos":"settings","version":1,"settings":{"wallpaper":{"source":"folder"}}}"#).unwrap();
        let mut mine = Settings::default();
        mine.wallpaper.source = WallpaperSource::Drawn;
        let before = mine.clone();
        take(&mut mine, &file);
        assert_eq!(mine, before);
    }

    #[test]
    fn a_change_to_the_folder_source_is_refused_with_its_code_until_one_is_chosen() {
        let before = Settings::default();
        let mut after = before.clone();
        after.wallpaper.source = WallpaperSource::Folder;
        assert_eq!(without_folder(&before, &after, || false), Err("wallpaper:no-folder".to_owned()));
        assert_eq!(without_folder(&before, &after, || true), Ok(()));
        // A setting that is at the folder already can be left there and its other settings changed.
        assert_eq!(without_folder(&after, &after, || false), Ok(()));
        // Not asked when the source is not changed to the folder.
        let mut drawn = before.clone();
        drawn.wallpaper.source = WallpaperSource::Drawn;
        assert_eq!(without_folder(&before, &drawn, || panic!("not asked")), Ok(()));
    }

    #[test]
    fn the_folder_is_kept_in_a_file_of_its_own_and_read_again_by_the_next_run() {
        let folder = folder("pictures");
        let path = folder.join("wallpaper-pictures.json");
        let kept = PicturesFolder::at(path.clone());
        assert!(!kept.has());
        let chosen = folder.join("Pictures").to_string_lossy().into_owned();
        kept.set(&chosen);
        assert_eq!(kept.get().as_deref(), Some(chosen.as_str()));
        assert_eq!(PicturesFolder::at(path.clone()).get().as_deref(), Some(chosen.as_str()));
        // A file that is not ours, or holds no path that can be used, is no folder.
        std::fs::write(&path, r#"{"wowos":"wallpaper-pictures","version":1,"folder":"..\\up"}"#).unwrap();
        assert!(!PicturesFolder::at(path.clone()).has());
        std::fs::write(&path, r#"{"wowos":"something","version":1,"folder":"C:\\Pictures"}"#).unwrap();
        assert!(!PicturesFolder::at(path.clone()).has());
        // One that was written while the program was called Oriel still says which folder was chosen.
        std::fs::write(&path, serde_json::json!({ "oriel": "wallpaper-pictures", "version": 1, "folder": chosen }).to_string()).unwrap();
        assert_eq!(PicturesFolder::at(path).get().as_deref(), Some(chosen.as_str()));
        let _ = std::fs::remove_dir_all(folder);
    }

    /// An uninstall that has to leave the folder for a record deletes this file by name, and what Search has learned (`used.rs` holds those names). Those
    /// three are all that the script deletes file by file: each by its full path, without a wildcard and without waiting for a restart.
    #[test]
    fn the_uninstaller_deletes_this_file_and_two_others_by_name_and_no_more() {
        let script = include_str!("../installer/hooks.nsh");
        let deleted: Vec<&str> = script.lines().map(str::trim).filter(|line| line.starts_with("Delete ")).collect();
        let ours = PicturesFolder::default().path();
        let ours = format!("Delete \"$LOCALAPPDATA\\WowOS\\{}\"", ours.file_name().unwrap().to_string_lossy());
        let learned = [r#"Delete "$LOCALAPPDATA\WowOS\used.json""#, r#"Delete "$LOCALAPPDATA\WowOS\used.json.tmp""#];
        assert_eq!(deleted, [learned[0], learned[1], ours.as_str()]);
    }

    #[test]
    fn a_dry_run_keeps_the_folder_in_memory_and_writes_nothing() {
        let folder = folder("pictures-dry");
        let path = folder.join("wallpaper-pictures.json");
        let kept = PicturesFolder::at(path.clone());
        let chosen = folder.join("Pictures").to_string_lossy().into_owned();
        dry::forced(|| kept.set(&chosen));
        assert!(kept.has() && !path.exists());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_dry_run_shows_no_window_and_a_development_build_can_be_answered() {
        assert_eq!(dry::forced(|| ask(Ask::SaveSettings)), Answer::Cancelled);
    }

    #[test]
    fn only_settings_may_have_a_file_chosen() {
        assert!(may_choose("settings"));
        for label in ["search", "grid", "dock", "bar", ""] {
            assert!(!may_choose(label), "{label}");
        }
    }

    #[test]
    fn the_answers_are_written_as_the_contract_has_them() {
        assert_eq!(serde_json::to_value(Done::Saved).unwrap(), json!({ "did": "saved" }));
        assert_eq!(serde_json::to_value(Done::Cancelled).unwrap(), json!({ "did": "cancelled" }));
        assert_eq!(serde_json::to_value(Done::Chosen).unwrap(), json!({ "did": "chosen" }));
        assert_eq!(serde_json::to_value(Done::Loaded { came: 4, left: 2 }).unwrap(), json!({ "did": "loaded", "came": 4, "left": 2 }));
    }
}
