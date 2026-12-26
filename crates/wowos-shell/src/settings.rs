//! The settings file: where it lives, reading it without ever failing, and writing it so that a
//! crash or power cut half-way cannot leave a broken file behind.
//!
//! Everything a person has set is in this one file, so one thing that the program does not understand in it must never cost
//! the rest. The file is read whole first. Only if that fails, and the file is of a version that this program reads, it is read
//! name by name, for every name of the table (`settings_table.json`): a value that fits is taken, one that does not is taken from the
//! last good copy, and failing that it is the usual value. The lists, and what stands beside `settings`, are read entry by entry.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dock_model::is_reserved;
use crate::folders;
use crate::journal::{self, Journal};
use crate::model::{
    BAR_ITEMS, Beside, GridItem, HUB_MODULES, HUB_SWITCHES, HUE_STEP, HUES, KeptFolder, MOST_WEB_ADDRESS, SEEDS, Settings,
};

/// Raised when the layout of the file changes in a way older versions cannot read. Version 2 is the first that has the settings of
/// `appearance`, `hub` and `wallpaper`, and `undo` beside `settings`; a file of version 1 is read as before.
const VERSION: u32 = 2;

/// The most apps the dock keeps pinned. A dock cannot show nearly this many; the limit is there so
/// that a damaged or hand-edited file cannot make start-up work through a hundred thousand of them.
pub const MAX_PINS: usize = 200;

/// The longest one pin may be, in bytes. An app's identifier or the path of its program is far
/// shorter; anything longer is not one.
pub const MAX_PIN_LEN: usize = 1024;

/// The most apps that the arrangement of the App Grid has, for the same reason as `MAX_PINS`.
pub const MAX_GRID_APPS: usize = 2000;

/// The longest that the name of a folder in the App Grid may be, in characters.
const MAX_FOLDER_NAME: usize = 60;

#[derive(Serialize, Deserialize)]
struct OnDisk {
    version: u32,
    settings: Settings,
    /// Beside the settings, which are also what the pages are told: see [`Beside`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    grid: Vec<GridItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    folders: Vec<KeptFolder>,
    #[serde(default, rename = "gridHidden", skip_serializing_if = "Vec::is_empty")]
    grid_hidden: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    undo: Option<Journal>,
}

impl OnDisk {
    fn new(mut settings: Settings) -> OnDisk {
        let Beside { grid, folders, grid_hidden, undo } = settings.take_beside();
        OnDisk { version: VERSION, settings, grid, folders, grid_hidden, undo }
    }

    fn into_settings(self) -> Settings {
        let OnDisk { version: _, mut settings, grid, folders, grid_hidden, undo } = self;
        settings.set_beside(Beside { grid, folders, grid_hidden, undo });
        settings
    }
}

/// The name of the program's folders, and the one they had while the program was called Oriel (up to 0.3.2).
const FOLDER: &str = "WowOS";
const FOLDER_BEFORE: &str = "Oriel";

/// What a run of the program leaves in its folder under each of the two places, and nothing else does: the settings
/// file, and the folder of the log, which every start makes before anything else.
const USED_ROAMING: &str = "settings.json";
const USED_LOCAL: &str = "logs";

fn system_folder(variable: &str) -> PathBuf {
    let used = if variable == "APPDATA" { USED_ROAMING } else { USED_LOCAL };
    folder_under(&std::env::var_os(variable).map(PathBuf::from).unwrap_or_else(std::env::temp_dir), used)
}

/// The program's folder in `base`. Somebody who used the program under its earlier name keeps the folder it made then:
/// their settings are in it, and so are the records that say how their taskbar and their wallpaper were, which a copy
/// from that time must go on finding in the same place. Nothing is moved or copied. Everybody else gets a folder with
/// today's name, and once the program has used that one (`used` lies in it) it is the one.
///
/// That a folder with today's name is there does not make it the one: the setup file puts the program itself into
/// `%LOCALAPPDATA%\WowOS`, and a person who had the earlier folder would lose sight of their records by installing.
fn folder_under(base: &Path, used: &str) -> PathBuf {
    let ours = base.join(FOLDER);
    if ours.join(used).exists() {
        return ours;
    }
    let before = base.join(FOLDER_BEFORE);
    if before.is_dir() { before } else { ours }
}

/// How the name of every variable begins that the program reads from its environment, and how it began while the
/// program was called Oriel (up to 0.3.2).
const VARIABLES: &str = "WOWOS_";
const VARIABLES_BEFORE: &str = "ORIEL_";

/// Takes over the variables that were named for the program while it was called Oriel: `ORIEL_PROFILE` counts as
/// `WOWOS_PROFILE`, and so on for every one of them, unless the one with today's name is set as well.
///
/// A script from that time sets `ORIEL_PROFILE`, `ORIEL_SAFE` or `ORIEL_DRY` to keep a trial away from the person's
/// settings and desktop. If the program stopped listening to them, such a trial would run on the real desktop.
///
/// Call it first in `main`: before anything reads the environment, and before a second thread runs.
pub fn adopt_earlier_variables() {
    for (name, value) in earlier_variables(std::env::vars_os()) {
        // SAFETY: the caller is at the very start of `main`, where this is the only thread of the process.
        unsafe { std::env::set_var(name, value) };
    }
}

/// What to set: for each `ORIEL_X` that has no `WOWOS_X` beside it, `WOWOS_X` with its value. Windows does not tell
/// capitals apart in these names.
fn earlier_variables(all: impl Iterator<Item = (OsString, OsString)>) -> Vec<(OsString, OsString)> {
    let all: Vec<(String, OsString)> = all.filter_map(|(name, value)| Some((name.into_string().ok()?, value))).collect();
    let begins = |name: &str, start: &str| name.get(..start.len()).is_some_and(|head| head.eq_ignore_ascii_case(start));
    all.iter()
        .filter(|(name, _)| begins(name, VARIABLES_BEFORE))
        .map(|(name, value)| (format!("{VARIABLES}{}", &name[VARIABLES_BEFORE.len()..]), value))
        .filter(|(today, _)| !all.iter().any(|(other, _)| other.eq_ignore_ascii_case(today)))
        .map(|(today, value)| (OsString::from(today), value.clone()))
        .collect()
}

/// The folder `WOWOS_PROFILE` names, if it names one: an empty value counts as none.
fn profile_of(value: Option<OsString>) -> Option<PathBuf> {
    value.filter(|p| !p.is_empty()).map(PathBuf::from)
}

/// Whether this run keeps everything in a profile folder of its own (`WOWOS_PROFILE`) instead of
/// the person's real settings. Whatever lies outside the profile, such as the list of programs
/// that start at sign-in, must be left alone then.
pub fn profile_in_use() -> bool {
    profile_of(std::env::var_os("WOWOS_PROFILE")).is_some()
}

fn folder(variable: &str, part: &str) -> PathBuf {
    // `WOWOS_PROFILE` names a folder to keep everything in instead: a throwaway profile for
    // trying things out or for tests, which then leave a person's real settings alone.
    match profile_of(std::env::var_os("WOWOS_PROFILE")) {
        Some(profile) => profile.join(part),
        None => system_folder(variable),
    }
}

/// Where settings are kept; follows the person between computers on a managed network.
pub fn roaming_dir() -> PathBuf {
    folder("APPDATA", "roaming")
}

/// Where caches, logs and markers are kept; stays on this computer.
pub fn local_dir() -> PathBuf {
    folder("LOCALAPPDATA", "local")
}

/// Where facts about this computer's desktop are kept, whatever profile is in use. A record
/// that the taskbar is hidden must be found by any copy of the program, however it was started.
pub fn machine_dir() -> PathBuf {
    system_folder("LOCALAPPDATA")
}

pub fn default_path() -> PathBuf {
    roaming_dir().join("settings.json")
}

fn backup_of(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

// The table ---------------------------------------------------------------------------------------

/// What kind of value a setting has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// True or false.
    Yes,
    /// A whole number from `min` to `max`.
    Whole,
    /// A number from `min` to `max`.
    Number,
    /// One of `words`.
    Word,
    /// A list of some of `words`, each once, in the person's order; may be empty.
    List,
    /// A key chord, or nothing for none.
    Chord,
    /// The apps pinned to the dock.
    Pins,
    /// True, false, or null for "as Windows has it".
    Clock,
    /// Text of at most `max` characters, which a rule of its own judges (the address of the person's own web search).
    Text,
}

/// One line of `settings_table.json`: a setting, and every word, range and default it has. Tests hold it equal to the types.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// The dotted path that a change names: `dock.size`.
    pub name: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub default: Value,
    /// The words of a word or of a list.
    #[serde(default)]
    pub words: Vec<String>,
    /// The range of a whole number or a number; the longest of a text, in characters.
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// A number is kept at a multiple of this, counted from zero: the value that is nearest is taken.
    pub step: Option<f64>,
    /// Besides `min` to `max`, 0 is a value too: "as many as fit".
    #[serde(default)]
    pub zero: bool,
    /// Whether a settings file that a person loads brings it. Not for what reaches outside the program or acts on Windows: the sign-in
    /// list, the taskbar, the dock's apps, where every web search goes, what Search has learned, and every name of the wallpaper (the picture
    /// on the desktop is this computer's, and a file that was made elsewhere must not change it; a style does, with its own tick).
    #[serde(default = "yes")]
    pub carry: bool,
    /// Whether a reset puts it at its usual value. Not for the dock's pins and what starts at sign-in, which are not a page's to reset.
    #[serde(default = "yes")]
    pub reset: bool,
    /// For the accent: the colour of each word that is one.
    #[serde(default)]
    pub colours: BTreeMap<String, String>,
}

fn yes() -> bool {
    true
}

/// Every setting there is, in the order of the file.
pub struct Table {
    entries: Vec<Entry>,
    index: HashMap<String, usize>,
}

impl Table {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn get(&self, name: &str) -> Option<&Entry> {
        self.index.get(name).map(|&at| &self.entries[at])
    }
}

/// The table, which is part of the program and is read once. A table that cannot be read (a fault of the program that its tests
/// catch) is an empty one: nothing is then read name by name, and no reset is allowed.
pub fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let entries: Vec<Entry> = serde_json::from_str(include_str!("settings_table.json")).unwrap_or_else(|error| {
            log::error!("the table of settings cannot be read: {error}");
            Vec::new()
        });
        let index = entries.iter().enumerate().map(|(at, entry)| (entry.name.clone(), at)).collect();
        Table { entries, index }
    })
}

/// The JSON pointer for a dotted name.
fn pointer(name: &str) -> String {
    format!("/{}", name.replace('.', "/"))
}

/// The value of the setting `name`, as the pages are told it. None when no setting has that name.
pub fn value_of(settings: &Settings, name: &str) -> Option<Value> {
    serde_json::to_value(settings).ok()?.pointer(&pointer(name)).cloned()
}

// Reading -----------------------------------------------------------------------------------------

/// What the text of a settings file comes to.
enum Text {
    /// All of it, as typed values.
    Whole(Settings),
    /// Not whole, but a settings file of a version this program reads, with settings in it: the file as JSON.
    Part(Value),
    /// Not one this program can use: not JSON, a version it does not read (a newer one may mean things that would be misread, so it is
    /// left alone and the last good copy is used), or nothing in it that is settings.
    No,
}

fn parse(text: &str) -> Text {
    if let Ok(on_disk) = serde_json::from_str::<OnDisk>(text) {
        return if on_disk.version <= VERSION { Text::Whole(on_disk.into_settings()) } else { Text::No };
    }
    match serde_json::from_str::<Value>(text) {
        Ok(file)
            if file.get("version").and_then(Value::as_u64).is_some_and(|version| version <= u64::from(VERSION))
                && file.get("settings").is_some_and(Value::is_object) =>
        {
            Text::Part(file)
        }
        _ => Text::No,
    }
}

/// What a file holds for a name.
enum Held<'a> {
    /// Nothing: the file is from before the setting, or leaves it out. That is the usual value, as it always was.
    Nothing,
    Value(&'a Value),
    /// The group it is in is not a group: there is something there, and it is not what could hold a setting.
    Wrong,
}

fn held<'a>(settings: &'a Value, name: &str) -> Held<'a> {
    let mut node = settings;
    for part in name.split('.') {
        match node {
            Value::Object(group) => match group.get(part) {
                Some(next) => node = next,
                None => return Held::Nothing,
            },
            _ => return Held::Wrong,
        }
    }
    Held::Value(node)
}

/// Whether `candidate` is a value that the setting `name` takes, judged as the typed settings judge it. `tree` is a complete set of
/// settings as JSON, which is what it is put into.
fn fits(tree: &Value, name: &str, candidate: &Value) -> bool {
    let mut probe = tree.clone();
    match probe.pointer_mut(&pointer(name)) {
        Some(slot) => *slot = candidate.clone(),
        None => return false,
    }
    serde_json::from_value::<Settings>(probe).is_ok()
}

/// What stands beside the settings in a file, entry by entry: an entry that cannot be read loses only itself, and `lost` counts them.
/// What is not a list at all is taken from `spare`.
fn beside_of(file: &Value, spare: Option<&Beside>, lost: &mut usize) -> Beside {
    fn list<T: DeserializeOwned + Clone>(held: Option<&Value>, spare: Option<&[T]>, lost: &mut usize) -> Vec<T> {
        match held {
            None => Vec::new(),
            Some(Value::Array(items)) => {
                let kept: Vec<T> = items.iter().filter_map(|item| serde_json::from_value(item.clone()).ok()).collect();
                *lost += items.len() - kept.len();
                kept
            }
            Some(_) => spare.map(<[T]>::to_vec).unwrap_or_default(),
        }
    }
    Beside {
        grid: list(file.get("grid"), spare.map(|spare| spare.grid.as_slice()), lost),
        folders: list(file.get("folders"), spare.map(|spare| spare.folders.as_slice()), lost),
        grid_hidden: list(file.get("gridHidden"), spare.map(|spare| spare.grid_hidden.as_slice()), lost),
        // What could be taken back is not worth guessing at: a journal that cannot be read is none, and the last copy's is older than this file.
        undo: file.get("undo").and_then(journal::read),
    }
}

/// The settings of a file that is not typed whole, name by name. For every name of the table the value is taken if it fits; if the file
/// holds nothing for it, it is the usual value; if what the file holds does not fit, it is the value that `spare` has, if there is a
/// spare, and else the usual one. A list is read entry by entry: an entry that is not text loses only itself.
fn by_name(file: &Value, spare: Option<&Settings>) -> Settings {
    let spare_tree = spare.and_then(|spare| serde_json::to_value(spare).ok());
    let mut tree = serde_json::to_value(Settings::default()).unwrap_or(Value::Null);
    let (mut unfit, mut entries_lost) = (Vec::new(), 0);
    for entry in table().entries() {
        let candidate = match held(&file["settings"], &entry.name) {
            Held::Nothing => continue,
            Held::Wrong => None,
            Held::Value(Value::Array(list)) if matches!(entry.kind, Kind::List | Kind::Pins) => {
                let texts: Vec<Value> = list.iter().filter(|item| item.is_string()).cloned().collect();
                entries_lost += list.len() - texts.len();
                Some(Value::Array(texts))
            }
            Held::Value(value) => Some(value.clone()),
        };
        let taken = candidate.filter(|candidate| fits(&tree, &entry.name, candidate)).or_else(|| {
            unfit.push(entry.name.as_str());
            spare_tree.as_ref().and_then(|tree| tree.pointer(&pointer(&entry.name))).cloned()
        });
        if let Some(value) = taken
            && let Some(slot) = tree.pointer_mut(&pointer(&entry.name))
        {
            *slot = value;
        }
    }
    let mut settings = serde_json::from_value::<Settings>(tree).unwrap_or_default();
    settings.set_beside(beside_of(file, spare.map(Settings::beside).as_ref(), &mut entries_lost));
    log::warn!(
        "the settings file could be read only in part: {} settings did not fit ({}), {entries_lost} entries of lists were left out",
        unfit.len(),
        unfit.join(", ")
    );
    settings
}

/// The text of a file as settings, however much of it can be read, and whether that was all of it. `spare` is what a name that does
/// not fit is taken from.
fn read_text(text: &str, spare: Option<&Settings>) -> Option<(Settings, bool)> {
    match parse(text) {
        Text::Whole(settings) => Some((settings, true)),
        Text::Part(file) => Some((by_name(&file, spare), false)),
        Text::No => None,
    }
}

/// Whether the file at `path` is one that this program reads whole. Only such a file is worth keeping as the last good copy.
fn is_whole(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| matches!(parse(&text), Text::Whole(_)))
}

/// Whether nothing has ever been saved at `path`: neither the file is there nor its last good copy, from which `load` would take
/// everything. A place that does not say (a folder on a server that is away) counts as used: what is done only once, for somebody
/// who is new, is not to be done to a person who has settings.
pub fn never_saved(path: &Path) -> bool {
    [path, &backup_of(path)].iter().all(|file| matches!(file.try_exists(), Ok(false)))
}

/// Loads the settings, falling back to the last good copy and then to the defaults. A file that is not whole is read name by name,
/// and what does not fit in it is taken from the last good copy, which is read the same way.
pub fn load(path: &Path) -> Settings {
    let backup = || fs::read_to_string(backup_of(path)).ok().and_then(|text| read_text(&text, None)).map(|(settings, _)| settings);
    let found = match fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Text::Whole(settings) => Some(settings),
            Text::Part(file) => Some(by_name(&file, backup().as_ref())),
            Text::No => backup(),
        },
        Err(_) => backup(),
    };
    let mut settings = found.unwrap_or_default();
    sanitize(&mut settings);
    settings
}

/// Saves the settings by writing a new file beside the old one and swapping them.
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(&OnDisk::new(settings.clone()))?;
    let fresh = path.with_extension("json.new");
    {
        let mut file = File::create(&fresh)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    keep_older(path);
    if is_whole(path) {
        // Only a file that is read whole is worth keeping as the last good copy: one that was read in part, name by name, is
        // missing what did not fit in it, and must not take the place of the copy that has it.
        let _ = fs::copy(path, backup_of(path));
    } else if let Err(error) = keep_newer(path) {
        // A file this version refused to read must not simply be replaced: see `keep_newer`. If it
        // cannot be kept, ours is not written, and the caller hears that the save failed.
        let _ = fs::remove_file(&fresh);
        return Err(error);
    }
    fs::rename(&fresh, path)
}

/// The version a settings file says it has, when that is newer than this program's.
fn newer_version(text: &str) -> Option<u64> {
    let version = serde_json::from_str::<Value>(text).ok()?.get("version")?.as_u64()?;
    (version > u64::from(VERSION)).then_some(version)
}

/// The version a settings file says it has, when that is older than this program's and it is a settings file at all.
fn older_version(text: &str) -> Option<u64> {
    let file = serde_json::from_str::<Value>(text).ok()?;
    let version = file.get("version")?.as_u64()?;
    (version < u64::from(VERSION) && file.get("settings").is_some_and(Value::is_object)).then_some(version)
}

/// How many different files of one newer version are kept side by side: `settings.json.v2`, then
/// `settings.json.v2.1`, `.v2.2` and so on. A person who goes back and forth between two versions
/// makes one more copy each time the newer one has written something new, so this is far more than
/// any real use needs; past it, saving fails (and says so) rather than destroy a copy.
const KEPT_COPIES: usize = 20;

/// A file written by a newer version is kept, under a name that carries its version
/// (`settings.json.v2`), before ours replaces it. `load` refuses such a file and `read` leaves it
/// alone, so without this the first change made here would destroy the newer program's settings.
///
/// A copy is never overwritten and the `.bak` copy is not touched: a file that is not ours to read
/// is no "last good copy". When the name is taken by a copy with the same text, that file is
/// already kept and nothing more is done (a save that is tried again after a failure comes here
/// twice). When it holds something else, the newer program has written again since, and this file
/// goes under the next free name, so the newest is kept as well as the first.
///
/// `Ok` when there is nothing to keep (no file, not readable, not a newer one) or it is kept; `Err`
/// when it is a newer file and no copy of it could be made, so that the caller does not replace it.
fn keep_newer(path: &Path) -> std::io::Result<()> {
    keep_newer_in(path, KEPT_COPIES)
}

fn keep_newer_in(path: &Path, copies: usize) -> std::io::Result<()> {
    let Ok(text) = fs::read_to_string(path) else { return Ok(()) };
    let Some(version) = newer_version(&text) else { return Ok(()) };
    keep_copy(path, &text, version, copies).inspect_err(|error| {
        log::warn!("could not keep the settings file of version {version} ({error}); not saving over a newer one");
    })
}

/// A file of an older version is kept once, as `settings.json.v1`, before the first save of this version replaces it. The last good copy
/// cannot do that: the second save makes it a file of this version too, and an older program reads neither. With this copy a person who
/// goes back to an older program has their old settings to put back by hand, and nothing is lost for want of a name. Never an error: a
/// copy that cannot be made must not stop the settings from being saved.
fn keep_older(path: &Path) {
    let Ok(text) = fs::read_to_string(path) else { return };
    let Some(version) = older_version(&text) else { return };
    if let Err(error) = keep_copy(path, &text, version, KEPT_COPIES) {
        log::warn!("could not keep the settings file of version {version}: {error}");
    }
}

/// Writes `text`, the content of the settings file at `path` which says it is of `version`, under `settings.json.v<version>`, or under the
/// next free number behind it. A name that is taken by a copy of the same text means it is kept already; one taken by something else is not
/// touched. Fails when no copy could be made.
fn keep_copy(path: &Path, text: &str, version: u64, copies: usize) -> std::io::Result<()> {
    for number in 0..copies {
        let name = if number == 0 { format!("json.v{version}") } else { format!("json.v{version}.{number}") };
        let kept = path.with_extension(name);
        // `create_new` fails when the name is taken, so an existing copy is never overwritten.
        match OpenOptions::new().write(true).create_new(true).open(&kept) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(text.as_bytes()).and_then(|()| file.sync_all()) {
                    // A half-written copy would take the name and, for the next save, look like the kept one.
                    drop(file);
                    let _ = fs::remove_file(&kept);
                    return Err(error);
                }
                return Ok(());
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                if fs::read(&kept).is_ok_and(|held| held == text.as_bytes()) {
                    return Ok(());
                }
            }
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "too many kept copies of a settings file"))
}

/// The pins as they may be kept: in the person's order, each app once, none empty or too long or
/// one of the dock's own items, and no more than `MAX_PINS`. Linear in the number of pins.
fn clean_pins(pins: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut usable = pins.iter().filter(|pin| !pin.is_empty() && pin.len() <= MAX_PIN_LEN && !is_reserved(pin) && seen.insert(pin.as_str()));
    let kept: Vec<String> = usable.by_ref().take(MAX_PINS).cloned().collect();
    // What is left over is dropped; the counts say so in the log, without the names of the apps.
    let beyond = usable.count();
    let too_long = pins.iter().filter(|pin| pin.len() > MAX_PIN_LEN).count();
    if beyond > 0 {
        log::warn!("the dock keeps at most {MAX_PINS} pinned apps; {beyond} more were dropped");
    }
    if too_long > 0 {
        log::warn!("{too_long} pinned apps were dropped because their names were too long to be real");
    }
    kept
}

/// The arrangement of the App Grid as it may be kept: each app once, wherever it is, and no folder without one.
fn clean_grid(items: &[GridItem]) -> Vec<GridItem> {
    fn usable<'a>(id: &'a str, seen: &mut HashSet<&'a str>) -> bool {
        !id.is_empty() && id.len() <= MAX_PIN_LEN && seen.len() < MAX_GRID_APPS && seen.insert(id)
    }
    let mut seen = HashSet::new();
    let mut kept = Vec::with_capacity(items.len());
    for item in items {
        match item {
            GridItem::App(id) if usable(id, &mut seen) => kept.push(item.clone()),
            GridItem::App(_) => {}
            GridItem::Folder { name, apps } => {
                let apps: Vec<String> = apps.iter().filter(|id| usable(id, &mut seen)).cloned().collect();
                if !apps.is_empty() {
                    let name: String = name.chars().filter(|c| !c.is_control()).take(MAX_FOLDER_NAME).collect();
                    kept.push(GridItem::Folder { name: name.trim().to_owned(), apps });
                }
            }
        }
    }
    kept
}

/// The words of `list` that are among `known`, each once, in the order they stand in `list`.
fn clean_words(list: &[String], known: &[&str]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::with_capacity(known.len());
    for word in list {
        if known.contains(&word.as_str()) && !kept.contains(word) {
            kept.push(word.clone());
        }
    }
    kept
}

/// Whether `shortcut` may be kept as it is: empty (no shortcut), or a chord that may be taken from every
/// program (not one the programs or Windows use every day: a page could ask for Ctrl+C).
fn shortcut_usable(shortcut: &str) -> bool {
    shortcut.is_empty() || crate::control::Chord::parse(shortcut).is_some_and(|chord| crate::keys::may_be_taken(&chord))
}

/// The shortcuts in the settings, each with what it is for, in the words of a refusal.
fn shortcuts(settings: &mut Settings) -> [(&'static str, &mut String); 3] {
    [
        ("Search", &mut settings.search.shortcut),
        ("All Windows", &mut settings.overview.shortcut),
        ("the windows of an app", &mut settings.overview.app_shortcut),
    ]
}

/// The ids of apps as they may be kept in a list beside the settings: each once, none empty or too long, and no more than the grid has.
fn clean_ids(ids: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    ids.iter()
        .filter(|id| !id.is_empty() && id.len() <= MAX_PIN_LEN && seen.insert(id.as_str()))
        .take(MAX_GRID_APPS)
        .cloned()
        .collect()
}

/// `value` rounded to a multiple of `1 / per`, halves away from zero, which is how the stand-in rounds too (a plain `Math.round` of the
/// browser takes halves upwards, and the two must give the same).
fn rounded_to(value: f64, per: f64) -> f64 {
    (value * per).round() / per
}

/// A number kept inside `min` to `max` at a multiple of `1 / per`; one that is not a number is `usual`.
fn stepped(value: f64, (min, max): (f64, f64), per: f64, usual: f64) -> f64 {
    if value.is_finite() { rounded_to(value.clamp(min, max), per) } else { usual }
}

/// A count that may be 0, which stands for "as many as fit", and else is kept from `min` to `max`.
fn zero_or(value: u32, min: u32, max: u32) -> u32 {
    if value == 0 { 0 } else { value.clamp(min, max) }
}

/// Whether `text` may be the address of the person's own web search, as `search.webAddress` holds it. Empty is fine: there is none. Else
/// it is at most `MOST_WEB_ADDRESS` characters of an `https` address without spaces or control characters; its host, which may be followed
/// by a port from 1 to 65535, is made of names separated by dots, of letters, digits and hyphens, and has at least one dot; its last
/// name is no number, neither in digits nor in hexadecimal (`0x1f`), unless the host is a right IPv4 address (four numbers up to 255, none
/// with a leading zero); there is no user name before it; and `%s`, which stands for what is searched for, is in the address once and behind
/// the host. A percent sign is that placeholder or the start of an escape (`%20`), never a stray one, which would make what is searched for
/// unreadable. The cases are in `web_address_cases.json`, which the stand-in is held to as well.
pub fn web_address_fits(text: &str) -> bool {
    if text.is_empty() {
        return true;
    }
    if text.chars().count() > MOST_WEB_ADDRESS || text.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let bytes = text.as_bytes();
    let escape = |at: usize| bytes.get(at + 1..at + 3).is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit));
    if text.match_indices('%').any(|(at, _)| bytes.get(at + 1) != Some(&b's') && !escape(at)) {
        return false;
    }
    let Some(rest) = text.get(..8).filter(|scheme| scheme.eq_ignore_ascii_case("https://")).map(|_| &text[8..]) else { return false };
    let (authority, behind) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let (host, port) = authority.split_once(':').map_or((authority, None), |(host, port)| (host, Some(port)));
    let port_fits = port.is_none_or(|port| {
        (1..=5).contains(&port.len()) && port.bytes().all(|b| b.is_ascii_digit()) && matches!(port.parse::<u32>(), Ok(1..=MOST_PORT))
    });
    let name_fits = |name: &str| !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let numbers = |name: &str| !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit());
    // A number of an IPv4 address: up to 255, and no leading zero, which some programs read as octal.
    let ipv4_number = |name: &str| numbers(name) && (name == "0" || !name.starts_with('0')) && name.parse::<u8>().is_ok();
    // A number written in hexadecimal is one for a browser as well (`example.0x1` is no host at all): never the last name.
    let hexadecimal = |name: &str| name.get(..2).is_some_and(|start| start.eq_ignore_ascii_case("0x")) && name.bytes().skip(2).all(|b| b.is_ascii_hexdigit());
    let names: Vec<&str> = host.split('.').collect();
    // A host that ends in digits is read by a browser as a number (`1.2.3` is 1.2.0.3), another host than it looks; only four right
    // numbers are the address they seem to be.
    let host_fits = names.len() > 1
        && names.iter().all(|name| name_fits(name))
        && (names.last().is_some_and(|last| !numbers(last) && !hexadecimal(last)) || (names.len() == 4 && names.iter().all(|name| ipv4_number(name))));
    port_fits && host_fits && behind.matches("%s").count() == 1
}

/// The highest port a web address may name.
const MOST_PORT: u32 = 65535;

/// What `apply` says when it refuses a web address: a code, for the page to word.
pub const REFUSED_WEB_ADDRESS: &str = "web-address";

/// Keeps every value inside the range the interface can draw.
pub fn sanitize(settings: &mut Settings) {
    settings.bar.height = settings.bar.height.clamp(22, 40);
    settings.bar.items = clean_words(&settings.bar.items, &BAR_ITEMS);
    settings.bar.spacing = settings.bar.spacing.clamp(8, 24);
    settings.dock.size = settings.dock.size.clamp(24, 96);
    settings.dock.magnify_scale = if settings.dock.magnify_scale.is_finite() { settings.dock.magnify_scale.clamp(1.0, 2.2) } else { 1.7 };
    settings.dock.edge_gap = settings.dock.edge_gap.clamp(0, 32);
    settings.dock.roundness = settings.dock.roundness.clamp(0, 50);
    settings.dock.spacing = stepped(settings.dock.spacing, (0.0, 3.0), 4.0, 1.0);
    settings.dock.magnify_reach = stepped(settings.dock.magnify_reach, (1.0, 5.0), 10.0, 2.6);
    settings.dock.show_delay = settings.dock.show_delay.clamp(0, 1500);
    settings.dock.hide_delay = settings.dock.hide_delay.clamp(100, 5000);
    settings.dock.pins = clean_pins(&settings.dock.pins);
    settings.grid = clean_grid(&settings.grid);
    settings.grid_hidden = clean_ids(&settings.grid_hidden);
    settings.folders = folders::tidy(&settings.folders);
    settings.hub.modules = clean_words(&settings.hub.modules, &HUB_MODULES);
    settings.hub.switches = clean_words(&settings.hub.switches, &HUB_SWITCHES);
    settings.app_grid.columns = zero_or(settings.app_grid.columns, 4, 10);
    settings.app_grid.rows = zero_or(settings.app_grid.rows, 2, 7);
    settings.search.rows = settings.search.rows.clamp(6, 12);
    // Never taken as it stands: a file or a change that holds an address that is not a good one has none. `apply` refuses it first.
    let address = settings.search.web_address.trim();
    settings.search.web_address = if web_address_fits(address) { address.to_owned() } else { String::new() };
    settings.wallpaper.seed = settings.wallpaper.seed.clamp(*SEEDS.start(), *SEEDS.end());
    settings.wallpaper.hue = (f64::from(settings.wallpaper.hue.clamp(*HUES.start(), *HUES.end())) / f64::from(HUE_STEP)).round() as i32 * HUE_STEP;
    journal::tidy(&mut settings.undo);
    // Empty means "no shortcut". Anything else must be a chord that may be taken from every program. A file
    // read at start that holds another one is mended with the usual shortcut here; a change asked for while
    // the program runs is refused by `apply` before it gets this far.
    for ((what, shortcut), (_, usual)) in shortcuts(settings).into_iter().zip(shortcuts(&mut Settings::default())) {
        let trimmed = shortcut.trim().to_owned();
        let usable = shortcut_usable(&trimmed);
        if !usable {
            log::warn!("the shortcut for {what} in the settings is not one that may be taken for it; the usual one is used");
        }
        *shortcut = if usable { trimmed } else { std::mem::take(usual) };
    }
}

/// Changes one setting named by a dotted path such as `dock.size`.
///
/// The path must name an existing setting and the value must be of its type; otherwise nothing changes.
/// A shortcut that may not be taken is refused with the chord as it was sent, and changes nothing: quietly
/// putting the usual one in its place would answer "done" to a change that was not made and overwrite a
/// choice that was.
pub fn apply(settings: &mut Settings, path: &str, value: Value) -> Result<(), String> {
    let mut tree = serde_json::to_value(&*settings).map_err(|e| e.to_string())?;
    let pointer = format!("/{}", path.replace('.', "/"));
    let slot = tree.pointer_mut(&pointer).ok_or_else(|| format!("no setting named {path}"))?;
    if slot.is_object() {
        return Err(format!("{path} is a group of settings, not one setting"));
    }
    *slot = value;
    let mut changed: Settings = serde_json::from_value(tree).map_err(|e| format!("{path}: {e}"))?;
    // What the pages are not told has no name that could change it, and the tree held none of it.
    changed.set_beside(settings.beside());
    // Judged on the result, as the pins are, and not on how the path was spelled: the chord is a
    // change asked for when it differs from the one held, and refused when tidying would alter it
    // (spaces around it are only trimmed).
    for ((what, asked), (_, held)) in shortcuts(&mut changed).into_iter().zip(shortcuts(settings)) {
        if asked != held && !shortcut_usable(asked.trim()) {
            return Err(format!("\"{asked}\" cannot be the shortcut for {what}"));
        }
    }
    // Judged as the shortcuts are: on the result, and refused with a code when it would be altered, so that "done" is never the answer to a
    // change that was not made. Spaces around it are only trimmed.
    if changed.search.web_address != settings.search.web_address && !web_address_fits(changed.search.web_address.trim()) {
        return Err(REFUSED_WEB_ADDRESS.to_owned());
    }
    sanitize(&mut changed);
    *settings = changed;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("settings.json")
    }

    #[test]
    fn one_setting_can_be_changed_by_name() {
        let mut s = Settings::default();
        apply(&mut s, "dock.size", json!(64)).unwrap();
        assert_eq!(s.dock.size, 64);
        apply(&mut s, "bar.clock24h", json!(true)).unwrap();
        assert_eq!(s.bar.clock_24h, Some(true));
        apply(&mut s, "dock.autoHide", json!("always")).unwrap();
        assert_eq!(serde_json::to_value(&s).unwrap()["dock"]["autoHide"], "always");
    }

    #[test]
    fn the_search_shortcut_may_be_none_but_not_nonsense() {
        let mut s = Settings::default();
        for (given, kept) in [
            ("", ""),
            ("  ", ""),
            ("Ctrl+Alt+Space", "Ctrl+Alt+Space"),
            ("Win+Alt+Space", "Win+Alt+Space"),
            ("Space", "Alt+Space"),
            ("Alt+Banana", "Alt+Space"),
            // Chords that every program uses are not given away to Search, whoever asks.
            ("Ctrl+C", "Alt+Space"),
            ("Ctrl+Shift+V", "Alt+Space"),
            ("Alt+F4", "Alt+Space"),
            ("Win+E", "Alt+Space"),
        ] {
            s.search.shortcut = given.into();
            sanitize(&mut s);
            assert_eq!(s.search.shortcut, kept, "given {given:?}");
        }
    }

    #[test]
    fn bad_names_and_values_change_nothing() {
        let mut s = Settings::default();
        assert!(apply(&mut s, "dock.colour", json!("red")).is_err());
        assert!(apply(&mut s, "dock.size", json!("big")).is_err());
        assert!(apply(&mut s, "dock", json!({})).is_err());
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn values_are_kept_in_range() {
        let mut s = Settings::default();
        apply(&mut s, "dock.size", json!(4000)).unwrap();
        assert_eq!(s.dock.size, 96);
        apply(&mut s, "dock.magnifyScale", json!(0.2)).unwrap();
        assert_eq!(s.dock.magnify_scale, 1.0);
        apply(&mut s, "dock.pins", json!(["a", "b", "a", ""])).unwrap();
        assert_eq!(s.dock.pins, ["a", "b"]);
    }

    #[test]
    fn the_app_grid_is_kept_in_its_order_with_each_app_once() {
        let app = |id: &str| GridItem::App(id.into());
        let folder = |name: &str, apps: &[&str]| GridItem::Folder { name: name.into(), apps: apps.iter().map(|id| (*id).to_owned()).collect() };
        let mut s = Settings::default();
        s.grid = vec![app("a"), app(""), folder("  Work \n", &["b", "a", "c", "b"]), app("b"), app("d"), folder("Empty", &["c", "d"]), app(&"x".repeat(MAX_PIN_LEN + 1))];
        sanitize(&mut s);
        assert_eq!(s.grid, [app("a"), folder("Work", &["b", "c"]), app("d")]);
        // As it is, it stays as it is.
        let before = s.clone();
        sanitize(&mut s);
        assert_eq!(s, before);

        s.grid = vec![folder(&"é".repeat(100), &["a"])];
        sanitize(&mut s);
        assert_eq!(s.grid, [folder(&"é".repeat(MAX_FOLDER_NAME), &["a"])]);
        s.grid = (0..MAX_GRID_APPS + 5).map(|n| app(&n.to_string())).collect();
        sanitize(&mut s);
        assert_eq!(s.grid.len(), MAX_GRID_APPS);
    }

    #[test]
    fn the_app_grid_is_in_the_file_and_not_among_what_the_pages_are_told() {
        let path = scratch("grid");
        let mut s = Settings::default();
        s.grid = vec![GridItem::App("a".into()), GridItem::Folder { name: "Work".into(), apps: vec!["b".into(), "gone".into()] }];
        save(&path, &s).unwrap();
        let text: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(text["grid"], json!(["a", { "name": "Work", "apps": ["b", "gone"] }]));
        assert!(text["settings"].get("grid").is_none());
        assert_eq!(load(&path), s);

        // Another setting that changes leaves it alone, and it has no name by which it could be changed.
        apply(&mut s, "dock.size", json!(64)).unwrap();
        assert_eq!(s.grid.len(), 2);
        assert!(apply(&mut s, "grid", json!([])).is_err());
        assert!(serde_json::to_value(&s).unwrap().get("grid").is_none());

        // A file from before there was one.
        s.grid.clear();
        save(&path, &s).unwrap();
        let text: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(text.get("grid").is_none());
        assert_eq!(load(&path), s);
    }

    #[test]
    fn the_folders_in_the_dock_are_in_the_file_and_no_page_is_told_where_they_are() {
        let path = scratch("folders");
        let folder = |path: &str, name: &str| KeptFolder { path: path.into(), name: name.into() };
        let mut s = Settings::default();
        s.folders = vec![folder(r"D:\Work", "Work"), folder(r"\\srv\share\Plans", "Plans")];
        save(&path, &s).unwrap();
        let text: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(text["folders"], json!([{ "path": r"D:\Work", "name": "Work" }, { "path": r"\\srv\share\Plans", "name": "Plans" }]));
        assert!(!text["settings"].to_string().contains("Plans"));
        assert_eq!(load(&path), s);

        // Another setting that changes leaves them alone, and there is no name by which they could be changed.
        apply(&mut s, "dock.size", json!(64)).unwrap();
        assert_eq!(s.folders.len(), 2);
        assert!(apply(&mut s, "folders", json!([])).is_err());
        assert!(serde_json::to_value(&s).unwrap().get("folders").is_none());

        // One that somebody wrote into the file by hand, without its name and twice.
        let text = r#"{ "version": 1, "settings": {}, "folders": [{ "path": "D:\\Work" }, { "path": "d:\\work", "name": "again" }, { "path": "Work" }] }"#;
        fs::write(&path, text).unwrap();
        assert_eq!(load(&path).folders, [folder(r"D:\Work", "Work")]);

        // A file from before there were any.
        s.folders.clear();
        save(&path, &s).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("folders"));
        assert_eq!(load(&path), s);
    }

    #[test]
    fn saved_settings_come_back() {
        let path = scratch("roundtrip");
        let mut s = Settings::default();
        s.dock.size = 72;
        s.dock.pins = vec!["one".into()];
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_broken_file_falls_back_to_the_last_good_copy() {
        let path = scratch("backup");
        let mut s = Settings::default();
        s.dock.size = 72;
        save(&path, &s).unwrap();
        s.dock.size = 80;
        save(&path, &s).unwrap();
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(load(&path).dock.size, 72);
        fs::remove_file(backup_of(&path)).unwrap();
        assert_eq!(load(&path), Settings::default());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn only_a_place_without_the_file_and_without_its_copy_has_never_been_saved_to() {
        let path = scratch("never");
        assert!(never_saved(&path));
        let mut s = Settings::default();
        save(&path, &s).unwrap();
        assert!(!never_saved(&path));
        s.dock.size = 72;
        save(&path, &s).unwrap();
        // Something outside this program has taken the file away. `load` reads the copy, so these are a person's settings.
        fs::remove_file(&path).unwrap();
        assert!(!never_saved(&path));
        assert_eq!(load(&path), Settings::default(), "the first save, which is what the copy holds");
        fs::remove_file(backup_of(&path)).unwrap();
        assert!(never_saved(&path));
        // Nobody can say what is there: Windows refuses the very name.
        let unasked = path.with_file_name("set?tings.json");
        assert!(unasked.try_exists().is_err());
        assert!(!never_saved(&unasked));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_file_from_a_newer_version_is_not_misread() {
        let path = scratch("newer");
        fs::write(&path, r#"{ "version": 99, "settings": { "dock": { "size": 30 } } }"#).unwrap();
        assert_eq!(load(&path), Settings::default());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    fn pins(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    fn sanitized(list: Vec<String>) -> Vec<String> {
        let mut s = Settings::default();
        s.dock.pins = list;
        sanitize(&mut s);
        s.dock.pins
    }

    #[test]
    fn pins_keep_their_order_and_lose_repeats_and_empties() {
        assert_eq!(sanitized(pins(&["b", "a", "b", "", "c", "a"])), pins(&["b", "a", "c"]));
        assert_eq!(sanitized(pins(&[])), pins(&[]));
    }

    #[test]
    fn the_docks_own_items_cannot_be_pins_but_the_file_manager_can() {
        let kept = sanitized(pins(&["a", "files", "grid", "downloads", "bin", "sep-1", "folder:61c440683e7a23dc", "Microsoft.Windows.Explorer", "b"]));
        assert_eq!(kept, pins(&["a", "Microsoft.Windows.Explorer", "b"]));
        let mut s = Settings::default();
        apply(&mut s, "dock.pins", json!(["bin", "x"])).unwrap();
        assert_eq!(s.dock.pins, pins(&["x"]));
    }

    #[test]
    fn at_most_two_hundred_pins_are_kept_and_they_are_the_first_two_hundred() {
        let many: Vec<String> = (0..300).map(|n| format!("app{n}")).collect();
        let kept = sanitized(many.clone());
        assert_eq!(kept.len(), MAX_PINS);
        assert_eq!(kept, many[..MAX_PINS]);
        // Exactly at the limit nothing is lost.
        assert_eq!(sanitized(many[..MAX_PINS].to_vec()).len(), MAX_PINS);
    }

    #[test]
    fn a_pin_that_is_too_long_to_be_an_app_is_dropped() {
        let longest = "x".repeat(MAX_PIN_LEN);
        let too_long = "y".repeat(MAX_PIN_LEN + 1);
        assert_eq!(sanitized(vec![longest.clone(), too_long, "a".into()]), vec![longest, "a".to_string()]);
    }

    #[test]
    fn a_damaged_file_with_a_hundred_thousand_pins_is_handled_at_once() {
        // Distinct ones first, then the same few over and over: the old check compared each with all before it.
        let mut many: Vec<String> = (0..50_000).map(|n| format!("app{n}")).collect();
        many.extend((0..50_000).map(|n| format!("app{}", n % 7)));
        let started = std::time::Instant::now();
        let kept = sanitized(many.clone());
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "took {:?}", started.elapsed());
        assert_eq!(kept, many[..MAX_PINS]);

        // The same through the file, as start-up does it.
        let path = scratch("many-pins");
        let mut s = Settings::default();
        s.dock.pins = many;
        fs::write(&path, serde_json::to_string(&OnDisk::new(s)).unwrap()).unwrap();
        assert_eq!(load(&path).dock.pins.len(), MAX_PINS);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_profile_folder_is_in_use_only_when_one_is_named() {
        assert_eq!(profile_of(None), None);
        assert_eq!(profile_of(Some(OsString::new())), None);
        assert_eq!(profile_of(Some(OsString::from(r"C:\scratch\profile"))), Some(PathBuf::from(r"C:\scratch\profile")));
    }

    #[test]
    fn variables_named_for_the_earlier_name_are_taken_over_unless_todays_is_set() {
        let set = |pairs: &[(&str, &str)]| pairs.iter().map(|(name, value)| (OsString::from(name), OsString::from(value))).collect::<Vec<_>>();
        let taken = |pairs: &[(&str, &str)]| earlier_variables(set(pairs).into_iter());
        assert_eq!(taken(&[("PATH", "x"), ("ORIEL_PROFILE", r"C:\scratch"), ("ORIEL_SAFE", "1")]), set(&[("WOWOS_PROFILE", r"C:\scratch"), ("WOWOS_SAFE", "1")]));
        assert_eq!(taken(&[("ORIEL_DRY", "1"), ("WOWOS_DRY", "0")]), set(&[]), "today's name has the say");
        assert_eq!(taken(&[("oriel_dry", "1"), ("Wowos_Safe", ""), ("Oriel_Safe", "1")]), set(&[("WOWOS_dry", "1")]), "capitals do not matter to Windows");
        assert_eq!(taken(&[("ORIEL", "1"), ("MY_ORIEL_DRY", "1"), ("WOWOS_PROFILE", "p")]), set(&[]), "only names that begin so");
        assert_eq!(taken(&[("ORIEL_", "1")]), set(&[("WOWOS_", "1")]));
    }

    #[test]
    fn the_folder_from_before_the_new_name_is_kept_and_nobody_else_gets_one() {
        let base = scratch("folder-names");
        let base = base.parent().unwrap();
        let (ours, before) = (base.join("WowOS"), base.join("Oriel"));
        assert_eq!(folder_under(base, "logs"), ours, "a new person: today's name, and nothing is made by asking");
        assert!(!ours.exists() && !before.exists());
        fs::create_dir_all(&ours).unwrap();
        assert_eq!(folder_under(base, "logs"), ours, "and so after the setup file has put the program there");

        fs::create_dir_all(&before).unwrap();
        fs::write(before.join("settings.json"), "{}").unwrap();
        assert_eq!(folder_under(base, "logs"), before, "somebody who had the program under its earlier name keeps that folder, installed or not");
        assert_eq!(fs::read_dir(&ours).unwrap().count(), 0, "and nothing is moved or copied");
        assert!(before.join("settings.json").is_file());
        fs::remove_dir_all(&ours).unwrap();
        assert_eq!(folder_under(base, "logs"), before);

        fs::create_dir_all(ours.join("logs")).unwrap();
        assert_eq!(folder_under(base, "logs"), ours, "once the program has used the one with today's name it is the one");
        assert_eq!(folder_under(base, "settings.json"), before, "which is asked of each place by what a run leaves there");
        fs::write(ours.join("settings.json"), "{}").unwrap();
        assert_eq!(folder_under(base, "settings.json"), ours);

        fs::remove_dir_all(&before).unwrap();
        fs::remove_dir_all(&ours).unwrap();
        fs::write(&before, "a file of that name is not a folder").unwrap();
        assert_eq!(folder_under(base, "logs"), ours);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn only_a_file_with_a_newer_version_counts_as_newer() {
        assert_eq!(newer_version(r#"{ "version": 3, "settings": {} }"#), Some(3));
        assert_eq!(newer_version(r#"{ "version": 99 }"#), Some(99));
        assert_eq!(newer_version(r#"{ "version": 5000000000 }"#), Some(5_000_000_000));
        for text in [r#"{ "version": 2 }"#, r#"{ "version": 1 }"#, r#"{ "version": 0 }"#, r#"{ "version": -3 }"#, r#"{ "version": "9" }"#, r#"{ "version": 9.5 }"#, r#"{}"#, "[]", "{ not json", ""] {
            assert_eq!(newer_version(text), None, "{text}");
        }
    }

    #[test]
    fn a_file_from_a_newer_version_is_kept_before_ours_replaces_it() {
        let path = scratch("keep-newer");
        let newer = r#"{ "version": 99, "settings": { "dock": { "size": 30 } } }"#;
        fs::write(&path, newer).unwrap();
        assert_eq!(load(&path), Settings::default());

        let mut s = Settings::default();
        s.dock.size = 72;
        save(&path, &s).unwrap();
        let kept = path.with_extension("json.v99");
        assert_eq!(fs::read_to_string(&kept).unwrap(), newer, "the newer file is where it can be found");
        assert_eq!(load(&path), s, "and ours is now the settings file");
        assert!(!backup_of(&path).exists(), "a file this version could not read is not made the last good copy");

        // The newer program writes again; this version saves again. The first copy is not overwritten,
        // and the newer program's latest file is kept too, under the next name.
        let again = r#"{ "version": 99, "settings": { "dock": { "size": 31 } } }"#;
        fs::write(&path, again).unwrap();
        s.dock.size = 80;
        save(&path, &s).unwrap();
        assert_eq!(fs::read_to_string(&kept).unwrap(), newer);
        assert_eq!(fs::read_to_string(path.with_extension("json.v99.1")).unwrap(), again, "the newest is not lost");
        assert_eq!(load(&path), s);

        // Another version gets a name of its own.
        let later = r#"{ "version": 100, "settings": {} }"#;
        fs::write(&path, later).unwrap();
        save(&path, &s).unwrap();
        assert_eq!(fs::read_to_string(path.with_extension("json.v100")).unwrap(), later);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    fn kept_names(path: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".v"))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_newer_file_that_is_already_kept_is_not_kept_twice() {
        let path = scratch("kept-once");
        fs::write(&path, r#"{ "version": 7, "settings": {} }"#).unwrap();
        // A save whose rename failed is tried again: the same file comes here a second time.
        keep_newer(&path).unwrap();
        keep_newer(&path).unwrap();
        keep_newer(&path).unwrap();
        assert_eq!(kept_names(&path), ["settings.json.v7"]);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_copy_left_empty_by_a_crash_does_not_hide_the_newest_file() {
        let path = scratch("kept-after-crash");
        let newer = r#"{ "version": 7, "settings": { "dock": { "size": 31 } } }"#;
        fs::write(&path, newer).unwrap();
        // What a crash between creating the copy and writing it leaves behind.
        fs::write(path.with_extension("json.v7"), "").unwrap();
        let mut s = Settings::default();
        s.dock.size = 50;
        save(&path, &s).unwrap();
        assert_eq!(fs::read_to_string(path.with_extension("json.v7.1")).unwrap(), newer);
        assert_eq!(fs::read_to_string(path.with_extension("json.v7")).unwrap(), "", "the earlier copy is untouched");
        assert_eq!(load(&path), s);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_newer_file_that_cannot_be_kept_is_not_replaced_and_the_save_fails() {
        let path = scratch("kept-full");
        let newer = r#"{ "version": 7, "settings": { "dock": { "size": 31 } } }"#;
        fs::write(&path, newer).unwrap();
        // Every name is taken by a different file.
        for number in 0..KEPT_COPIES {
            let name = if number == 0 { "json.v7".to_string() } else { format!("json.v7.{number}") };
            fs::write(path.with_extension(name), format!("other {number}")).unwrap();
        }
        let mut s = Settings::default();
        s.dock.size = 50;
        assert!(save(&path, &s).is_err(), "a save that would destroy the newer file is a failed save");
        assert_eq!(fs::read_to_string(&path).unwrap(), newer, "the newer program's file is where it was");
        assert!(!path.with_extension("json.new").exists(), "no half-finished file is left behind");
        assert_eq!(fs::read_to_string(path.with_extension("json.v7")).unwrap(), "other 0");
        assert_eq!(kept_names(&path).len(), KEPT_COPIES, "and no copy was added or overwritten");

        // With one more name free, the same save goes through and keeps the file.
        fs::remove_file(path.with_extension("json.v7.5")).unwrap();
        save(&path, &s).unwrap();
        assert_eq!(fs::read_to_string(path.with_extension("json.v7.5")).unwrap(), newer);
        assert_eq!(load(&path), s);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_file_that_is_missing_or_not_newer_needs_no_copy_and_is_no_error() {
        let path = scratch("kept-nothing");
        assert!(keep_newer(&path).is_ok(), "no file");
        fs::write(&path, r#"{ "version": 1, "settings": {} }"#).unwrap();
        assert!(keep_newer(&path).is_ok());
        fs::write(&path, "{ not json").unwrap();
        assert!(keep_newer(&path).is_ok());
        assert!(kept_names(&path).is_empty());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn an_ordinary_save_keeps_nothing_extra_and_a_broken_file_leaves_the_backup_alone() {
        let path = scratch("no-extra-copies");
        let mut s = Settings::default();
        s.dock.size = 60;
        save(&path, &s).unwrap();
        s.dock.size = 61;
        save(&path, &s).unwrap();
        let backup = fs::read_to_string(backup_of(&path)).unwrap();
        assert!(backup.contains("60"));

        // A file that is only broken is not a newer one: no copy, and the good backup stays as it was.
        fs::write(&path, "{ not json").unwrap();
        s.dock.size = 62;
        save(&path, &s).unwrap();
        assert_eq!(fs::read_to_string(backup_of(&path)).unwrap(), backup);
        let others: Vec<String> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".v"))
            .collect();
        assert!(others.is_empty(), "{others:?}");
        assert_eq!(load(&path), s);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    // The shortcut for Search ---------------------------------------------------------------------------

    #[test]
    fn a_shortcut_that_may_not_be_taken_is_refused_with_the_chord_as_sent_and_changes_nothing() {
        let mut s = Settings::default();
        s.search.shortcut = "Ctrl+Alt+Space".into();
        let before = s.clone();
        for sent in ["Ctrl+C", "Ctrl+Shift+V", "Alt+F4", "Win+E", "Space", "Alt+Banana", "Alt+Tab", "Win+1"] {
            let error = apply(&mut s, "search.shortcut", json!(sent)).unwrap_err();
            assert_eq!(error, format!("\"{sent}\" cannot be the shortcut for Search"));
            assert_eq!(s, before, "{sent} changed something");
        }
        // The chord is quoted as it was sent, spaces and all.
        let error = apply(&mut s, "search.shortcut", json!(" Ctrl+C ")).unwrap_err();
        assert_eq!(error, "\" Ctrl+C \" cannot be the shortcut for Search");
        // Whatever the spelling of the path.
        assert!(apply(&mut s, "search/shortcut", json!("Ctrl+C")).is_err());
        assert_eq!(s, before);
    }

    #[test]
    fn a_path_is_judged_by_the_setting_it_names_and_not_by_how_it_is_spelled_and_a_word_may_be_a_map_of_itself() {
        // The stand-in core copies this (`core.settings.test.ts`), so the real answers are pinned here.
        let mut s = Settings::default();
        assert_eq!(apply(&mut s, "search/shortcut", json!("Ctrl+C")).unwrap_err(), "\"Ctrl+C\" cannot be the shortcut for Search");
        assert_eq!(apply(&mut s, "dock/size", json!("big")).unwrap_err(), "dock/size: invalid type: string \"big\", expected u32");
        apply(&mut s, "dock/size", json!(60)).unwrap();
        assert_eq!(s.dock.size, 60);
        // A unit variant of an enum is also written as a map of its word and nothing.
        apply(&mut s, "appearance.glass", json!({ "dense": null })).unwrap();
        assert_eq!(s.appearance.glass, crate::model::GlassStep::Dense);
        assert!(apply(&mut s, "appearance.glass", json!({ "nowhere": null })).unwrap_err().contains("unknown variant `nowhere`"));
        assert_eq!(s.appearance.glass, crate::model::GlassStep::Dense);
    }

    #[test]
    fn a_shortcut_that_may_be_taken_is_kept_off_and_trimmed_and_the_old_one_is_not_replaced_by_the_usual() {
        let mut s = Settings::default();
        s.search.shortcut = "Ctrl+Alt+Space".into();
        apply(&mut s, "search.shortcut", json!("Win+Alt+Space")).unwrap();
        assert_eq!(s.search.shortcut, "Win+Alt+Space");
        apply(&mut s, "search.shortcut", json!("  Alt+Space ")).unwrap();
        assert_eq!(s.search.shortcut, "Alt+Space");
        // The empty text is "off" and stays allowed, also when it is only spaces.
        apply(&mut s, "search.shortcut", json!("")).unwrap();
        assert_eq!(s.search.shortcut, "");
        apply(&mut s, "search.shortcut", json!("Ctrl+Alt+Space")).unwrap();
        apply(&mut s, "search.shortcut", json!("   ")).unwrap();
        assert_eq!(s.search.shortcut, "");
        // Other settings do not touch it, whatever it holds.
        apply(&mut s, "dock.size", json!(64)).unwrap();
        assert_eq!(s.search.shortcut, "");
        // A value that is not text is no shortcut either.
        assert!(apply(&mut s, "search.shortcut", json!(5)).is_err());
    }

    #[test]
    fn the_shortcuts_of_the_view_of_all_windows_are_kept_by_the_same_rule() {
        let mut s = Settings::default();
        apply(&mut s, "overview.shortcut", json!(" Alt+F3 ")).unwrap();
        apply(&mut s, "overview.appShortcut", json!("")).unwrap();
        assert_eq!((s.overview.shortcut.as_str(), s.overview.app_shortcut.as_str()), ("Alt+F3", ""));
        let before = s.clone();
        let error = apply(&mut s, "overview.shortcut", json!("Win+Up")).unwrap_err();
        assert_eq!(error, "\"Win+Up\" cannot be the shortcut for All Windows");
        let error = apply(&mut s, "overview.appShortcut", json!("Ctrl+C")).unwrap_err();
        assert_eq!(error, "\"Ctrl+C\" cannot be the shortcut for the windows of an app");
        assert_eq!(s, before);
        // A file with nonsense in one of them loses only that one.
        s.overview.shortcut = "Ctrl+Up".into();
        s.search.shortcut = "Ctrl+Alt+Space".into();
        sanitize(&mut s);
        assert_eq!((s.overview.shortcut.as_str(), s.overview.app_shortcut.as_str()), ("Win+Ctrl+Up", ""));
        assert_eq!(s.search.shortcut, "Ctrl+Alt+Space");
    }

    #[test]
    fn a_corner_takes_one_of_its_actions_and_nothing_else() {
        use crate::model::{CornerAction, CornerSettings};
        let mut s = Settings::default();
        assert!(!s.corners.any(), "no corner does anything until someone wants it to");
        apply(&mut s, "corners.bottomLeft", json!("allWindows")).unwrap();
        assert_eq!(s.corners, CornerSettings { bottom_left: CornerAction::AllWindows, ..CornerSettings::default() });
        assert!(apply(&mut s, "corners.bottomLeft", json!("shutDown")).is_err());
        assert!(apply(&mut s, "corners.middle", json!("lock")).is_err());
        assert_eq!(s.corners.bottom_left, CornerAction::AllWindows);
        // A file from before there were any.
        let path = scratch("no-corners");
        fs::write(&path, r#"{ "version": 1, "settings": { "dock": { "size": 64 } } }"#).unwrap();
        let read = load(&path);
        assert_eq!((read.dock.size, read.corners.any(), read.overview.shortcut.as_str()), (64, false, "Win+Ctrl+Up"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn at_load_a_shortcut_that_may_not_be_taken_is_still_mended_with_the_usual_one() {
        let path = scratch("bad-shortcut");
        fs::write(&path, r#"{ "version": 1, "settings": { "search": { "shortcut": "Ctrl+C" } } }"#).unwrap();
        assert_eq!(load(&path).search.shortcut, "Alt+Space");
        fs::write(&path, r#"{ "version": 1, "settings": { "search": { "shortcut": "" } } }"#).unwrap();
        assert_eq!(load(&path).search.shortcut, "", "off stays off");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    // The clock and the files switch -----------------------------------------------------------------------

    #[test]
    fn the_clock_keeps_its_three_states_through_load_sanitize_and_save() {
        let path = scratch("clock");
        for (text, expected) in [
            (r#"{ "version": 1, "settings": { "bar": { "height": 30 } } }"#, None),
            (r#"{ "version": 1, "settings": { "bar": { "clock24h": null } } }"#, None),
            (r#"{ "version": 1, "settings": { "bar": { "clock24h": true } } }"#, Some(true)),
            (r#"{ "version": 1, "settings": { "bar": { "clock24h": false } } }"#, Some(false)),
        ] {
            fs::write(&path, text).unwrap();
            let mut loaded = load(&path);
            assert_eq!(loaded.bar.clock_24h, expected, "{text}");
            // Tidying leaves it alone.
            sanitize(&mut loaded);
            assert_eq!(loaded.bar.clock_24h, expected, "{text}");
            // And it comes back from the file as it went in.
            save(&path, &loaded).unwrap();
            assert_eq!(load(&path).bar.clock_24h, expected, "{text}");
        }
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_clock_changes_between_its_states_by_name() {
        let mut s = Settings::default();
        assert_eq!(s.bar.clock_24h, None);
        apply(&mut s, "bar.clock24h", json!(true)).unwrap();
        assert_eq!(s.bar.clock_24h, Some(true));
        apply(&mut s, "bar.clock24h", json!(false)).unwrap();
        assert_eq!(s.bar.clock_24h, Some(false));
        apply(&mut s, "bar.clock24h", json!(null)).unwrap();
        assert_eq!(s.bar.clock_24h, None, "back to following Windows");
        assert!(apply(&mut s, "bar.clock24h", json!("24")).is_err());
        assert_eq!(s.bar.clock_24h, None);
    }

    // Reading a file that is not whole ---------------------------------------------------------------------

    fn text_of(version: u32, settings: Value) -> String {
        json!({ "version": version, "settings": settings }).to_string()
    }

    fn backup_text(path: &Path) -> String {
        fs::read_to_string(backup_of(path)).unwrap()
    }

    #[test]
    fn a_file_of_version_one_comes_back_complete() {
        // Written the way the program wrote it before there were appearance, hub and wallpaper settings.
        let old = r#"{
  "version": 1,
  "settings": {
    "bar": { "height": 30, "displays": "main", "standardMenus": true, "clockSeconds": true, "clockDate": false, "clock24h": true },
    "dock": { "size": 64, "display": "pointer", "magnify": false, "magnifyScale": 1.5, "position": "left", "autoHide": "covered",
              "minimizeOnClick": false, "showRunningDots": true, "previews": false, "newestFiles": true, "pins": ["a", "b", "c"] },
    "search": { "winKey": false, "shortcut": "Ctrl+Alt+Space", "webEngine": "google", "files": false },
    "overview": { "shortcut": "Alt+F3", "appShortcut": "" },
    "corners": { "topLeft": "allWindows", "topRight": "none", "bottomLeft": "lock", "bottomRight": "none" },
    "general": { "startAtLogin": false, "hideTaskbar": false, "quickPreview": true }
  },
  "grid": ["a", { "name": "Work", "apps": ["b", "c"] }],
  "folders": [{ "path": "D:\\Work", "name": "Work" }, { "path": "\\\\srv\\share\\Plans", "name": "Plans" }]
}"#;
        let path = scratch("version-one");
        fs::write(&path, old).unwrap();
        assert!(is_whole(&path), "a file of the version before is read whole");
        let loaded = load(&path);
        assert_eq!((loaded.bar.height, loaded.dock.size, loaded.dock.pins.len()), (30, 64, 3));
        assert_eq!((loaded.dock.position, loaded.search.web_engine), (crate::model::DockPosition::Left, crate::model::WebEngine::Google));
        assert_eq!(loaded.corners.bottom_left, crate::model::CornerAction::Lock);
        assert_eq!(loaded.grid, [GridItem::App("a".into()), GridItem::Folder { name: "Work".into(), apps: vec!["b".into(), "c".into()] }]);
        assert_eq!(loaded.folders.len(), 2);
        // What did not exist then is as it always looks.
        assert_eq!((loaded.appearance.clone(), loaded.hub.clone(), loaded.wallpaper.clone()), Default::default());
        assert_eq!((loaded.bar.glass, loaded.dock.glass, loaded.undo.clone()), (crate::model::StripGlass::Same, crate::model::StripGlass::Same, None));

        // The first save makes version 2 of it and keeps the old file as the last good copy.
        save(&path, &loaded).unwrap();
        assert_eq!(backup_text(&path), old);
        let written: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written["version"], 2);
        assert_eq!(written["settings"]["appearance"]["material"], "liquid", "glass is liquid unless the person chose otherwise");
        assert_eq!(load(&path), loaded);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_file_of_an_older_version_is_kept_once_so_that_an_older_program_can_have_it_back() {
        let path = scratch("keep-older");
        let old = r#"{ "version": 1, "settings": { "dock": { "size": 64, "pins": ["a", "b"] } }, "grid": ["a"] }"#;
        fs::write(&path, old).unwrap();
        let kept = path.with_extension("json.v1");
        let mut s = load(&path);
        save(&path, &s).unwrap();
        assert_eq!(fs::read_to_string(&kept).unwrap(), old, "the file as the older program wrote it is where it can be found");

        // The second save makes the last good copy a file of this version, which an older program reads as little as the first; the
        // copy of the older file is what is left, and is never replaced.
        s.dock.size = 70;
        save(&path, &s).unwrap();
        s.dock.size = 71;
        save(&path, &s).unwrap();
        assert!(!backup_text(&path).contains("\"version\": 1"), "the last good copy is of this version by now");
        assert_eq!(fs::read_to_string(&kept).unwrap(), old);
        assert_eq!(kept_names(&path), ["settings.json.v1"], "one copy and no others");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_copy_of_an_older_file_never_covers_another_file_and_never_stops_a_save() {
        let path = scratch("keep-older-taken");
        let old = r#"{ "version": 1, "settings": { "dock": { "size": 64 } } }"#;
        fs::write(&path, old).unwrap();
        fs::write(path.with_extension("json.v1"), "something else").unwrap();
        let mut s = Settings::default();
        s.dock.size = 50;
        save(&path, &s).unwrap();
        assert_eq!(fs::read_to_string(path.with_extension("json.v1")).unwrap(), "something else");
        assert_eq!(fs::read_to_string(path.with_extension("json.v1.1")).unwrap(), old);
        assert_eq!(load(&path), s);

        // Every name taken: the settings are saved all the same, an older file is no reason to lose a change.
        let path = scratch("keep-older-full");
        fs::write(&path, old).unwrap();
        for number in 0..KEPT_COPIES {
            let name = if number == 0 { "json.v1".to_string() } else { format!("json.v1.{number}") };
            fs::write(path.with_extension(name), format!("other {number}")).unwrap();
        }
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
        assert_eq!(kept_names(&path).len(), KEPT_COPIES, "and no copy was added");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn only_a_settings_file_of_an_older_version_is_kept_as_one() {
        assert_eq!(older_version(r#"{ "version": 1, "settings": {} }"#), Some(1));
        assert_eq!(older_version(r#"{ "version": 0, "settings": { "dock": {} } }"#), Some(0));
        for text in [
            r#"{ "version": 2, "settings": {} }"#,
            r#"{ "version": 3, "settings": {} }"#,
            r#"{ "version": 1 }"#,
            r#"{ "version": 1, "settings": 5 }"#,
            r#"{ "version": -1, "settings": {} }"#,
            r#"{ "version": "1", "settings": {} }"#,
            "{ not json",
            "",
        ] {
            assert_eq!(older_version(text), None, "{text}");
        }
        // A file of our own version, or one that is no settings file, leaves no copy behind however often it is saved.
        let path = scratch("keep-older-none");
        let mut s = Settings::default();
        save(&path, &s).unwrap();
        s.dock.size = 60;
        save(&path, &s).unwrap();
        fs::write(&path, "{ not json").unwrap();
        save(&path, &s).unwrap();
        assert!(kept_names(&path).is_empty(), "{:?}", kept_names(&path));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_journal_in_a_file_is_tidied_when_the_file_is_loaded_whole_or_in_part() {
        let path = scratch("journal-tidied");
        let steps = json!([
            { "name": "dock.pins", "was": [], "became": ["a"] },
            { "name": "general.startAtLogin", "was": false, "became": true },
            { "name": "general.hideTaskbar", "was": true, "became": false },
            { "name": "dock.size", "was": 60, "became": 48 }
        ]);
        for in_part in [false, true] {
            let mut settings = json!({ "dock": { "size": 48, "pins": ["a"] }, "general": { "startAtLogin": true, "hideTaskbar": false } });
            if in_part {
                settings["search"] = json!({ "webEngine": "nonsense" });
            }
            let text = json!({ "version": 2, "settings": settings, "undo": { "what": "reset", "steps": steps } }).to_string();
            fs::write(&path, text).unwrap();
            let loaded = load(&path);
            let names = loaded.undo.as_ref().map(|journal| journal.names());
            assert_eq!(names, Some(vec!["dock.size".to_owned()]), "in part: {in_part}; a journal from a file keeps only what a reset may change");
        }
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_file_that_does_not_know_the_kind_of_glass_comes_up_liquid_and_everything_else_stays_as_the_person_has_it() {
        use crate::model::{GlassStep, Material};
        assert_eq!(Settings::default().appearance.material, Material::Liquid);
        let path = scratch("liquid-by-default");
        // Version 1: there was no `appearance` at all. Version 2 written by this program before the choice: `appearance` without the name.
        let before = [
            text_of(1, json!({ "dock": { "size": 64, "pins": ["a"] }, "bar": { "height": 30 } })),
            text_of(2, json!({ "dock": { "size": 64, "pins": ["a"] }, "bar": { "height": 30 }, "appearance": { "glass": "dense", "accent": "red" } })),
            text_of(2, json!({ "dock": { "size": 64, "pins": ["a"] }, "bar": { "height": 30 }, "appearance": {} })),
        ];
        for (n, text) in before.iter().enumerate() {
            fs::write(&path, text).unwrap();
            assert!(is_whole(&path), "{n}: read whole");
            let loaded = load(&path);
            assert_eq!(loaded.appearance.material, Material::Liquid, "{n}");
            assert_eq!((loaded.dock.size, loaded.dock.pins.clone(), loaded.bar.height), (64, vec!["a".to_owned()], 30), "{n}");
            assert_eq!(loaded.appearance.glass, if n == 1 { GlassStep::Dense } else { GlassStep::Standard }, "{n}");
        }
        // The same, read name by name because another word of the file does not fit; the last good copy says frosted, and does not
        // count for a name that the file leaves out: only a word that is there and wrong is taken from it.
        let mut chosen = Settings::default();
        chosen.appearance.material = Material::Frosted;
        save(&path, &chosen).unwrap();
        save(&path, &chosen).unwrap();
        fs::write(&path, text_of(2, json!({ "dock": { "size": 70 }, "search": { "webEngine": "nonsense" } }))).unwrap();
        assert!(!is_whole(&path));
        let loaded = load(&path);
        assert_eq!((loaded.appearance.material, loaded.dock.size), (Material::Liquid, 70));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_kind_of_glass_that_is_empty_or_broken_is_liquid_and_the_choice_of_frosted_is_kept() {
        use crate::model::Material;
        let path = scratch("liquid-broken");
        for broken in [json!(""), json!("matte"), json!("Frosted"), json!(null), json!(0), json!(true), json!(["liquid"])] {
            fs::write(&path, text_of(2, json!({ "dock": { "size": 70 }, "appearance": { "material": broken, "glass": "thin" } }))).unwrap();
            let loaded = load(&path);
            assert_eq!(loaded.appearance.material, Material::Liquid, "{broken}");
            assert_eq!((loaded.dock.size, loaded.appearance.glass), (70, crate::model::GlassStep::Thin), "only the one word is lost: {broken}");
        }
        // A person who chose frosted has it back after a restart, in a file that is whole and in one that is read in part.
        let mut chosen = Settings::default();
        chosen.appearance.material = Material::Frosted;
        save(&path, &chosen).unwrap();
        assert!(is_whole(&path));
        assert_eq!(load(&path).appearance.material, Material::Frosted);
        let mut tree: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        tree["settings"]["search"]["webEngine"] = json!("nonsense");
        fs::write(&path, tree.to_string()).unwrap();
        assert!(!is_whole(&path));
        assert_eq!(load(&path).appearance.material, Material::Frosted, "what fits is the file's");
        // With a last good copy that says frosted, a broken word is taken from it, as every other setting's is. (The first save does
        // not copy a file that is read only in part; the second copies the whole one that the first wrote.)
        save(&path, &chosen).unwrap();
        save(&path, &chosen).unwrap();
        assert!(backup_text(&path).contains("\"frosted\""));
        let mut tree: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        tree["settings"]["appearance"]["material"] = json!("matte");
        fs::write(&path, tree.to_string()).unwrap();
        assert_eq!(load(&path).appearance.material, Material::Frosted);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn an_unknown_word_loses_only_that_setting() {
        let path = scratch("unknown-word");
        let mut s = Settings::default();
        s.dock.size = 72;
        s.dock.pins = vec!["a".into(), "b".into()];
        s.search.web_engine = crate::model::WebEngine::DuckDuckGo;
        s.grid = vec![GridItem::App("a".into())];
        s.folders = vec![KeptFolder { path: r"D:\Work".into(), name: "Work".into() }];
        s.hub.look = crate::model::HubLook::Board;
        let mut tree = serde_json::to_value(OnDisk::new(s.clone())).unwrap();
        tree["settings"]["search"]["webEngine"] = json!("altavista");
        fs::write(&path, tree.to_string()).unwrap();
        assert!(!is_whole(&path));
        let loaded = load(&path);
        assert_eq!(loaded.search.web_engine, crate::model::WebEngine::Bing, "no copy to take it from: it is the usual one");
        let mut expected = s.clone();
        expected.search.web_engine = crate::model::WebEngine::Bing;
        assert_eq!(loaded, expected, "all else is as it was: choices, pins, arrangement and folders");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn what_does_not_fit_is_taken_from_the_last_good_copy_when_that_has_it() {
        let path = scratch("unknown-word-backup");
        let mut s = Settings::default();
        s.search.web_engine = crate::model::WebEngine::Google;
        s.dock.size = 60;
        save(&path, &s).unwrap();
        s.dock.size = 72;
        save(&path, &s).unwrap();
        assert!(backup_text(&path).contains("\"google\""));
        // A later program wrote a word this one does not know, and went back to the old one.
        let mut tree: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        tree["settings"]["search"]["webEngine"] = json!("altavista");
        fs::write(&path, tree.to_string()).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.search.web_engine, crate::model::WebEngine::Google, "the copy's word, and not the usual one");
        assert_eq!(loaded.dock.size, 72, "what fits is the file's, not the copy's");
        // The copy has a bad word of its own: that name is the usual one, and the rest of both files counts.
        let mut backup: Value = serde_json::from_str(&backup_text(&path)).unwrap();
        backup["settings"]["search"]["webEngine"] = json!("yahoo");
        fs::write(backup_of(&path), backup.to_string()).unwrap();
        assert_eq!(load(&path).search.web_engine, crate::model::WebEngine::Bing);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn one_bad_entry_of_a_list_loses_only_itself() {
        let path = scratch("bad-entries");
        let text = r#"{
  "version": 2,
  "settings": {
    "dock": { "size": 70, "pins": ["a", 5, null, "b", ["c"], { "x": 1 }, "d"] },
    "hub": { "modules": ["sound", 3, "display"], "switches": "dark" }
  },
  "grid": ["a", 7, { "name": "Work", "apps": ["b"] }, { "name": "No apps" }, null, "c"],
  "folders": [{ "path": "D:\\Work", "name": "Work" }, 3, { "name": "No path" }, { "path": "D:\\Plans" }],
  "undo": { "what": "reset", "steps": [{ "name": "dock.size", "was": 72, "became": 48 }, { "name": 9 }, "no"] }
}"#;
        fs::write(&path, text).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.dock.size, 70);
        assert_eq!(loaded.dock.pins, ["a", "b", "d"]);
        assert_eq!(loaded.hub.modules, ["sound", "display"]);
        assert_eq!(loaded.hub.switches, Settings::default().hub.switches, "not a list: the usual one");
        assert_eq!(loaded.grid, [GridItem::App("a".into()), GridItem::Folder { name: "Work".into(), apps: vec!["b".into()] }, GridItem::App("c".into())]);
        assert_eq!(loaded.folders.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Work", "Plans"]);
        assert_eq!(loaded.undo.as_ref().map(|journal| journal.names()), Some(vec!["dock.size".to_owned()]));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_number_where_a_word_belongs_loses_only_that() {
        let path = scratch("number-for-word");
        let words_wrong = json!({
            "search": { "webEngine": 5, "files": false },
            "dock": { "size": 72, "autoHide": true },
            "appearance": { "glass": 3, "accent": "red" }
        });
        fs::write(&path, text_of(2, words_wrong)).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.search.web_engine, crate::model::WebEngine::Bing);
        assert!(!loaded.search.files);
        assert_eq!((loaded.dock.size, loaded.dock.auto_hide), (72, crate::model::DockAutoHide::Never));
        assert_eq!((loaded.appearance.glass, loaded.appearance.accent), (crate::model::GlassStep::Standard, crate::model::Accent::Red));
        // And a word where a number belongs, a number where a truth value belongs, a word that is only nearly right.
        let kinds_wrong = json!({ "dock": { "size": "big", "magnify": 1, "position": "Left", "previews": false }, "bar": { "height": 31 } });
        fs::write(&path, text_of(2, kinds_wrong)).unwrap();
        let loaded = load(&path);
        assert_eq!((loaded.dock.size, loaded.dock.magnify, loaded.dock.position), (48, true, crate::model::DockPosition::Bottom));
        assert_eq!((loaded.dock.previews, loaded.bar.height), (false, 31));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_whole_group_that_is_missing_has_the_usual_values_and_not_those_of_the_copy() {
        let path = scratch("missing-group");
        let mut s = Settings::default();
        s.dock.size = 80;
        save(&path, &s).unwrap();
        save(&path, &s).unwrap();
        assert!(backup_text(&path).contains("80"));
        // No `dock` at all, and a word that does not fit elsewhere: the file is read name by name.
        fs::write(&path, text_of(2, json!({ "bar": { "height": 33 }, "search": { "webEngine": "nonsense" } }))).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.dock.size, 48, "nothing there is the usual value: the file is from before, or leaves it out");
        assert_eq!(loaded.bar.height, 33);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_group_that_is_a_number_is_taken_from_the_copy_or_is_the_usual_one() {
        let path = scratch("group-is-number");
        let mut s = Settings::default();
        s.dock.size = 80;
        s.bar.height = 24;
        save(&path, &s).unwrap();
        save(&path, &s).unwrap();
        fs::write(&path, text_of(2, json!({ "dock": 5, "bar": { "height": 33 }, "search": null, "overview": [1, 2], "corners": "none" }))).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.dock.size, 80, "the copy has it");
        assert_eq!(loaded.bar.height, 33, "and the rest of the file counts");
        // Without a copy.
        fs::remove_file(backup_of(&path)).unwrap();
        let loaded = load(&path);
        assert_eq!((loaded.dock.size, loaded.bar.height), (48, 33));
        assert_eq!(loaded.search, Settings::default().search);
        assert_eq!(loaded.overview, Settings::default().overview);
        assert_eq!(loaded.corners, Settings::default().corners);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_file_cut_off_in_the_middle_is_not_read_and_the_copy_is() {
        let path = scratch("cut-off");
        let mut s = Settings::default();
        s.dock.size = 72;
        s.dock.pins = vec!["a".into()];
        save(&path, &s).unwrap();
        save(&path, &s).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        for cut in [text.len() / 3, text.len() / 2, text.len() - 5] {
            fs::write(&path, &text.as_bytes()[..cut]).unwrap();
            assert_eq!(load(&path), s, "cut at {cut}");
        }
        // With no copy there is nothing to read.
        fs::remove_file(backup_of(&path)).unwrap();
        assert_eq!(load(&path), Settings::default());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_file_of_version_three_is_refused_whole_and_the_copy_is_read_not_its_settings() {
        let path = scratch("version-three");
        let mut s = Settings::default();
        s.dock.size = 72;
        save(&path, &s).unwrap();
        save(&path, &s).unwrap();
        // A newer program, with a word this one does not know in it as well: nothing of it may be used.
        let newer = text_of(3, json!({ "dock": { "size": 30, "position": "diagonal" }, "bar": { "height": 40 } }));
        fs::write(&path, &newer).unwrap();
        let loaded = load(&path);
        assert_eq!((loaded.dock.size, loaded.bar.height), (72, 28));
        // Saving keeps it aside and does not make it the copy.
        let backup = backup_text(&path);
        s.dock.size = 73;
        save(&path, &s).unwrap();
        assert_eq!(fs::read_to_string(path.with_extension("json.v3")).unwrap(), newer);
        assert_eq!(backup_text(&path), backup);
        // Without a copy, the usual values.
        fs::write(&path, &newer).unwrap();
        fs::remove_file(backup_of(&path)).unwrap();
        assert_eq!(load(&path), Settings::default());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn an_empty_file_and_a_file_that_is_not_an_object_are_not_read() {
        let path = scratch("empty");
        let mut s = Settings::default();
        s.dock.size = 72;
        save(&path, &s).unwrap();
        save(&path, &s).unwrap();
        for text in ["", "   \n", "null", "[]", "5", "\"settings\"", "{}", r#"{ "version": 2 }"#, r#"{ "settings": { "dock": { "size": 30 } } }"#,
                     r#"{ "version": "2", "settings": {} }"#, r#"{ "version": -1, "settings": {} }"#, r#"{ "version": 2, "settings": 5 }"#] {
            fs::write(&path, text).unwrap();
            assert_eq!(load(&path), s, "{text:?}");
        }
        fs::remove_file(backup_of(&path)).unwrap();
        for text in ["", "{}", r#"{ "version": 2 }"#] {
            fs::write(&path, text).unwrap();
            assert_eq!(load(&path), Settings::default(), "{text:?}");
        }
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_missing_file_with_a_copy_is_read_from_the_copy() {
        let path = scratch("missing-file");
        let mut s = Settings::default();
        s.dock.size = 72;
        save(&path, &s).unwrap();
        save(&path, &s).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(load(&path), s);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_file_read_in_part_is_never_copied_over_the_last_good_copy() {
        let path = scratch("part-and-backup");
        let mut s = Settings::default();
        s.dock.size = 60;
        save(&path, &s).unwrap();
        s.dock.size = 72;
        save(&path, &s).unwrap();
        let good_copy = backup_text(&path);
        assert!(good_copy.contains("60"), "the copy is the file before this one");

        // The file now has a word this program does not know.
        let mut tree: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        tree["settings"]["search"]["webEngine"] = json!("altavista");
        fs::write(&path, tree.to_string()).unwrap();
        let mut loaded = load(&path);
        assert_eq!(loaded.dock.size, 72);

        // A change, and the save: the copy stays what it was, and the file is whole again.
        loaded.dock.size = 74;
        save(&path, &loaded).unwrap();
        assert_eq!(backup_text(&path), good_copy);
        assert!(is_whole(&path));
        assert_eq!(load(&path), loaded);

        // The next save is of a whole file, so the copy follows.
        loaded.dock.size = 75;
        save(&path, &loaded).unwrap();
        assert!(backup_text(&path).contains("74"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn what_is_read_in_part_is_not_written_into_the_file_before_a_change_asks_for_it() {
        let path = scratch("part-untouched");
        let text = text_of(2, json!({ "dock": { "size": 72 }, "search": { "webEngine": "brave" } }));
        fs::write(&path, &text).unwrap();
        let _ = load(&path);
        assert_eq!(fs::read_to_string(&path).unwrap(), text, "loading changes nothing on the disk");
        assert!(!backup_of(&path).exists());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn what_stands_beside_the_settings_comes_back_from_a_file_that_is_read_in_part() {
        let path = scratch("beside-in-part");
        let mut s = Settings::default();
        s.grid = vec![GridItem::App("a".into())];
        s.folders = vec![KeptFolder { path: r"D:\Work".into(), name: "Work".into() }];
        s.dock.size = 72;
        let mut tree = serde_json::to_value(OnDisk::new(s.clone())).unwrap();
        tree["settings"]["appearance"]["glass"] = json!("opaque");
        fs::write(&path, tree.to_string()).unwrap();
        let loaded = load(&path);
        assert_eq!((loaded.grid, loaded.folders, loaded.dock.size), (s.grid, s.folders, 72));

        // A list that is no list: the copy's, if there is one.
        let mut earlier = Settings::default();
        earlier.grid = vec![GridItem::App("old".into())];
        save(&path, &earlier).unwrap();
        save(&path, &earlier).unwrap();
        tree["grid"] = json!(5);
        tree["folders"] = json!("none");
        fs::write(&path, tree.to_string()).unwrap();
        let loaded = load(&path);
        assert_eq!((loaded.grid, loaded.folders.len()), (earlier.grid, 0));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn what_can_be_taken_back_is_in_the_file_beside_the_settings_and_comes_back() {
        let path = scratch("journal");
        let mut s = Settings::default();
        s.dock.size = 72;
        crate::journal::reset(&mut s, &["dock.size".to_owned()]).unwrap();
        save(&path, &s).unwrap();
        let text: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(text["undo"], json!({ "what": "reset", "steps": [{ "name": "dock.size", "was": 72, "became": 48 }] }));
        assert!(text["settings"].get("undo").is_none(), "no page is told of it among the settings");
        assert_eq!(load(&path), s);
        // None is not written.
        s.undo = None;
        save(&path, &s).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("undo"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_file_written_by_hand_cannot_make_the_lists_or_the_seed_hold_what_they_may_not() {
        let path = scratch("hand-written");
        fs::write(&path, text_of(2, json!({
            "hub": { "modules": ["battery", "bogus", "sound", "battery", "sound"], "switches": [] },
            "wallpaper": { "seed": 5000000 },
        }))).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.hub.modules, ["battery", "sound"], "known words, each once, in the order of the file");
        assert!(loaded.hub.switches.is_empty(), "and the list may be empty");
        assert_eq!(loaded.wallpaper.seed, 1_000_000);
        fs::write(&path, text_of(2, json!({ "wallpaper": { "seed": 0 } }))).unwrap();
        assert_eq!(load(&path).wallpaper.seed, 1);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_new_file_is_always_version_two_and_saving_is_still_new_file_flush_swap() {
        let path = scratch("version-two");
        save(&path, &Settings::default()).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"version\": 2"));
        assert!(!path.with_extension("json.new").exists());
        assert!(!backup_of(&path).exists(), "the first save has no file to copy");
        assert_eq!(load(&path), Settings::default());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    // What a change leaves alone ----------------------------------------------------------------------

    /// Every field named, none left to `..`: a field added to `Settings` does not compile here until it has been given a value, and
    /// the test below then holds that a change of any setting finds it again.
    fn filled() -> Settings {
        Settings {
            appearance: Default::default(),
            bar: Default::default(),
            dock: Default::default(),
            search: Default::default(),
            overview: Default::default(),
            corners: Default::default(),
            general: Default::default(),
            hub: Default::default(),
            wallpaper: Default::default(),
            app_grid: Default::default(),
            grid: vec![GridItem::App("a".into()), GridItem::Folder { name: "Work".into(), apps: vec!["b".into()] }],
            folders: vec![KeptFolder { path: r"D:\Work".into(), name: "Work".into() }],
            grid_hidden: vec!["c".into(), "d".into()],
            undo: Some(Journal {
                what: journal::What::Reset,
                steps: vec![journal::Step { name: "bar.height".into(), was: json!(30), became: json!(28) }],
            }),
        }
    }

    #[test]
    fn a_change_of_any_setting_leaves_everything_that_the_pages_are_not_told_as_it_was() {
        let before = filled();
        let mut s = before.clone();
        apply(&mut s, "dock.size", json!(64)).unwrap();
        assert_eq!(s.dock.size, 64);
        assert_eq!(s.beside(), before.beside());
        // Whatever it is, all of it: the settings are the one thing that changed.
        let mut expected = before.clone();
        expected.dock.size = 64;
        assert_eq!(s, expected);
        // One change by each kind of path, so that no kind of change forgets any of it.
        for (path, value) in [
            ("hub.modules", json!(["sound"])),
            ("bar.clock24h", json!(true)),
            ("search.shortcut", json!("Ctrl+Alt+K")),
            ("appearance.glass", json!("clear")),
        ] {
            apply(&mut s, path, value).unwrap();
            assert_eq!(s.beside(), before.beside(), "{path}");
        }
        // And what has no name cannot be changed by one.
        for path in ["grid", "folders", "gridHidden", "grid_hidden", "undo", "undo.what", "grid.0"] {
            assert!(apply(&mut s, path, json!([])).is_err(), "{path}");
        }
        assert_eq!(s.beside(), before.beside());
    }

    #[test]
    fn what_stands_beside_the_settings_is_taken_out_put_back_and_copied_as_one() {
        let mut s = filled();
        let copy = s.beside();
        let each = !copy.grid.is_empty() && !copy.folders.is_empty() && !copy.grid_hidden.is_empty() && copy.undo.is_some();
        assert!(each, "the test fills each of them");
        let taken = s.take_beside();
        assert_eq!(taken, copy);
        assert_eq!(s.beside(), Default::default());
        s.set_beside(taken);
        assert_eq!(s, filled());
    }

    // The table ---------------------------------------------------------------------------------------

    /// Every setting of `settings`, as the dotted name of each leaf and its value. A list is one setting.
    fn leaves(settings: &Settings) -> Vec<(String, Value)> {
        fn walk(value: &Value, at: &str, out: &mut Vec<(String, Value)>) {
            match value {
                Value::Object(group) => {
                    for (key, inner) in group {
                        walk(inner, &if at.is_empty() { key.clone() } else { format!("{at}.{key}") }, out);
                    }
                }
                leaf => out.push((at.to_owned(), leaf.clone())),
            }
        }
        let mut out = Vec::new();
        walk(&serde_json::to_value(settings).unwrap(), "", &mut out);
        out
    }

    #[test]
    fn the_table_is_read_and_every_name_is_there_once() {
        let entries = table().entries();
        assert!(entries.len() >= 40, "{} entries: the table was not read", entries.len());
        let names: HashSet<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names.len(), entries.len(), "a name is twice in the table");
        for entry in entries {
            assert_eq!(table().get(&entry.name).map(|found| &found.name), Some(&entry.name));
            let kind = entry.kind;
            // What each kind has to say about itself, and nothing it does not use.
            assert_eq!(!entry.words.is_empty(), matches!(kind, Kind::Word | Kind::List), "{}: words", entry.name);
            // A text has no range, only the most characters it may have.
            assert_eq!(entry.min.is_some() && entry.max.is_some(), matches!(kind, Kind::Whole | Kind::Number), "{}: range", entry.name);
            assert_eq!(entry.max.is_some(), matches!(kind, Kind::Whole | Kind::Number | Kind::Text), "{}: most", entry.name);
            assert!(entry.min.is_none() || entry.max.is_some(), "{}: both ends or none", entry.name);
            assert!(entry.min.zip(entry.max).is_none_or(|(min, max)| min < max), "{}", entry.name);
            // A step is for a number or a whole number and fits the range; "or nothing" is for a whole number that may be 0.
            assert!(entry.step.is_none_or(|step| step > 0.0 && matches!(kind, Kind::Whole | Kind::Number)), "{}: step", entry.name);
            assert!(!entry.zero || kind == Kind::Whole && entry.min.is_some_and(|min| min > 0.0), "{}: zero", entry.name);
        }
        assert!(table().get("dock").is_none() && table().get("dock.pins.0").is_none() && table().get("").is_none());
    }

    #[test]
    fn every_setting_has_a_line_in_the_table_and_every_line_a_setting_with_the_same_default() {
        let found = leaves(&Settings::default());
        let named: HashSet<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
        let table_names: HashSet<&str> = table().entries().iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(named.difference(&table_names).collect::<Vec<_>>(), Vec::<&&str>::new(), "settings that the table does not name");
        assert_eq!(table_names.difference(&named).collect::<Vec<_>>(), Vec::<&&str>::new(), "lines of the table that name no setting");
        for (name, value) in &found {
            assert_eq!(&table().get(name).unwrap().default, value, "the usual value of {name}");
        }
        // Every usual word is one of the words, and every usual list is one that the program would keep as it is.
        for entry in table().entries() {
            match entry.kind {
                Kind::Word => assert!(entry.words.iter().any(|word| *word == entry.default), "{}", entry.name),
                Kind::List => {
                    let usual: Vec<String> = serde_json::from_value(entry.default.clone()).unwrap();
                    let known: Vec<&str> = entry.words.iter().map(String::as_str).collect();
                    assert_eq!(clean_words(&usual, &known), usual, "{}", entry.name);
                }
                Kind::Whole | Kind::Number => {
                    let usual = entry.default.as_f64().unwrap();
                    assert!(entry.zero && usual == 0.0 || entry.min.unwrap() <= usual && usual <= entry.max.unwrap(), "{}", entry.name);
                    assert!(entry.step.is_none_or(|step| (usual / step - (usual / step).round()).abs() < 1e-9), "{}: on a step", entry.name);
                }
                Kind::Text => {
                    let usual = entry.default.as_str().expect("a text is a string");
                    assert!(usual.chars().count() <= entry.max.unwrap() as usize, "{}", entry.name);
                }
                Kind::Yes => assert!(entry.default.is_boolean(), "{}", entry.name),
                Kind::Chord => assert!(entry.default.is_string(), "{}", entry.name),
                Kind::Pins => assert_eq!(entry.default, json!([])),
                Kind::Clock => assert_eq!(entry.default, Value::Null),
            }
        }
    }

    #[test]
    fn only_the_pins_what_starts_at_sign_in_the_taskbar_and_what_search_has_learned_are_left_out_of_a_reset() {
        let mut left_out: Vec<&str> = table().entries().iter().filter(|entry| !entry.reset).map(|entry| entry.name.as_str()).collect();
        left_out.sort_unstable();
        assert_eq!(left_out, ["dock.pins", "general.hideTaskbar", "general.inPlace", "general.startAtLogin", "search.learn"]);
    }

    #[test]
    fn a_loaded_settings_file_brings_nothing_that_reaches_outside_the_program_or_changes_the_picture_on_the_desktop() {
        let mut kept_out: Vec<&str> = table().entries().iter().filter(|entry| !entry.carry).map(|entry| entry.name.as_str()).collect();
        kept_out.sort_unstable();
        let mut expected = vec!["dock.pins", "general.hideTaskbar", "general.inPlace", "general.startAtLogin", "search.learn", "search.webAddress"];
        let wallpaper: Vec<&str> = table().entries().iter().map(|entry| entry.name.as_str()).filter(|name| name.starts_with("wallpaper.")).collect();
        assert_eq!(wallpaper.len(), 11, "every name of the wallpaper, and a new one is judged here at once");
        expected.extend(wallpaper);
        expected.sort_unstable();
        assert_eq!(kept_out, expected);
    }

    #[test]
    fn the_eight_colours_of_the_accent_stand_beside_its_words() {
        let accent = table().get("appearance.accent").unwrap();
        let mut coloured: Vec<&str> = accent.colours.keys().map(String::as_str).collect();
        coloured.sort_unstable();
        let mut own: Vec<&str> = accent.words.iter().map(String::as_str).filter(|word| !["windows", "wallpaper"].contains(word)).collect();
        own.sort_unstable();
        assert_eq!(coloured, own, "a colour for each word that is one of ours, and for no other");
        assert_eq!(own.len(), 8);
        for (word, colour) in &accent.colours {
            assert!(colour.len() == 7 && colour.starts_with('#') && colour[1..].chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')), "{word}: {colour}");
        }
        assert!(table().entries().iter().filter(|entry| entry.name != "appearance.accent").all(|entry| entry.colours.is_empty()));
    }

    /// The words the type itself takes, as serde lists them when it refuses one.
    fn words_of_the_type(name: &str) -> Vec<String> {
        let error = apply(&mut Settings::default(), name, json!("zzz-no-such-word")).unwrap_err();
        let list = error.split("expected").nth(1).unwrap_or_else(|| panic!("{name}: {error}"));
        list.split('`').skip(1).step_by(2).map(str::to_owned).collect()
    }

    #[test]
    fn the_words_of_the_table_are_the_words_of_the_types_and_a_list_has_the_words_of_its_constant() {
        for entry in table().entries().iter().filter(|entry| entry.kind == Kind::Word) {
            let (mut table_words, mut type_words) = (entry.words.clone(), words_of_the_type(&entry.name));
            table_words.sort_unstable();
            type_words.sort_unstable();
            assert_eq!(table_words, type_words, "{}", entry.name);
            // Each is taken, and is written as it was given.
            for word in &entry.words {
                let mut s = Settings::default();
                apply(&mut s, &entry.name, json!(word)).unwrap_or_else(|error| panic!("{}: {word}: {error}", entry.name));
                assert_eq!(value_of(&s, &entry.name), Some(json!(word)), "{}", entry.name);
            }
        }
        let words = |name: &str| table().get(name).unwrap().words.iter().map(String::as_str).collect::<Vec<_>>();
        assert_eq!(words("hub.modules"), HUB_MODULES);
        assert_eq!(words("hub.switches"), HUB_SWITCHES);
        assert_eq!(words("bar.items"), BAR_ITEMS);
        let mut lists: Vec<&str> = table().entries().iter().filter(|entry| entry.kind == Kind::List).map(|entry| entry.name.as_str()).collect();
        lists.sort_unstable();
        assert_eq!(lists, ["bar.items", "hub.modules", "hub.switches"], "a list that has no constant to be cleaned by");
        let chords = table().entries().iter().filter(|entry| entry.kind == Kind::Chord).count();
        assert_eq!(chords, shortcuts(&mut Settings::default()).len(), "a shortcut that the table does not name, or the other way round");
    }

    #[test]
    fn a_word_that_is_not_one_is_refused_for_every_setting_that_is_one_of_some_words() {
        for entry in table().entries().iter().filter(|entry| entry.kind == Kind::Word) {
            let mut s = Settings::default();
            let before = s.clone();
            // The nearly right word is wrong too.
            let nearly = json!(entry.words[0].to_uppercase());
            for wrong in [json!("zzz"), json!(""), json!(5), json!(true), json!(null), json!(["x"]), json!({}), nearly] {
                let error = apply(&mut s, &entry.name, wrong.clone()).unwrap_err();
                assert!(error.starts_with(&format!("{}: ", entry.name)), "{error}");
                assert_eq!(s, before, "{} {wrong}", entry.name);
            }
        }
        // In the words that the stand-in of the pages has to say as well.
        let error = apply(&mut Settings::default(), "appearance.glass", json!("opaque")).unwrap_err();
        assert_eq!(error, "appearance.glass: unknown variant `opaque`, expected one of `clear`, `thin`, `standard`, `dense`, `solid`");
        let error = apply(&mut Settings::default(), "appearance.material", json!("matte")).unwrap_err();
        assert_eq!(error, "appearance.material: unknown variant `matte`, expected `liquid` or `frosted`");
        let error = apply(&mut Settings::default(), "appearance.text", json!(5)).unwrap_err();
        assert_eq!(error, "appearance.text: invalid type: integer `5`, expected string or map");
    }

    /// What `apply` says when it refuses `value` for `name`, the whole sentence.
    fn said(name: &str, value: Value) -> String {
        apply(&mut Settings::default(), name, value).unwrap_err()
    }

    /// The stand-in core of the pages says these sentences too (`ui/src/lib/mock/core.settings.test.ts` holds the same ones), so that a
    /// page that is tried in a browser shows what it will show in the program.
    #[test]
    fn a_refusal_says_the_sentences_that_the_stand_in_of_the_pages_says() {
        for (name, value, sentence) in [
            ("appearance.text", json!(true), "invalid type: boolean `true`, expected string or map"),
            ("appearance.text", json!(null), "invalid type: null, expected string or map"),
            ("appearance.text", json!(["x"]), "invalid type: sequence, expected string or map"),
            ("appearance.text", json!({}), "invalid value: map, expected map with a single key"),
            ("general.quickPreview", json!("yes"), "invalid type: string \"yes\", expected a boolean"),
            ("general.quickPreview", json!(1), "invalid type: integer `1`, expected a boolean"),
            ("general.quickPreview", json!(null), "invalid type: null, expected a boolean"),
            ("bar.clock24h", json!("24"), "invalid type: string \"24\", expected a boolean"),
            ("dock.size", json!("big"), "invalid type: string \"big\", expected u32"),
            ("dock.size", json!(1.5), "invalid type: floating point `1.5`, expected u32"),
            ("dock.size", json!(-1), "invalid value: integer `-1`, expected u32"),
            ("dock.size", json!(5_000_000_000_u64), "invalid value: integer `5000000000`, expected u32"),
            ("dock.size", json!(null), "invalid type: null, expected u32"),
            ("dock.magnifyScale", json!("x"), "invalid type: string \"x\", expected f64"),
            ("search.shortcut", json!(5), "invalid type: integer `5`, expected a string"),
            ("hub.modules", json!("sound"), "invalid type: string \"sound\", expected a sequence"),
            ("hub.modules", json!([1]), "invalid type: integer `1`, expected a string"),
            ("hub.modules", json!(null), "invalid type: null, expected a sequence"),
            ("dock.pins", json!({}), "invalid type: map, expected a sequence"),
        ] {
            assert_eq!(said(name, value.clone()), format!("{name}: {sentence}"), "{name} {value}");
        }
        assert_eq!(said("dock", json!(5)), "dock is a group of settings, not one setting");
        assert_eq!(said("dock.nothing", json!(5)), "no setting named dock.nothing");
        assert_eq!(said("dock.pins.99", json!("a")), "no setting named dock.pins.99");
    }

    #[test]
    fn a_number_outside_its_range_is_brought_inside_and_what_is_not_a_number_is_refused() {
        for entry in table().entries().iter().filter(|entry| matches!(entry.kind, Kind::Whole | Kind::Number)) {
            let (min, max) = (entry.min.unwrap(), entry.max.unwrap());
            let name = entry.name.as_str();
            let mut s = Settings::default();
            let number = |n: f64| if entry.kind == Kind::Whole { json!(n as i64) } else { json!(n) };
            let held = |s: &Settings| value_of(s, name).unwrap().as_f64().unwrap();
            for inside in [min, max, (min + max) / 2.0] {
                if entry.kind == Kind::Whole && inside.fract() != 0.0 {
                    continue;
                }
                apply(&mut s, name, number(inside)).unwrap();
                assert_eq!(held(&s), inside, "{name}");
            }
            apply(&mut s, name, number(max + 1.0)).unwrap();
            assert_eq!(held(&s), max, "{name} above");
            apply(&mut s, name, number(max * 1000.0)).unwrap();
            assert_eq!(held(&s), max, "{name} far above");
            // Below the range: a whole number that cannot be negative refuses a negative one, and the others bring it inside.
            if min >= 1.0 || min < 0.0 || entry.kind == Kind::Number {
                apply(&mut s, name, number(min - 1.0)).unwrap();
                assert_eq!(held(&s), min, "{name} below");
                if min < 0.0 || entry.kind == Kind::Number {
                    apply(&mut s, name, number(min - 1000.0)).unwrap();
                    assert_eq!(held(&s), min, "{name} far below");
                }
            }
            // "As many as fit" is a value too, and what lies between it and the range is the range's end.
            if entry.zero {
                apply(&mut s, name, number(0.0)).unwrap();
                assert_eq!(held(&s), 0.0, "{name} zero");
                apply(&mut s, name, number(min - 1.0)).unwrap();
                assert_eq!(held(&s), min, "{name} just above zero");
            }
            let before = s.clone();
            for wrong in [json!("big"), json!(true), json!(null), json!([1]), json!({})] {
                assert!(apply(&mut s, name, wrong).is_err(), "{name}");
            }
            if entry.kind == Kind::Whole {
                let negative_may_be = min < 0.0;
                for wrong in [json!(1.5), json!(-1), json!(5_000_000_000_u64)] {
                    assert!(negative_may_be && wrong == json!(-1) || apply(&mut s, name, wrong.clone()).is_err(), "{name} {wrong}");
                }
            }
            assert_eq!(s, before, "{name}");
        }
    }

    #[test]
    fn a_number_of_the_dock_that_is_not_finite_is_the_usual_one_after_tidying() {
        let mut s = Settings::default();
        s.dock.magnify_scale = f64::NAN;
        sanitize(&mut s);
        assert_eq!(s.dock.magnify_scale, 1.7);
        s.dock.magnify_scale = f64::INFINITY;
        sanitize(&mut s);
        assert_eq!(s.dock.magnify_scale, 1.7);
    }

    #[test]
    fn the_other_kinds_take_what_they_say_and_refuse_the_rest() {
        let mut s = Settings::default();
        for entry in table().entries() {
            let name = entry.name.as_str();
            match entry.kind {
                Kind::Yes => {
                    for ok in [true, false] {
                        apply(&mut s, name, json!(ok)).unwrap();
                        assert_eq!(value_of(&s, name), Some(json!(ok)));
                    }
                    for wrong in [json!("yes"), json!(1), json!(null), json!([])] {
                        assert!(apply(&mut s, name, wrong).is_err(), "{name}");
                    }
                }
                Kind::Clock => {
                    for ok in [json!(true), json!(false), json!(null)] {
                        apply(&mut s, name, ok.clone()).unwrap();
                        assert_eq!(value_of(&s, name), Some(ok));
                    }
                    assert!(apply(&mut s, name, json!("24")).is_err());
                    assert!(apply(&mut s, name, json!(1)).is_err());
                }
                Kind::Chord => {
                    apply(&mut s, name, json!("")).unwrap();
                    assert_eq!(value_of(&s, name), Some(json!("")), "{name}: none is allowed");
                    apply(&mut s, name, json!("Win+Alt+K")).unwrap();
                    assert_eq!(value_of(&s, name), Some(json!("Win+Alt+K")));
                    for wrong in [json!(5), json!(null), json!("Ctrl+C"), json!("Alt+Banana")] {
                        assert!(apply(&mut s, name, wrong.clone()).is_err(), "{name} {wrong}");
                    }
                }
                Kind::Pins => {
                    apply(&mut s, name, json!(["a", "b", "a", ""])).unwrap();
                    assert_eq!(value_of(&s, name), Some(json!(["a", "b"])));
                    for wrong in [json!("a"), json!(5), json!(null), json!([1])] {
                        assert!(apply(&mut s, name, wrong).is_err(), "{name}");
                    }
                }
                Kind::List => {
                    let words: Vec<&str> = entry.words.iter().map(String::as_str).collect();
                    // All of them, in the order given; unknown words and repeats dropped; may be empty.
                    let mut reversed: Vec<&str> = words.clone();
                    reversed.reverse();
                    apply(&mut s, name, json!(reversed)).unwrap();
                    assert_eq!(value_of(&s, name), Some(json!(reversed)), "{name}: the order is the person's");
                    let mixed = json!([words[1], "zzz", words[0], words[1], "", words[0].to_uppercase()]);
                    apply(&mut s, name, mixed).unwrap();
                    assert_eq!(value_of(&s, name), Some(json!([words[1], words[0]])), "{name}");
                    apply(&mut s, name, json!([])).unwrap();
                    assert_eq!(value_of(&s, name), Some(json!([])), "{name}: may be empty");
                    apply(&mut s, name, json!(["zzz"])).unwrap();
                    assert_eq!(value_of(&s, name), Some(json!([])), "{name}");
                    for wrong in [json!("sound"), json!(5), json!(null), json!([1]), json!({})] {
                        assert!(apply(&mut s, name, wrong).is_err(), "{name}");
                    }
                }
                Kind::Text => {
                    apply(&mut s, name, json!("")).unwrap();
                    assert_eq!(value_of(&s, name), Some(json!("")), "{name}: none is allowed");
                    for wrong in [json!(5), json!(null), json!(true), json!(["a"]), json!({})] {
                        assert!(apply(&mut s, name, wrong.clone()).is_err(), "{name} {wrong}");
                    }
                }
                Kind::Word | Kind::Whole | Kind::Number => {}
            }
        }
    }

    /// A valid value for the setting that is not its usual one.
    fn different(entry: &Entry) -> Value {
        let (min, max) = (entry.min.unwrap_or(0.0), entry.max.unwrap_or(0.0));
        let far = if entry.default.as_f64() == Some(max) { min } else { max };
        match entry.kind {
            Kind::Yes => json!(!entry.default.as_bool().unwrap()),
            Kind::Whole => json!(far as i64),
            Kind::Number => json!(far),
            Kind::Word => json!(entry.words.iter().rev().find(|word| **word != entry.default).unwrap()),
            Kind::List => json!(entry.words.iter().rev().take(2).collect::<Vec<_>>()),
            Kind::Chord => json!("Win+Alt+K"),
            Kind::Pins => json!(["one", "two"]),
            Kind::Clock => json!(true),
            // The only text there is, the address of a web search.
            Kind::Text => json!("https://example.com/search?q=%s"),
        }
    }

    /// A valid value that is neither `first` nor, for the lists, the same list.
    fn other_than(entry: &Entry, first: &Value) -> Value {
        let (min, max) = (entry.min.unwrap_or(0.0), entry.max.unwrap_or(0.0));
        match entry.kind {
            Kind::Yes => json!(!first.as_bool().unwrap()),
            Kind::Clock => json!(false),
            // The middle, but not where that is the usual value, as it is for the turn of the colours.
            Kind::Whole => {
                let middle = ((min + max) / 2.0).floor();
                json!(if Some(middle) == entry.default.as_f64() || Some(middle) == first.as_f64() { min } else { middle } as i64)
            }
            Kind::Number => json!((min + max) / 2.0),
            Kind::Word => json!(entry.words.iter().find(|word| json!(word) != *first).unwrap()),
            Kind::List => json!(entry.words.iter().take(3).collect::<Vec<_>>()),
            Kind::Chord => json!("Win+Alt+J"),
            Kind::Pins => json!(["three"]),
            Kind::Text => json!("https://example.org/find?q=%s"),
        }
    }

    /// Settings in which every setting is chosen: not at its usual value. With `second`, other choices than the first set has.
    fn everything_chosen(second: bool) -> Settings {
        let mut s = Settings::default();
        for entry in table().entries() {
            let first = different(entry);
            let value = if second { other_than(entry, &first) } else { first };
            apply(&mut s, &entry.name, value).unwrap_or_else(|error| panic!("{error}"));
        }
        s.grid = vec![GridItem::App("a".into())];
        s.folders = vec![KeptFolder { path: r"D:\Work".into(), name: "Work".into() }];
        s
    }

    #[test]
    fn one_setting_that_does_not_fit_loses_only_itself_whichever_it_is() {
        let chosen = everything_chosen(false);
        let mut changed = 0;
        for (name, value) in leaves(&chosen) {
            let entry = table().get(&name).unwrap();
            if entry.kind != Kind::Pins {
                assert_ne!(value, entry.default, "{name} is chosen in the test");
            }
            changed += 1;
            // What cannot be the value, whatever the setting: a text is one for a chord, which is tidied, and a number is one for a number,
            // which is brought inside its range.
            let mut broken_ways = vec![json!({ "no": "setting" }), json!([[1]])];
            if entry.kind != Kind::Chord {
                broken_ways.push(json!("zzz-no-such-word"));
            }
            if entry.kind != Kind::Number {
                broken_ways.push(json!(-1.5));
            }
            for broken in broken_ways {
                // Where a list can have a bad entry, a list of bad entries is the same as none.
                let path = scratch("one-lost");
                let mut tree = serde_json::to_value(OnDisk::new(chosen.clone())).unwrap();
                *tree.pointer_mut(&format!("/settings{}", pointer(&name))).unwrap() = broken.clone();
                fs::write(&path, tree.to_string()).unwrap();
                let loaded = load(&path);
                let _ = fs::remove_dir_all(path.parent().unwrap());
                for (other, held) in leaves(&loaded) {
                    let expected = if other != name {
                        leaves(&chosen).into_iter().find(|(n, _)| *n == other).unwrap().1
                    } else if matches!(entry.kind, Kind::List | Kind::Pins) && broken == json!([[1]]) {
                        json!([])
                    } else {
                        entry.default.clone()
                    };
                    assert_eq!(held, expected, "{other}, with {name} broken as {broken}");
                }
                assert_eq!(loaded.beside(), chosen.beside(), "{name}");
            }
        }
        assert!(changed >= 40);
    }

    #[test]
    fn what_does_not_fit_is_the_value_of_the_copy_for_every_setting_that_the_copy_has() {
        let (chosen, earlier) = (everything_chosen(false), everything_chosen(true));
        assert_ne!(leaves(&chosen), leaves(&earlier));
        let path = scratch("one-from-copy");
        for (name, _) in leaves(&chosen) {
            let entry = table().get(&name).unwrap();
            if matches!(entry.kind, Kind::List | Kind::Pins) {
                continue;
            }
            fs::write(backup_of(&path), serde_json::to_string(&OnDisk::new(earlier.clone())).unwrap()).unwrap();
            let mut tree = serde_json::to_value(OnDisk::new(chosen.clone())).unwrap();
            *tree.pointer_mut(&format!("/settings{}", pointer(&name))).unwrap() = json!({ "no": "setting" });
            fs::write(&path, tree.to_string()).unwrap();
            let loaded = load(&path);
            for (other, held) in leaves(&loaded) {
                let from = if other == name { &earlier } else { &chosen };
                assert_eq!(Some(held), value_of(from, &other), "{other}, with {name} broken");
            }
        }
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    // What 0.3.0 brought -----------------------------------------------------------------------------

    #[derive(Deserialize)]
    struct AddressCase {
        text: String,
        fits: bool,
        why: String,
    }

    /// The cases of `web_address_cases.json`, which the stand-in of the pages is held to as well.
    fn address_cases() -> Vec<AddressCase> {
        serde_json::from_str(include_str!("web_address_cases.json")).expect("web_address_cases.json is a list of cases")
    }

    #[test]
    fn the_address_of_the_own_web_search_is_judged_by_the_cases_that_the_stand_in_is_held_to() {
        let cases = address_cases();
        assert!(cases.len() >= 40 && cases.iter().filter(|case| case.fits).count() >= 10 && cases.iter().filter(|case| !case.fits).count() >= 20);
        for case in &cases {
            assert_eq!(web_address_fits(&case.text), case.fits, "{:?}: {}", case.text, case.why);
        }
        // The most: 500 characters, not 501. The same two in the stand-in's test.
        let long = |extra: usize| format!("https://example.com/?q=%s{}", "a".repeat(extra));
        assert_eq!(long(475).chars().count(), MOST_WEB_ADDRESS);
        assert!(web_address_fits(&long(475)) && !web_address_fits(&long(476)));
        assert_eq!(table().get("search.webAddress").unwrap().max, Some(MOST_WEB_ADDRESS as f64));
    }

    #[test]
    fn a_change_refuses_an_address_that_is_no_good_with_a_code_and_trims_one_that_is() {
        for case in address_cases() {
            let mut s = Settings::default();
            let result = apply(&mut s, "search.webAddress", json!(case.text));
            let asked = case.text.trim();
            if web_address_fits(asked) {
                result.unwrap_or_else(|error| panic!("{:?}: {error}", case.text));
                assert_eq!(s.search.web_address, asked, "{:?}", case.text);
            } else {
                assert_eq!(result, Err("web-address".to_owned()), "{:?}: {}", case.text, case.why);
                assert_eq!(s, Settings::default(), "a refusal changes nothing");
            }
        }
        // Another setting is no business of the address, and one already held stays whatever is asked of the rest.
        let mut s = Settings::default();
        apply(&mut s, "search.webAddress", json!("https://example.com/?q=%s")).unwrap();
        apply(&mut s, "search.webEngine", json!("own")).unwrap();
        assert_eq!((s.search.web_engine, s.search.web_address.as_str()), (crate::model::WebEngine::Own, "https://example.com/?q=%s"));
        assert_eq!(apply(&mut s, "search.webAddress", json!("http://example.com/?q=%s")), Err(REFUSED_WEB_ADDRESS.to_owned()));
        assert_eq!(s.search.web_address, "https://example.com/?q=%s");
        // And it can be taken away again.
        apply(&mut s, "search.webAddress", json!("")).unwrap();
        assert_eq!(s.search.web_address, "");
    }

    #[test]
    fn an_address_that_is_no_good_is_none_when_a_file_holds_it_and_a_good_one_is_kept() {
        let path = scratch("web-address");
        for (held, kept) in [
            ("https://example.com/?q=%s", "https://example.com/?q=%s"),
            ("  https://example.com/?q=%s  ", "https://example.com/?q=%s"),
            ("http://example.com/?q=%s", ""),
            ("https://user@example.com/?q=%s", ""),
            ("nonsense", ""),
        ] {
            // Whole, and in part (a word of another version in it).
            for in_part in [false, true] {
                let mut tree = serde_json::to_value(OnDisk::new(Settings::default())).unwrap();
                tree["settings"]["search"]["webAddress"] = json!(held);
                if in_part {
                    tree["settings"]["search"]["webEngine"] = json!("altavista");
                }
                fs::write(&path, tree.to_string()).unwrap();
                assert_eq!(load(&path).search.web_address, kept, "{held:?}, in part: {in_part}");
            }
        }
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_name_with_two_dots_is_found_changed_and_read_like_any_other() {
        use crate::model::ItemPlace;
        let table_has = |name: &str| table().get(name).is_some();
        assert!(["files", "grid", "downloads", "bin", "today"].iter().all(|item| table_has(&format!("dock.items.{item}"))));
        let mut s = Settings::default();
        apply(&mut s, "dock.items.today", json!("start")).unwrap();
        assert_eq!(s.dock.items.today, ItemPlace::Start);
        assert_eq!(value_of(&s, "dock.items.today"), Some(json!("start")));
        assert_eq!(value_of(&s, "dock.items.files"), Some(json!("start")));
        assert_eq!(value_of(&s, "dock.items.nothing"), None);
        assert!(apply(&mut s, "dock.items.today", json!("middle")).is_err());
        assert_eq!(said("dock.items", json!("start")), "dock.items is a group of settings, not one setting");
        assert_eq!(said("dock.items.nothing", json!("start")), "no setting named dock.items.nothing");
        assert_eq!(said("dock.items.today.more", json!("start")), "no setting named dock.items.today.more");
        // The group is not a setting of the table; a name of it is.
        assert!(!table_has("dock.items") && !table_has("dock.items.") && !table_has("dock..items.today"));

        // Read name by name: one that does not fit loses only itself, and a group that is no group loses its five and nothing else.
        let path = scratch("two-dots");
        let mut tree = serde_json::to_value(OnDisk::new(s.clone())).unwrap();
        tree["settings"]["dock"]["size"] = json!(72);
        tree["settings"]["dock"]["items"]["files"] = json!("sideways");
        fs::write(&path, tree.to_string()).unwrap();
        let loaded = load(&path);
        assert_eq!((loaded.dock.size, loaded.dock.items.files, loaded.dock.items.today), (72, ItemPlace::Start, ItemPlace::Start));
        tree["settings"]["dock"]["items"] = json!(5);
        fs::write(&path, tree.to_string()).unwrap();
        let loaded = load(&path);
        assert_eq!((loaded.dock.size, loaded.dock.items), (72, Default::default()));
        // A file that has only some of the five: the others are the usual ones.
        tree["settings"]["dock"]["items"] = json!({ "bin": "off" });
        fs::write(&path, tree.to_string()).unwrap();
        let loaded = load(&path);
        assert_eq!((loaded.dock.items.bin, loaded.dock.items.today, loaded.dock.items.downloads), (ItemPlace::Off, ItemPlace::Off, ItemPlace::End));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    /// The names that 0.3.0 brought, which a file of 0.1.0 or of 0.2.0 does not have.
    fn second_round(name: &str) -> bool {
        const NEW_GROUPS: [&str; 1] = ["appGrid"];
        const NEW_NAMES: &[&str] = &[
            "bar.look", "bar.items", "bar.batteryPercent", "bar.spacing", "bar.clockForm", "bar.clockStacked", "bar.logo", "bar.logoOpens",
            "dock.shelf", "dock.edgeGap", "dock.roundness", "dock.spacing", "dock.magnifyReach", "dock.mark", "dock.markColor",
            "dock.items.files", "dock.items.grid", "dock.items.downloads", "dock.items.bin", "dock.items.today", "dock.severalWindows",
            "dock.middleClick", "dock.showDelay", "dock.hideDelay", "hub.today", "search.look", "search.size", "search.place", "search.rows",
            "search.windows", "search.pages", "search.actions", "search.answers", "search.web", "search.webAddress", "search.learn",
            "search.start", "wallpaper.hue", "wallpaper.change", "wallpaper.displays", "wallpaper.every", "wallpaper.shuffle", "wallpaper.fit",
        ];
        NEW_GROUPS.iter().any(|group| name.starts_with(&format!("{group}."))) || NEW_NAMES.contains(&name)
    }

    /// What a settings file of an earlier version holds: the file of `chosen` as this program writes it, without what that version did not
    /// have. `first` says whether it is one of 0.1.0, which also had no look, no hub, no wallpaper, no strength of the strips and no journal.
    fn file_of_before(chosen: &Settings, first: bool) -> Value {
        let mut tree = serde_json::to_value(OnDisk::new(chosen.clone())).unwrap();
        for entry in table().entries() {
            let first_round_only = ["appearance.", "hub.", "wallpaper."].iter().any(|group| entry.name.starts_with(group))
                || ["bar.glass", "dock.glass"].contains(&entry.name.as_str());
            if second_round(&entry.name) || first && first_round_only {
                let parts: Vec<&str> = entry.name.split('.').collect();
                let (leaf, group) = parts.split_last().unwrap();
                let mut node = &mut tree["settings"];
                for part in group {
                    node = &mut node[*part];
                }
                node.as_object_mut().unwrap().remove(*leaf);
            }
        }
        tree["settings"].as_object_mut().unwrap().remove("appGrid");
        if first {
            let settings = tree["settings"].as_object_mut().unwrap();
            for group in ["appearance", "hub", "wallpaper"] {
                settings.remove(group);
            }
            tree.as_object_mut().unwrap().remove("undo");
            tree["version"] = json!(1);
        }
        tree
    }

    #[test]
    fn a_settings_file_of_0_1_0_and_one_of_0_2_0_are_read_whole() {
        let (mut chosen, usual) = (Settings::default(), Settings::default());
        chosen.dock.size = 72;
        chosen.dock.position = crate::model::DockPosition::Left;
        chosen.bar.clock_seconds = true;
        chosen.search.web_engine = crate::model::WebEngine::Google;
        chosen.general.hide_taskbar = false;
        chosen.dock.pins = vec!["a".into(), "b".into()];
        chosen.grid = vec![GridItem::App("a".into())];
        let path = scratch("older-files");
        for first in [false, true] {
            let tree = file_of_before(&chosen, first);
            let text = tree.to_string();
            assert!(matches!(parse(&text), Text::Whole(_)), "a file of {} is read whole", if first { "0.1.0" } else { "0.2.0" });
            fs::write(&path, &text).unwrap();
            let loaded = load(&path);
            // What the file has, and the usual value of what it does not.
            let mut expected = chosen.clone();
            expected.app_grid = usual.app_grid.clone();
            expected.hub = usual.hub.clone();
            if first {
                expected.appearance = usual.appearance.clone();
                expected.wallpaper = usual.wallpaper.clone();
                expected.bar.glass = usual.bar.glass;
                expected.dock.glass = usual.dock.glass;
            }
            assert_eq!(loaded, expected, "first version: {first}");
            // And a save keeps the older file as it was.
            save(&path, &loaded).unwrap();
            let kept_as_v1 = fs::read_to_string(path.with_extension("json.v1")).is_ok();
            assert_eq!(kept_as_v1, first, "an older file is kept once, as it was; one of this version is not");
        }
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_second_rounds_numbers_are_kept_on_their_steps_and_inside_their_ranges() {
        let mut s = Settings::default();
        for (name, asked, kept) in [
            ("wallpaper.hue", json!(5), json!(10)),
            ("wallpaper.hue", json!(-5), json!(-10)),
            ("wallpaper.hue", json!(14), json!(10)),
            ("wallpaper.hue", json!(-14), json!(-10)),
            ("wallpaper.hue", json!(15), json!(20)),
            ("wallpaper.hue", json!(1000), json!(180)),
            ("wallpaper.hue", json!(-1000), json!(-180)),
            ("dock.spacing", json!(0.125), json!(0.25)),
            ("dock.spacing", json!(0.1), json!(0.0)),
            ("dock.spacing", json!(1.4), json!(1.5)),
            ("dock.spacing", json!(9), json!(3.0)),
            ("dock.spacing", json!(-1), json!(0.0)),
            ("dock.magnifyReach", json!(2.64), json!(2.6)),
            ("dock.magnifyReach", json!(2.66), json!(2.7)),
            ("dock.magnifyReach", json!(0), json!(1.0)),
            ("dock.magnifyReach", json!(9), json!(5.0)),
            ("appGrid.columns", json!(3), json!(4)),
            ("appGrid.columns", json!(0), json!(0)),
            ("appGrid.columns", json!(11), json!(10)),
            ("appGrid.rows", json!(1), json!(2)),
            ("appGrid.rows", json!(8), json!(7)),
            ("search.rows", json!(5), json!(6)),
            ("search.rows", json!(13), json!(12)),
            ("bar.spacing", json!(7), json!(8)),
            ("bar.spacing", json!(25), json!(24)),
            ("dock.edgeGap", json!(33), json!(32)),
            ("dock.roundness", json!(51), json!(50)),
            ("dock.showDelay", json!(2000), json!(1500)),
            ("dock.hideDelay", json!(50), json!(100)),
            ("dock.hideDelay", json!(9000), json!(5000)),
        ] {
            apply(&mut s, name, asked.clone()).unwrap();
            assert_eq!(value_of(&s, name).unwrap().as_f64(), kept.as_f64(), "{name} asked {asked}");
        }
        // The table says the same as the clamps do: its ends, and its steps.
        for entry in table().entries().iter().filter(|entry| matches!(entry.kind, Kind::Whole | Kind::Number)) {
            let (min, max) = (entry.min.unwrap(), entry.max.unwrap());
            for end in [min, max] {
                apply(&mut s, &entry.name, if entry.kind == Kind::Whole { json!(end as i64) } else { json!(end) }).unwrap();
                assert_eq!(value_of(&s, &entry.name).unwrap().as_f64(), Some(end), "{}", entry.name);
            }
        }
        // A number that is not one is the usual value after tidying.
        for (value, usual) in [(f64::NAN, 1.0), (f64::INFINITY, 1.0), (f64::NEG_INFINITY, 1.0)] {
            s.dock.spacing = value;
            s.dock.magnify_reach = value;
            sanitize(&mut s);
            assert_eq!((s.dock.spacing, s.dock.magnify_reach), (usual, 2.6));
        }
    }

    #[test]
    fn the_hidden_apps_of_the_grid_are_in_the_file_beside_the_settings_and_tidied() {
        let path = scratch("grid-hidden");
        let mut s = Settings::default();
        s.grid_hidden = vec!["a".into(), "b".into(), "a".into(), String::new(), "x".repeat(MAX_PIN_LEN + 1)];
        sanitize(&mut s);
        assert_eq!(s.grid_hidden, ["a", "b"]);
        save(&path, &s).unwrap();
        let text: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(text["gridHidden"], json!(["a", "b"]));
        assert!(text["settings"].get("gridHidden").is_none() && text["settings"].get("grid_hidden").is_none());
        assert_eq!(load(&path), s);
        // No name of a setting changes it, and a change of any setting leaves it alone.
        for path in ["gridHidden", "grid_hidden", "appGrid.hidden"] {
            assert!(apply(&mut s, path, json!([])).is_err(), "{path}");
        }
        apply(&mut s, "appGrid.size", json!("large")).unwrap();
        assert_eq!(s.grid_hidden, ["a", "b"]);
        // Read in part (a word that is not one): entry by entry, and what is no list is none.
        let mut tree = serde_json::to_value(OnDisk::new(s.clone())).unwrap();
        tree["settings"]["dock"]["position"] = json!("sideways");
        tree["gridHidden"] = json!(["a", 5, "c"]);
        fs::write(&path, tree.to_string()).unwrap();
        assert_eq!(load(&path).grid_hidden, ["a", "c"]);
        tree["gridHidden"] = json!("a");
        fs::write(&path, tree.to_string()).unwrap();
        assert!(load(&path).grid_hidden.is_empty());
        // Nothing is written for none.
        s.grid_hidden.clear();
        save(&path, &s).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("gridHidden"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn finding_files_is_a_switch_by_name_that_takes_a_truth_value_only() {
        let mut s = Settings::default();
        assert!(s.search.files);
        apply(&mut s, "search.files", json!(false)).unwrap();
        assert!(!s.search.files);
        apply(&mut s, "search.files", json!(true)).unwrap();
        assert!(s.search.files);
        assert!(apply(&mut s, "search.files", json!("off")).is_err());
        assert!(apply(&mut s, "search.files", json!(null)).is_err());
        assert!(s.search.files);
    }
}
