//! What is on each display now, and the calls that change it: setting a picture, putting back what was there, writing a copy of a picture
//! into Pictures, and showing a file in its folder.
//!
//! The four calls that act are the only ones of the program that do, and each is named in the dry-switch test of the commands
//! (`wallpaper_change::set_picture(` and so on), so that whoever calls them must have asked `dry::would` first. They take the desktop as a
//! [`Desktop`], which is Explorer's `IDesktopWallpaper` in the program ([`Explorer`]) and a desktop that exists only in memory in the
//! tests ([`Pretend`]): nothing here is proved by setting a real wallpaper.
//!
//! What Windows does with a picture that it is given (seen on this computer, 25 December): `SetWallpaper` comes back in a moment and
//! Windows works on, so a call is held to what Explorer says afterwards, asked again for some seconds; a PNG of exactly the display's pixels
//! stays a PNG in Windows' own copy; and the path that Explorer names for a display can be that of a file that is gone (a program that moves
//! pictures about deletes them), in which case the picture lives on in Windows' own copies only. So what was there is kept as a copy on
//! the disk, flushed, before anything is set; and whether a display shows WowOS's picture is told by its path or, when a program has put
//! up a copy of it moved by a few pixels, by its look.

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Storage::FileSystem::{MOVEFILE_COPY_ALLOWED, MoveFileExW};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::Win32::UI::Shell::{
    DESKTOP_SLIDESHOW_OPTIONS, DESKTOP_WALLPAPER_POSITION, DSO_SHUFFLEIMAGES, DWPOS_CENTER, DWPOS_FILL, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH,
    DWPOS_TILE, DesktopWallpaper, FOLDERID_Pictures, IDesktopWallpaper, KF_FLAG_DEFAULT, QUNS_BUSY, QUNS_PRESENTATION_MODE,
    QUNS_RUNNING_D3D_FULL_SCREEN, SHCreateShellItemArrayFromIDLists, SHGetKnownFolderPath, SHQueryUserNotificationState, SIGDN_FILESYSPATH,
};
use windows::core::HSTRING;

use crate::control::{self, ItemList};
use crate::geometry::PxRect;
use crate::imaging::{self, Image};
use crate::registry;
use crate::status;
use crate::util::{from_wide, take_pwstr};
use crate::wallpaper::Position;

/// The code word of an answer that Explorer did not give: the details are in the log.
pub const WINDOWS_SAID_NO: &str = "wallpaper:windows";
/// Windows did not show the file that it was given, though it took the call.
pub const NOT_TAKEN: &str = "wallpaper:not-taken";
/// A picture that was to be set, put back or copied is not there.
pub const GONE: &str = "wallpaper:gone";
/// No copy of what a display shows could be made, so nothing is changed.
pub const NO_COPY: &str = "wallpaper:no-copy";
/// The disk is full.
pub const DISK_FULL: &str = "wallpaper:disk-full";
/// The folder that a slideshow was to show has no picture in it that Windows would show: nothing is changed.
pub const NO_SLIDES: &str = "wallpaper:empty-folder";

/// How long after a call Explorer is asked again whether it shows the picture, and how often.
const READ_BACK: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(100);
/// How often Explorer is asked at least before an answer is believed that it may only give for a moment. Time alone does not say it: on a computer
/// that is very busy a thread may not run for seconds, and the time is over after the first answer or the second.
const ASKS: u32 = 5;
/// How long an empty answer is doubted: see [`named_surely`].
const DOUBT: Duration = Duration::from_secs(2);

/// The look of a picture is compared at this size, and two pictures that differ by less than `LOOK_LIMIT` of 255 on average are alike.
const LOOK_SIZE: (u32, u32) = (32, 20);
const LOOK_LIMIT: f64 = 8.0;

/// The most pictures a slideshow is read with, and the most notes of Windows that are looked at.
const MOST_ITEMS: u32 = 512;
const MOST_NOTES: u32 = 32;

/// What `GetLocalTime` fills in: a `SYSTEMTIME`. Declared here, with the call, because the part of the `windows` crate that holds them is not one of
/// the enabled ones.
#[repr(C)]
struct LocalTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millis: u16,
}

windows::core::link!("kernel32.dll" "system" fn GetLocalTime(time: *mut LocalTime));

/// The date on this computer's clock, in the person's own time zone, as one number that rises with the days: 26 December 2026 is 20261226. A
/// picture that is new every day changes when the person's day does, and not at the midnight of Greenwich.
pub fn today() -> u32 {
    let mut now = LocalTime { year: 0, month: 0, day_of_week: 0, day: 0, hour: 0, minute: 0, second: 0, millis: 0 };
    // SAFETY: a plain call that fills in the structure it is given.
    unsafe { GetLocalTime(&mut now) };
    u32::from(now.year) * 10_000 + u32::from(now.month) * 100 + u32::from(now.day)
}

// The desktop ------------------------------------------------------------------------------------------------------------------------------

/// A display as Explorer knows it: its id, which is a device path, and where it lies on the virtual screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub id: String,
    pub bounds: PxRect,
}

/// Windows' own slideshow of pictures: what is in it (folders or files), whether it is shuffled, and how many milliseconds a picture stays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slideshow {
    pub items: Vec<String>,
    pub shuffle: bool,
    pub every_ms: u32,
}

/// What the program asks of the desktop. Every answer that is an error is a code word (`wallpaper:...`) that a command may pass on.
pub trait Desktop {
    /// The displays that are attached, with their places.
    fn monitors(&self) -> Result<Vec<Monitor>, String>;
    /// The path that Explorer names for a display; empty when it has none (a plain colour). The file may be gone.
    fn named(&self, monitor: &str) -> Result<String, String>;
    fn set_named(&self, monitor: &str, file: &Path) -> Result<(), String>;
    /// How pictures lie. There is one for all displays: setting it changes the others too.
    fn position(&self) -> Result<Position, String>;
    fn set_position(&self, position: Position) -> Result<(), String>;
    /// The colour behind a picture, or instead of it.
    fn colour(&self) -> Result<(u8, u8, u8), String>;
    fn set_colour(&self, colour: (u8, u8, u8)) -> Result<(), String>;
    /// The slideshow, when the desktop is one.
    fn slideshow(&self) -> Result<Option<Slideshow>, String>;
    fn set_slideshow(&self, show: &Slideshow) -> Result<(), String>;
    /// Shows the plain colour and no picture.
    fn show_colour_only(&self) -> Result<(), String>;
    /// What kind of background Windows has: 0 a picture, 1 a colour, 2 a slideshow, 3 Windows Spotlight. None when it does not say.
    fn kind(&self) -> Option<u32>;
    /// Windows' own copy of what it shows on a display: where the picture lives on when the file that Explorer names is gone.
    fn own_copy(&self, monitor: &str, named: &str) -> Option<PathBuf>;
    /// The picture that Windows noted for the copy that all displays share. A program that puts up copies of its own on each display leaves that
    /// note as it was: it still names the file that the person chose.
    fn noted(&self) -> Option<PathBuf>;
    /// How long a change is waited for, after which it counts as not taken.
    fn patience(&self) -> Duration {
        READ_BACK
    }
}

fn failed(what: &str, error: &windows::core::Error) -> String {
    log::warn!("wallpaper: Windows would not {what}: {error}");
    WINDOWS_SAID_NO.to_owned()
}

fn position_of(position: Position) -> DESKTOP_WALLPAPER_POSITION {
    match position {
        Position::Center => DWPOS_CENTER,
        Position::Tile => DWPOS_TILE,
        Position::Stretch => DWPOS_STRETCH,
        Position::Fit => DWPOS_FIT,
        Position::Fill => DWPOS_FILL,
        Position::Span => DWPOS_SPAN,
    }
}

const POSITIONS: [(Position, &str); 6] = [
    (Position::Center, "center"),
    (Position::Tile, "tile"),
    (Position::Stretch, "stretch"),
    (Position::Fit, "fit"),
    (Position::Fill, "fill"),
    (Position::Span, "span"),
];

fn position_word(position: Position) -> &'static str {
    POSITIONS.iter().find(|(one, _)| *one == position).map_or("fill", |(_, word)| word)
}

fn position_from(word: &str) -> Position {
    POSITIONS.iter().find(|(_, name)| *name == word).map_or(Position::Fill, |(position, _)| *position)
}

/// Explorer's `IDesktopWallpaper`. Made on the thread that uses it, which has COM initialised, and never shared.
pub struct Explorer {
    desktop: IDesktopWallpaper,
}

impl Explorer {
    pub fn open() -> Result<Explorer, String> {
        // SAFETY: plain COM activation on a thread that has COM initialised.
        unsafe { CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL) }
            .map(|desktop| Explorer { desktop })
            .map_err(|error| failed("be reached", &error))
    }
}

/// The folder where Windows keeps its own copies of what it shows.
fn themes_folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes"))
}

impl Desktop for Explorer {
    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        // SAFETY: COM calls with valid arguments; the strings Windows allocates are freed by `take_pwstr`.
        unsafe {
            let count = self.desktop.GetMonitorDevicePathCount().map_err(|error| failed("list the displays", &error))?;
            let mut found = Vec::new();
            for index in 0..count {
                let Ok(id) = self.desktop.GetMonitorDevicePathAt(index) else { continue };
                let id = take_pwstr(id);
                // A display that is not attached now has a path and no place.
                if let Ok(rect) = self.desktop.GetMonitorRECT(&HSTRING::from(id.as_str())) {
                    found.push(Monitor { id, bounds: rect.into() });
                }
            }
            Ok(found)
        }
    }

    fn named(&self, monitor: &str) -> Result<String, String> {
        // SAFETY: as above.
        let path = unsafe { self.desktop.GetWallpaper(&HSTRING::from(monitor)) }.map_err(|error| failed("say what a display shows", &error))?;
        // SAFETY: the string is Windows' and ours to free.
        Ok(unsafe { take_pwstr(path) })
    }

    fn set_named(&self, monitor: &str, file: &Path) -> Result<(), String> {
        // SAFETY: both strings outlive the call.
        unsafe { self.desktop.SetWallpaper(&HSTRING::from(monitor), &HSTRING::from(file.as_os_str())) }.map_err(|error| failed("take a picture", &error))
    }

    fn position(&self) -> Result<Position, String> {
        // SAFETY: a plain COM call.
        unsafe { self.desktop.GetPosition() }.map(Position::from).map_err(|error| failed("say how pictures lie", &error))
    }

    fn set_position(&self, position: Position) -> Result<(), String> {
        // SAFETY: a plain COM call.
        unsafe { self.desktop.SetPosition(position_of(position)) }.map_err(|error| failed("change how pictures lie", &error))
    }

    fn colour(&self) -> Result<(u8, u8, u8), String> {
        // SAFETY: a plain COM call.
        let colour = unsafe { self.desktop.GetBackgroundColor() }.map_err(|error| failed("say the colour behind", &error))?.0;
        Ok(((colour & 0xff) as u8, ((colour >> 8) & 0xff) as u8, ((colour >> 16) & 0xff) as u8))
    }

    fn set_colour(&self, (red, green, blue): (u8, u8, u8)) -> Result<(), String> {
        let colour = COLORREF(u32::from(red) | u32::from(green) << 8 | u32::from(blue) << 16);
        // SAFETY: a plain COM call.
        unsafe { self.desktop.SetBackgroundColor(colour) }.map_err(|error| failed("change the colour behind", &error))
    }

    fn slideshow(&self) -> Result<Option<Slideshow>, String> {
        // SAFETY: COM calls on objects made here; the strings are freed by `take_pwstr`.
        unsafe {
            // A desktop that is not a slideshow has none, which Explorer says as an error.
            let Ok(items) = self.desktop.GetSlideshow() else { return Ok(None) };
            let count = items.GetCount().map_err(|error| failed("count a slideshow", &error))?;
            let mut paths = Vec::new();
            for index in 0..count.min(MOST_ITEMS) {
                let Ok(item) = items.GetItemAt(index) else { continue };
                if let Ok(path) = item.GetDisplayName(SIGDN_FILESYSPATH) {
                    paths.push(take_pwstr(path));
                }
            }
            // Windows answers with an empty list while the desktop shows a picture, which is no slideshow.
            if paths.is_empty() {
                return Ok(None);
            }
            let (mut options, mut every) = (DESKTOP_SLIDESHOW_OPTIONS(0), 0u32);
            self.desktop.GetSlideshowOptions(&mut options, &mut every).map_err(|error| failed("read the slideshow's options", &error))?;
            Ok(Some(Slideshow { items: paths, shuffle: options.0 & DSO_SHUFFLEIMAGES.0 != 0, every_ms: every }))
        }
    }

    fn set_slideshow(&self, show: &Slideshow) -> Result<(), String> {
        let lists: Vec<ItemList> = show.items.iter().filter_map(|path| ItemList::of(path).ok()).collect();
        if lists.is_empty() {
            return Err(GONE.to_owned());
        }
        let pointers: Vec<_> = lists.iter().map(ItemList::as_ptr).collect();
        let options = DESKTOP_SLIDESHOW_OPTIONS(if show.shuffle { DSO_SHUFFLEIMAGES.0 } else { 0 });
        // SAFETY: the lists live until the end of the function, past the calls that read them.
        unsafe {
            let items = SHCreateShellItemArrayFromIDLists(&pointers).map_err(|error| failed("make a slideshow", &error))?;
            self.desktop.SetSlideshow(&items).map_err(|error| failed("set a slideshow", &error))?;
            self.desktop.SetSlideshowOptions(options, show.every_ms).map_err(|error| failed("set a slideshow's options", &error))
        }
    }

    fn show_colour_only(&self) -> Result<(), String> {
        // SAFETY: a plain COM call.
        unsafe { self.desktop.Enable(false) }.map_err(|error| failed("show the colour alone", &error))
    }

    fn kind(&self) -> Option<u32> {
        registry::read_number(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers", "BackgroundType")
    }

    fn own_copy(&self, monitor: &str, named: &str) -> Option<PathBuf> {
        let folder = themes_folder()?;
        let count = registry::read_number(NOTES, "TranscodedImageCount").unwrap_or(0).min(MOST_NOTES);
        let mut notes = Vec::new();
        let names = (0..count).map(|n| (format!("TranscodedImageCache_{n:03}"), format!("Transcoded_{n:03}")));
        for (note, file) in names.chain([("TranscodedImageCache".to_owned(), "TranscodedWallpaper".to_owned())]) {
            let modified = fs::metadata(folder.join(&file)).and_then(|meta| meta.modified()).ok();
            notes.push(Candidate { file, note: registry::read_bytes(NOTES, &note).and_then(|bytes| parse_note(&bytes)), modified });
        }
        choose_copy(monitor, named, &notes).map(|file| folder.join(file))
    }

    fn noted(&self) -> Option<PathBuf> {
        parse_note(&registry::read_bytes(NOTES, "TranscodedImageCache")?)?.picture.map(PathBuf::from)
    }
}

// Windows' own copies ------------------------------------------------------------------------------------------------------------------------

const NOTES: &str = r"Control Panel\Desktop";

/// What one of Windows' notes about a copy says: which picture it was made of and for which display. The notes are not documented. As read on
/// this computer they have 800 bytes: a mark, the sizes and the time, 24 bytes in all, then the picture's path in a field of 260 characters and
/// the display's in one of 128. The copy that all displays share names no display.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Note {
    picture: Option<String>,
    display: Option<String>,
}

fn parse_note(note: &[u8]) -> Option<Note> {
    const MARK: [u8; 4] = [0x7a, 0xc3, 0x01, 0x00];
    const PICTURE: std::ops::Range<usize> = 24..24 + 260 * 2;
    if !note.starts_with(&MARK) {
        return None;
    }
    let text = |field: Option<&[u8]>| {
        let text = from_wide(&field?.chunks_exact(2).map(|unit| u16::from_le_bytes([unit[0], unit[1]])).collect::<Vec<_>>());
        (!text.is_empty()).then_some(text)
    };
    // The display is whatever text follows the picture, so that a longer or shorter field is read all the same.
    Some(Note { picture: text(note.get(PICTURE)), display: text(note.get(PICTURE.end..)) })
}

/// A file that holds a copy, what Windows noted about it, and when it was written.
struct Candidate {
    file: String,
    note: Option<Note>,
    modified: Option<SystemTime>,
}

/// The copy that Windows draws a display from: the one it noted for the picture that Explorer names, on that display before any other; else the
/// one it noted for that display, the newer if it noted two; else the copy that all displays share. The picture goes first because a copy for a
/// display stays behind, with an older picture, when a picture is set for all displays at once. A note whose file is not there counts for nothing.
fn choose_copy(monitor: &str, named: &str, notes: &[Candidate]) -> Option<String> {
    let there: Vec<&Candidate> = notes.iter().filter(|candidate| candidate.modified.is_some()).collect();
    let same = |found: &Option<String>, wanted: &str| found.as_ref().is_some_and(|found| found.eq_ignore_ascii_case(wanted));
    let newest = |fits: &dyn Fn(&Note) -> bool| {
        let fitting = there.iter().filter(|candidate| candidate.note.as_ref().is_some_and(fits));
        fitting.max_by_key(|candidate| candidate.modified).map(|candidate| candidate.file.clone())
    };
    newest(&|note| same(&note.picture, named) && same(&note.display, monitor))
        .or_else(|| newest(&|note| same(&note.picture, named)))
        .or_else(|| newest(&|note| same(&note.display, monitor)))
        .or_else(|| there.iter().find(|candidate| candidate.file == "TranscodedWallpaper").map(|candidate| candidate.file.clone()))
}

// Paths and looks ---------------------------------------------------------------------------------------------------------------------------

/// A path as it is compared: without the long-path prefix, with backslashes, in lower case.
fn plain(path: &str) -> String {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path).replace('/', "\\");
    path.trim_end_matches('\\').to_lowercase()
}

/// Whether two names are the same file: the same text, or two files that are found to be one.
pub fn same_path(a: &str, b: &str) -> bool {
    if plain(a) == plain(b) {
        return true;
    }
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

/// The name that a picture of WowOS's has: sixteen digits of its key and the kind of file. A name being written ends in `.new`.
pub fn is_our_name(name: &str) -> bool {
    let name = name.strip_suffix(".new").unwrap_or(name);
    let Some((stem, extension)) = name.rsplit_once('.') else { return false };
    stem.len() == 16 && stem.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) && matches!(extension, "png" | "jpg")
}

/// Whether `path` is a picture of WowOS's: named as they are and lying in `folder` itself.
pub fn is_in_our_folder(path: &str, folder: &Path) -> bool {
    let path = Path::new(path.strip_prefix(r"\\?\").unwrap_or(path));
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    is_our_name(&name) && path.parent().is_some_and(|parent| same_path(&parent.to_string_lossy(), &folder.to_string_lossy()))
}

/// Whether a file can be read now: it is there, and no other program holds it for itself.
fn readable(path: &Path) -> bool {
    path.is_file() && fs::File::open(path).is_ok()
}

fn look_of(path: &Path) -> Option<Image> {
    imaging::load_scaled(&path.to_string_lossy(), None, LOOK_SIZE.0, LOOK_SIZE.1).ok()
}

/// How far apart two small pictures of one size are, on average over every channel of every pixel, of 255.
fn mean_difference(a: &Image, b: &Image) -> f64 {
    let (mut total, mut count) = (0u64, 0u64);
    for (pixel_a, pixel_b) in a.bgra.chunks_exact(4).zip(b.bgra.chunks_exact(4)) {
        for channel in 0..3 {
            total += u64::from(pixel_a[channel].abs_diff(pixel_b[channel]));
            count += 1;
        }
    }
    if count == 0 { f64::MAX } else { total as f64 / count as f64 }
}

/// Whether two picture files look alike at 32 by 20 pixels, their mean difference under 8 of 255. That is how a copy that a program has moved
/// by a few pixels and saved again, with the loss of a JPEG, is still known for the picture it was made of. A file that cannot be read is not
/// alike to anything. Needs COM on the calling thread.
pub fn same_look(a: &Path, b: &Path) -> bool {
    match (look_of(a), look_of(b)) {
        (Some(a), Some(b)) => mean_difference(&a, &b) < LOOK_LIMIT,
        _ => false,
    }
}

/// What a display shows, as far as WowOS's own picture goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shows {
    /// Our picture: its path is one of ours.
    Ours,
    /// Another program's copy of our picture, moved a little and put up under a name of its own.
    Copy,
    /// Somebody else's picture.
    Other,
    /// No picture at all: a plain colour.
    Plain,
    /// The slideshow of the person's folder that WowOS set up (the record says so, and Windows names the same items): the picture that Explorer names
    /// is whichever of theirs is up this moment, and it is not WowOS's own.
    Show,
}

impl Shows {
    pub fn is_ours(self) -> bool {
        matches!(self, Shows::Ours | Shows::Copy | Shows::Show)
    }

    /// What the log says: the three that a person looking into it must tell apart.
    pub fn words(self) -> &'static str {
        match self {
            Shows::Ours => "ours",
            Shows::Copy => "another program's copy of ours",
            Shows::Other => "somebody else's",
            Shows::Plain => "no picture, a plain colour",
            Shows::Show => "ours, a slideshow of the person's folder",
        }
    }
}

/// Which of the four a display shows. `named` is what Explorer says for it; `folder` is where our pictures lie; `expected` is the file that
/// was put on this display last, with which a picture under another name is compared. The file that Explorer names may be gone or held by
/// another program, and then Windows' own copy of it is looked at. Needs COM.
pub fn shows(desktop: &dyn Desktop, monitor: &str, named: &str, folder: &Path, expected: Option<&Path>) -> Shows {
    if named.is_empty() {
        return Shows::Plain;
    }
    if is_in_our_folder(named, folder) {
        return Shows::Ours;
    }
    let Some(expected) = expected.filter(|file| file.is_file()) else { return Shows::Other };
    let seen = if readable(Path::new(named)) { Some(PathBuf::from(named)) } else { desktop.own_copy(monitor, named) };
    if seen.is_some_and(|seen| same_look(&seen, expected)) { Shows::Copy } else { Shows::Other }
}

/// The display of Explorer that is the display with these bounds: the one that has exactly them, or the one that holds most of them.
pub fn monitor_for<'a>(monitors: &'a [Monitor], bounds: PxRect) -> Option<&'a Monitor> {
    monitors.iter().find(|monitor| monitor.bounds == bounds).or_else(|| {
        let places: Vec<PxRect> = monitors.iter().map(|monitor| monitor.bounds).collect();
        crate::displays::holding(&places, bounds).map(|at| &monitors[at])
    })
}

// The record --------------------------------------------------------------------------------------------------------------------------------

/// The version of the record. A record of a later one is never read or written over: it stays as it is, and nothing is changed while it is there.
pub const RECORD_VERSION: u32 = 1;

/// The pictures put on the desktop before, to go back to: the words and numbers that make one again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    pub design: String,
    pub palette: String,
    pub seed: u32,
    pub hue: i32,
}

/// What one display showed before WowOS's picture came.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Was {
    pub monitor: String,
    pub bounds: PxRect,
    /// What Explorer named; empty for a plain colour. The file may be gone by then.
    pub named: String,
    /// Size and time (seconds since 1970) of the named file when it was seen: so that a file that has been written over since is known.
    pub size: u64,
    pub time: u64,
    /// The name of the copy that was made, in the folder of copies.
    pub copy: Option<String>,
}

/// Everything that is put back: how the desktop was before the first change.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    /// Seconds since 1970.
    pub made: u64,
    /// How pictures lay, and the colour behind them. Empty and None when Explorer did not say: what is not known is not put back.
    pub position: String,
    pub colour: Option<[u8; 3]>,
    pub kind: Option<u32>,
    pub slideshow: Option<Slideshow>,
    pub displays: Vec<Was>,
}

/// The file that was put on a display last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Put {
    pub monitor: String,
    pub file: String,
}

/// `wallpaper.json`: what was there before, what is ours now, and what was drawn lately. Never a path of a picture of the person's other
/// than the one that was on their desktop, and nothing is sent to a page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub wowos: String,
    pub version: u32,
    pub before: Option<Before>,
    pub ours: Vec<Put>,
    /// The names of the files put on a display lately, newest first: a picture that another virtual desktop may still show is not deleted.
    pub recent: Vec<String>,
    /// The pictures that were made, newest first, at most eight.
    pub last: Vec<Made>,
    /// The slideshow that WowOS set up from the person's folder, as it set it: what says that a slideshow that is on the desktop is ours, which
    /// the pictures it shows are not. Kept from before the first call that sets it, and gone when it is not up any more. A record without it (every
    /// one that was written before the folders) has none, and the version does not change for that.
    pub show: Option<Slideshow>,
}

/// How many pictures the record remembers having put up, and how many files it keeps.
pub const MOST_LAST: usize = 8;
pub const MOST_RECENT: usize = 8;

impl Default for Record {
    fn default() -> Self {
        Record { wowos: "wallpaper".to_owned(), version: RECORD_VERSION, before: None, ours: Vec::new(), recent: Vec::new(), last: Vec::new(), show: None }
    }
}

impl Record {
    /// The file that was put on this display last.
    pub fn file_of(&self, monitor: &str) -> Option<&str> {
        self.ours.iter().find(|one| one.monitor == monitor).map(|one| one.file.as_str())
    }

    /// Notes that this file was put on this display now.
    pub fn put(&mut self, monitor: &str, file: &str) {
        self.ours.retain(|one| one.monitor != monitor);
        self.ours.push(Put { monitor: monitor.to_owned(), file: file.to_owned() });
        self.recent.retain(|name| name != file);
        self.recent.insert(0, file.to_owned());
        self.recent.truncate(MOST_RECENT);
    }

    /// Notes that a picture was made: the same one twice in a row counts once.
    pub fn made(&mut self, made: Made) {
        if self.last.first() != Some(&made) {
            self.last.insert(0, made);
            self.last.truncate(MOST_LAST);
        }
    }
}

/// What reading the record found.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    /// There is no record: the file is not there.
    Nothing,
    Ours(Record),
    /// A record of a later version of WowOS: it is not read, not written over and not deleted.
    Newer,
    /// The file is there and could not be read now (another program holds it, or the disk says no): it is left as it is, and nothing is changed
    /// or tidied until it can be read. A record that is not there is `Nothing`, and no other failure is.
    Locked,
    /// The file was damaged and has been put aside, as `wallpaper.json.unreadable`: there is no record now. The copies of what was there before
    /// that lie in their folder were made for it and may be the only ones left: the next record leaves them there, and the tidying after it puts
    /// them among those that are kept (see [`tidy_copies`]).
    Damaged,
}

/// Reads the record. A file that is not there is no record; one that is there and cannot be read is not taken for none, so that a record that
/// is only held for a moment is not made anew over what may be a good one. One that is read and is damaged is put aside, whole, as
/// `wallpaper.json.unreadable` (and a number if that name is taken), so that the damage is not met again at every start.
pub fn load_record(path: &Path) -> Found {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Found::Nothing,
        Err(error) => {
            log::warn!("wallpaper: the record cannot be read now: {error}");
            return Found::Locked;
        }
    };
    let version = serde_json::from_slice::<serde_json::Value>(&text).ok().and_then(|value| value.get("version")?.as_u64());
    if version.is_some_and(|version| version > u64::from(RECORD_VERSION)) {
        return Found::Newer;
    }
    match serde_json::from_slice::<Record>(&text) {
        Ok(record) if version.is_some() => Found::Ours(record),
        _ => {
            let aside = (0..100)
                .map(|n| if n == 0 { "unreadable".to_owned() } else { format!("unreadable.{n}") })
                .map(|ending| path.with_extension(format!("json.{ending}")))
                .find(|aside| !aside.exists());
            log::warn!("wallpaper: the record cannot be read; it is put aside");
            // A file that cannot be put aside is left where it is, and is not written over by a record made anew.
            match aside {
                Some(aside) if fs::rename(path, &aside).is_ok() => Found::Damaged,
                _ => Found::Locked,
            }
        }
    }
}

/// The folder beside the folder of copies where those are kept that no record speaks of: `before (kept)`, `before (kept 2)` and so on.
fn kept_beside(copies: &Path, n: u32) -> PathBuf {
    let name = copies.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    copies.with_file_name(if n == 1 { format!("{name} (kept)") } else { format!("{name} (kept {n})") })
}

/// Writes the record so that it survives a power cut: beside, flushed, then renamed, so that there is never a moment without a whole one. The
/// record is WowOS's own file: a read-only mark on it, or on what an earlier write left beside it, does not stop it.
pub fn save_record(path: &Path, record: &Record) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let beside = path.with_extension("json.new");
    clear_the_way(&beside);
    {
        let mut file = fs::File::create(&beside)?;
        file.write_all(&serde_json::to_vec_pretty(record).map_err(std::io::Error::other)?)?;
        file.sync_all()?;
    }
    make_writable(path);
    fs::rename(&beside, path)
}

/// The code word for an error of the disk: its own for a full disk, else `otherwise`.
pub fn disk_code(error: &std::io::Error, otherwise: &str) -> String {
    // ERROR_HANDLE_DISK_FULL and ERROR_DISK_FULL.
    if matches!(error.raw_os_error(), Some(39 | 112)) || error.kind() == std::io::ErrorKind::StorageFull { DISK_FULL.to_owned() } else { otherwise.to_owned() }
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// The time now, in seconds since 1970.
pub fn now() -> u64 {
    seconds(SystemTime::now())
}

/// Takes the read-only mark off a file that has it, and does nothing for a file that is not there. A file that has the mark cannot be opened for
/// writing, written over or replaced by a rename, and `fs::copy` hands the mark of its source to the copy: so a copy of a picture that the person
/// keeps read-only could never be flushed. Only for files that are WowOS's own (its record, its copies, what lies beside them), never for the
/// person's.
fn make_writable(path: &Path) {
    // On Windows this is the one attribute, `FILE_ATTRIBUTE_READONLY`, and not a mode of permissions.
    if let Ok(meta) = fs::metadata(path) {
        let mut permissions = meta.permissions();
        if permissions.readonly() {
            permissions.set_readonly(false);
            let _ = fs::set_permissions(path, permissions);
        }
    }
}

/// Takes away a file of WowOS's own that is in the way, whatever mark it carries: what an earlier try left beside its place. It may be read-only
/// itself, and a file that is not there is no trouble.
fn clear_the_way(path: &Path) {
    make_writable(path);
    let _ = fs::remove_file(path);
}

/// A file copied beside its place, flushed to the disk and only then given its name. The copy is WowOS's own, so it does not carry the read-only
/// mark of what it was made from, and one that an earlier try left beside it, or one of the same name that is read-only, is not in its way.
fn copy_flushed(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut name = to.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(".new");
    let beside = to.with_file_name(name);
    clear_the_way(&beside);
    let done = fs::copy(from, &beside)
        .and_then(|_| {
            make_writable(&beside);
            fs::OpenOptions::new().write(true).open(&beside)?.sync_all()
        })
        .and_then(|()| {
            make_writable(to);
            fs::rename(&beside, to)
        });
    if done.is_err() {
        clear_the_way(&beside);
    }
    done
}

/// A name that no file in `folder` has: `<stem>.<ending>`, or with a number behind the stem. Two copies made in one second would else have one
/// name, and the second would be written over the first, which may be the only one left of its picture.
fn free_name(folder: &Path, stem: &str, ending: &str) -> String {
    let names = std::iter::once(format!("{stem}.{ending}")).chain((2..).map(|n| format!("{stem}-{n}.{ending}")));
    names.into_iter().find(|name| !folder.join(name).exists()).unwrap_or_default()
}

/// The ending of a picture's name. Windows' own copies have none: theirs is told by how the file begins, since the copy may be shown to the
/// person one day, or be put on the desktop from where it lies.
fn ending_of(file: &Path) -> String {
    if let Some(ending) = file.extension() {
        return ending.to_string_lossy().to_lowercase();
    }
    let mut begins = [0u8; 4];
    let read = fs::File::open(file).and_then(|mut file| file.read_exact(&mut begins));
    match begins {
        _ if read.is_err() => "img",
        [0xff, 0xd8, ..] => "jpg",
        [0x89, b'P', b'N', b'G'] => "png",
        [b'B', b'M', ..] => "bmp",
        _ => "img",
    }
    .to_owned()
}

/// What Explorer names for a display, asked again for a moment while the answer is empty and Windows does not say that the background is a plain
/// colour. A plain colour has no picture, but Explorer may also say nothing for a moment while it changes pictures or starts anew, and one odd
/// answer would make a plain colour of the person's picture: the way back would be let go for it.
pub fn named_surely(desktop: &dyn Desktop, monitor: &str) -> Result<String, String> {
    let until = Instant::now() + desktop.patience().min(DOUBT);
    let mut asked = 0;
    loop {
        let named = desktop.named(monitor)?;
        asked += 1;
        if !named.is_empty() || desktop.kind() == Some(1) || (asked >= ASKS && Instant::now() >= until) {
            return Ok(named);
        }
        std::thread::sleep(POLL);
    }
}

/// The full picture of one of the moving copies that a program which protects OLED screens puts up (`Shift-<display>-<number>.jpg`): the file
/// that the person chose, which Windows still notes (`noted`), or else the picture that the program made its copies from and keeps beside them, as
/// `Origin-<display>.jpg`. Either counts only when it is there and looks like what is shown, so that nothing is taken from a name alone. `seen` is
/// a file that shows what the display shows now.
fn full_picture_of(named: &Path, seen: &Path, noted: Option<PathBuf>) -> Option<PathBuf> {
    let display = moving_copy_for(named)?;
    let folder = named.parent()?;
    let beside = ["jpg", "jpeg", "png", "bmp"].iter().map(|ending| folder.join(format!("Origin-{display}.{ending}")));
    let own = noted.filter(|noted| moving_copy_for(noted).is_none());
    own.into_iter().chain(beside).find(|full| readable(full) && same_look(full, seen))
}

/// The display in the name of a moving copy; None for any other name.
fn moving_copy_for(file: &Path) -> Option<String> {
    let stem = file.file_stem()?.to_string_lossy().into_owned();
    let (display, number) = stem.strip_prefix("Shift-")?.rsplit_once('-')?;
    (!number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())).then(|| display.to_owned())
}

/// Whether a picture file is a copy of one of ours that lie in `folder`: it looks like one of them. For the full picture that a program which
/// moves the wallpaper keeps beside its moving copies, which after a picture of ours has been put up is a copy of ours, and not the person's.
fn is_a_copy_of_ours(file: &Path, folder: &Path) -> bool {
    let Some(look) = look_of(file) else { return false };
    let Ok(entries) = fs::read_dir(folder) else { return false };
    let ours = entries.filter_map(Result::ok).filter(|entry| is_our_name(&entry.file_name().to_string_lossy()) && entry.metadata().is_ok_and(|meta| meta.is_file()));
    ours.take(MOST_RECENT * 4).any(|entry| look_of(&entry.path()).is_some_and(|ours| mean_difference(&look, &ours) < LOOK_LIMIT))
}

/// Takes what the displays in `wanted` show, to put back later: for each, the file that Explorer names or, when that is gone or cannot be
/// read, Windows' own copy of it, copied into `copies` and flushed. No copy, no record: an error here means nothing is to be changed.
/// A display with no picture is a plain colour and has no copy. A moving copy of a picture is not recorded when the full one is to be had: see
/// [`full_picture_of`]. And it is not recorded at all when that full picture is a copy of one of ours in `ours` (the folder of our pictures):
/// the program that moves the wallpaper puts one of ours there once ours has been up, and a picture of ours is never made the picture to put
/// back. Needs COM.
pub fn remember(desktop: &dyn Desktop, wanted: &[Monitor], copies: &Path, ours: &Path, at: u64) -> Result<Before, String> {
    fs::create_dir_all(copies).map_err(|error| disk_code(&error, NO_COPY))?;
    let kind = desktop.kind();
    let slideshow = if kind == Some(2) { desktop.slideshow().ok().flatten() } else { None };
    let mut before = Before {
        made: at,
        position: desktop.position().map(|position| position_word(position).to_owned()).unwrap_or_default(),
        colour: desktop.colour().map(|(red, green, blue)| [red, green, blue]).ok(),
        kind,
        slideshow,
        displays: Vec::new(),
    };
    for (index, monitor) in wanted.iter().enumerate() {
        let named = named_surely(desktop, &monitor.id)?;
        let mut was = Was { monitor: monitor.id.clone(), bounds: monitor.bounds, named: named.clone(), ..Was::default() };
        if !named.is_empty() {
            let shown = PathBuf::from(&named);
            let seen = if readable(&shown) { Some(shown.clone()) } else { desktop.own_copy(&monitor.id, &named) };
            let full = seen.as_deref().and_then(|seen| full_picture_of(&shown, seen, desktop.noted()));
            if let Some(full) = &full {
                if is_a_copy_of_ours(full, ours) {
                    log::info!("wallpaper: display {index} shows a moving copy of a picture of ours; there is nothing of the person's to keep");
                    continue;
                }
                log::info!("wallpaper: display {index} shows a moving copy; the full picture is what is kept");
                was.named = full.to_string_lossy().into_owned();
            } else if moving_copy_for(&shown).is_some() && seen.as_deref().is_some_and(|seen| is_a_copy_of_ours(seen, ours)) {
                log::info!("wallpaper: display {index} shows a moving copy of a picture of ours, without the full one; there is nothing of the person's to keep");
                continue;
            }
            let original = full.as_deref().unwrap_or(&shown);
            if let Ok(meta) = fs::metadata(original) {
                was.size = meta.len();
                was.time = meta.modified().map_or(0, seconds);
            }
            // The file itself if it can be read, else what Windows keeps of it. A file that is there and opens can still fail to be read, as one
            // does that lies in the cloud only: Windows' own copy is asked for once more then.
            let take = |from: &Path| {
                let name = free_name(copies, &format!("{at:x}-{index}"), &ending_of(from));
                let copied = from.is_file().then(|| copy_flushed(from, &copies.join(&name)).map(|()| name))?;
                copied.map_err(|error| log::warn!("wallpaper: a copy failed: {error}")).ok()
            };
            let copied = take(original).or_else(|| take(seen.as_deref()?)).or_else(|| take(&desktop.own_copy(&monitor.id, &named)?));
            let Some(name) = copied else {
                log::warn!("wallpaper: no copy of what display {index} shows could be made");
                return Err(NO_COPY.to_owned());
            };
            was.copy = Some(name);
        }
        before.displays.push(was);
    }
    Ok(before)
}

// A slideshow of the person's folder -------------------------------------------------------------------------------------------------------

/// Whether two lists name the same items, in the same order.
fn same_items(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_path(a, b))
}

/// Whether the slideshow that is on the desktop now is the one that WowOS set, by the items that Windows names: the record holds them since before the
/// call that set it. What the person has done to the slideshow in Windows since (how often, shuffled) does not make it theirs; another folder does. A
/// background that Windows says is a picture, a colour or Spotlight is no slideshow, whatever it keeps of the last one.
pub fn show_is_ours(desktop: &dyn Desktop, record: &Record) -> bool {
    let Some(ours) = &record.show else { return false };
    matches!(desktop.kind(), Some(2) | None) && desktop.slideshow().ok().flatten().is_some_and(|now| same_items(&now.items, &ours.items))
}

/// The endings of the pictures that Windows' slideshow shows.
const SHOWN_ENDINGS: [&str; 12] = ["jpg", "jpeg", "jpe", "jfif", "png", "bmp", "dib", "gif", "tif", "tiff", "webp", "wdp"];

/// How far a folder is looked through when it is asked for a picture, so that a folder of a million files does not hold the worker up. Only what
/// could lead to a picture counts towards the first two limits: at most `MOST_FOLDERS` folders inside it are gone into, at most `MOST_DEPTH`
/// deep (a picture that is found ends the looking at once, so a file that could be shown never adds up). A camera folder with ten thousand raw
/// files and sidecars before its first JPEG is no worse than one with the JPEG first. `MOST_LOOKED` entries of any kind are the last limit.
const MOST_FOLDERS: usize = 4000;
const MOST_DEPTH: usize = 3;
const MOST_LOOKED: usize = 50_000;

/// Whether `folder` holds a picture that a slideshow shows, in it or in a folder inside it. When the looking is cut short, at `MOST_FOLDERS` folders
/// (an archive with one for each day of eleven years) or at `MOST_LOOKED` entries, the answer is yes: Windows then shows what there is, and a
/// refusal "no picture" would be untrue more often than not for a folder that big.
pub fn has_pictures(folder: &Path) -> bool {
    has_pictures_within(folder, MOST_FOLDERS, MOST_LOOKED)
}

/// `has_pictures` with its two limits that a test can set small.
fn has_pictures_within(folder: &Path, most_folders: usize, most_looked: usize) -> bool {
    let mut folders = vec![(folder.to_path_buf(), 0usize)];
    let (mut gone_into, mut looked) = (0, 0);
    while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else { continue };
        for entry in entries.filter_map(Result::ok) {
            looked += 1;
            if looked > most_looked {
                return true;
            }
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            let ending = path.extension().map(|ending| ending.to_string_lossy().to_lowercase()).unwrap_or_default();
            if kind.is_file() && SHOWN_ENDINGS.contains(&ending.as_str()) {
                return true;
            }
            // A link to a folder is not followed: it may lead back to where it began.
            if kind.is_dir() && depth < MOST_DEPTH {
                gone_into += 1;
                if gone_into > most_folders {
                    return true;
                }
                folders.push((path, depth + 1));
            }
        }
    }
    false
}

// What acts ---------------------------------------------------------------------------------------------------------------------------------

/// Asks Explorer again, for some seconds, until it names `file` for the display.
fn taken(desktop: &dyn Desktop, monitor: &str, file: &Path) -> bool {
    let until = Instant::now() + desktop.patience();
    let mut asked = 0;
    loop {
        if desktop.named(monitor).is_ok_and(|named| same_path(&named, &file.to_string_lossy())) {
            return true;
        }
        asked += 1;
        if asked >= ASKS && Instant::now() >= until {
            return false;
        }
        std::thread::sleep(POLL);
    }
}

/// Makes the display of Explorer's `monitor` show `file`, laid out as `position` says, and waits until Explorer says that it does. The file
/// stays where it is: Windows takes its own copy. Needs COM. The caller has asked `dry::would`.
pub fn set_picture(desktop: &dyn Desktop, monitor: &str, file: &Path, position: Position) -> Result<(), String> {
    if !file.is_file() {
        return Err(GONE.to_owned());
    }
    // The position is one for all displays: it is set only when it is not that already, and goes back to what it was when the picture is not
    // taken, or the person's own would lie another way than they had it.
    let was = desktop.position().ok().filter(|was| *was != position);
    if desktop.position().ok() != Some(position) {
        desktop.set_position(position)?;
    }
    let done = desktop.set_named(monitor, file).and_then(|()| if taken(desktop, monitor, file) { Ok(()) } else { Err(NOT_TAKEN.to_owned()) });
    if let (Err(_), Some(was)) = (&done, was) {
        let _ = desktop.set_position(was);
    }
    done
}

/// Asks Explorer again, for some seconds, until the slideshow on the desktop is the one that was set.
fn show_taken(desktop: &dyn Desktop, show: &Slideshow) -> bool {
    let until = Instant::now() + desktop.patience();
    let mut asked = 0;
    loop {
        if desktop.slideshow().ok().flatten().is_some_and(|now| same_items(&now.items, &show.items)) {
            return true;
        }
        asked += 1;
        if asked >= ASKS && Instant::now() >= until {
            return false;
        }
        std::thread::sleep(POLL);
    }
}

/// Makes every display show the slideshow `show` of the person's folders, laid out as `position` says, and waits until Explorer says that the
/// desktop is that slideshow. A slideshow is one for all displays: that is how Windows has it. The pictures stay where they are and are only read.
/// Nothing is changed when a folder is gone (`wallpaper:gone`) or has no picture that Windows would show (`wallpaper:empty-folder`). Needs COM. The
/// caller has asked `dry::would`, and has noted `show` in the record before this call, which is what lets a later look tell the slideshow from the
/// person's own.
pub fn set_folder_show(desktop: &dyn Desktop, show: &Slideshow, position: Position) -> Result<(), String> {
    if show.items.is_empty() || !show.items.iter().all(|folder| Path::new(folder).is_dir()) {
        return Err(GONE.to_owned());
    }
    if !show.items.iter().any(|folder| has_pictures(Path::new(folder))) {
        return Err(NO_SLIDES.to_owned());
    }
    // As for a picture: how they lie is one for all, and goes back to what it was when the slideshow is not taken.
    let was = desktop.position().ok().filter(|was| *was != position);
    if desktop.position().ok() != Some(position) {
        desktop.set_position(position)?;
    }
    let done = desktop.set_slideshow(show).and_then(|()| if show_taken(desktop, show) { Ok(()) } else { Err(NOT_TAKEN.to_owned()) });
    if let (Err(_), Some(was)) = (&done, was) {
        let _ = desktop.set_position(was);
    }
    done
}

/// What a putting back did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Back {
    /// The displays that show again what they showed, or the slideshow, or the plain colour.
    pub restored: Vec<String>,
    /// The displays whose picture could not be found or was not taken: what the record holds for them is still needed.
    pub failed: Vec<String>,
    /// The background had been Windows Spotlight. The picture it showed is back, but Spotlight itself can only be switched on again in
    /// Windows Settings.
    pub spotlight: bool,
}

/// Whether the picture that a display showed still lies where it lay, as it was when it was seen.
fn is_there_unchanged(was: &Was) -> bool {
    let same = |meta: fs::Metadata| was.size != 0 && meta.len() == was.size && meta.modified().map_or(0, seconds) == was.time;
    fs::metadata(&was.named).is_ok_and(same) && readable(Path::new(&was.named))
}

/// The file to put back for one display: the original if it is there and is the one that was seen, else the copy, else the original even
/// if it has changed.
fn source_of(was: &Was, copies: &Path) -> Option<PathBuf> {
    let original = Path::new(&was.named);
    let copy = was.copy.as_ref().map(|name| copies.join(name)).filter(|copy| copy.is_file());
    if is_there_unchanged(was) {
        Some(original.to_path_buf())
    } else {
        copy.or_else(|| original.is_file().then(|| original.to_path_buf()))
    }
}

/// What the name of a picture of one plain colour begins with, in the folder of copies: see [`plain_picture`].
const PLAIN_NAME: &str = "plain-";

/// Whether a file in the folder of copies is a picture of one plain colour, which is nobody's.
pub fn is_plain_picture(copy: &Path) -> bool {
    copy.file_name().is_some_and(|name| name.to_string_lossy().starts_with(PLAIN_NAME))
}

/// Writes a small picture of one colour into the folder of copies, and answers where. For a display that had a plain colour, while another one shows
/// a picture: Windows can only leave out the pictures of all displays at once.
fn plain_picture(copies: &Path, [red, green, blue]: [u8; 3]) -> std::io::Result<PathBuf> {
    const SIDE: u32 = 64;
    let bytes = SIDE * SIDE * 3;
    let mut picture = Vec::with_capacity(54 + bytes as usize);
    picture.extend_from_slice(b"BM");
    // The whole size, nothing, where the pixels begin; then the size of the next part, width, height, one plane of 24 bits, not packed, the pixels'
    // size, and four numbers that may be nothing.
    for number in [54 + bytes, 0, 54, 40, SIDE, SIDE, 1 | (24 << 16), 0, bytes, 0, 0, 0, 0] {
        picture.extend_from_slice(&number.to_le_bytes());
    }
    // A row is a multiple of four bytes long, as it has to be.
    picture.extend([blue, green, red].iter().cycle().take(bytes as usize));
    fs::create_dir_all(copies)?;
    let path = copies.join(format!("{PLAIN_NAME}{red:02x}{green:02x}{blue:02x}.bmp"));
    let mut file = fs::File::create(&path)?;
    file.write_all(&picture)?;
    file.sync_all()?;
    Ok(path)
}

/// Makes the displays in `plain` the plain colour that they were. With no picture on any other display the pictures are left out altogether, as
/// it was. That is one switch for all displays: where another one shows a picture, these get a picture of the colour.
fn put_back_colour(desktop: &dyn Desktop, plain: &[&Was], colour: Option<[u8; 3]>, copies: &Path, back: &mut Back) {
    let is_plain = |monitor: &Monitor| plain.iter().any(|was| was.monitor == monitor.id) || desktop.named(&monitor.id).is_ok_and(|named| named.is_empty());
    if desktop.monitors().is_ok_and(|all| all.iter().all(is_plain)) {
        let monitors = plain.iter().map(|was| was.monitor.clone());
        if desktop.show_colour_only().is_ok() { back.restored.extend(monitors) } else { back.failed.extend(monitors) }
        return;
    }
    let colour = colour.or_else(|| desktop.colour().ok().map(|(red, green, blue)| [red, green, blue])).unwrap_or_default();
    let picture = plain_picture(copies, colour).map_err(|error| log::warn!("wallpaper: no picture of the plain colour could be made: {error}")).ok();
    for was in plain {
        let set = picture.as_ref().is_some_and(|file| desktop.set_named(&was.monitor, file).is_ok() && taken(desktop, &was.monitor, file));
        if set { back.restored.push(was.monitor.clone()) } else { back.failed.push(was.monitor.clone()) }
    }
}

/// Makes the desktop what `before` says it was, for the displays that it lists: their pictures or the slideshow or the plain colour, how
/// pictures lie and the colour behind. `copies` is the folder of copies. A display whose picture is not to be found counts as failed.
/// Needs COM. The caller has asked `dry::would`, and has left out of `before` every display that does not show WowOS's picture.
pub fn put_back(desktop: &dyn Desktop, before: &Before, copies: &Path) -> Result<Back, String> {
    let mut back = Back { spotlight: before.kind == Some(3), ..Back::default() };
    let all = || before.displays.iter().map(|was| was.monitor.clone());
    if !before.position.is_empty() && desktop.set_position(position_from(&before.position)).is_err() {
        log::warn!("wallpaper: the position could not be put back");
    }
    if before.colour.is_some_and(|[red, green, blue]| desktop.set_colour((red, green, blue)).is_err()) {
        log::warn!("wallpaper: the colour could not be put back");
    }
    if let Some(show) = &before.slideshow {
        if desktop.set_slideshow(show).is_ok() {
            back.restored = all().collect();
            return Ok(back);
        }
        log::warn!("wallpaper: the slideshow could not be put back; the picture it showed is");
    }
    let plain: Vec<&Was> = before.displays.iter().filter(|was| was.named.is_empty()).collect();
    for was in before.displays.iter().filter(|was| !was.named.is_empty()) {
        match source_of(was, copies) {
            Some(file) if desktop.set_named(&was.monitor, &file).is_ok() && taken(desktop, &was.monitor, &file) => back.restored.push(was.monitor.clone()),
            other => {
                log::warn!("wallpaper: a display's picture could not be put back ({})", if other.is_none() { "it is gone" } else { "Windows did not take it" });
                back.failed.push(was.monitor.clone());
            }
        }
    }
    if !plain.is_empty() {
        put_back_colour(desktop, &plain, before.colour, copies, &mut back);
    }
    Ok(back)
}

/// Moves a finished picture, which was written in a folder of ours, into `folder` as `name`, and answers the path it has now. A file that
/// is there is never written over: the picture gets `name (2)` and so on. Across drives it is copied and then taken away. The caller has
/// asked `dry::would`.
pub fn save_copy(finished: &Path, folder: &Path, name: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(folder).map_err(|error| disk_code(&error, "wallpaper:save-failed"))?;
    let (stem, extension) = name.rsplit_once('.').map_or((name, ""), |(stem, extension)| (stem, extension));
    for number in 1..=99 {
        let candidate = match (number, extension.is_empty()) {
            (1, _) => name.to_owned(),
            (_, true) => format!("{stem} ({number})"),
            (_, false) => format!("{stem} ({number}).{extension}"),
        };
        let target = folder.join(candidate);
        if target.exists() {
            continue;
        }
        // Without the flag that replaces, which is why this is not `fs::rename`.
        // SAFETY: both paths are valid for the call.
        let moved = unsafe { MoveFileExW(&HSTRING::from(finished.as_os_str()), &HSTRING::from(target.as_os_str()), MOVEFILE_COPY_ALLOWED) };
        match moved {
            Ok(()) => return Ok(target),
            // Another file took the name since it was looked at: the next name.
            Err(_) if target.exists() => continue,
            Err(error) => {
                let io = std::io::Error::from_raw_os_error(error.code().0 & 0xffff);
                return Err(disk_code(&io, "wallpaper:save-failed"));
            }
        }
    }
    Err("wallpaper:save-failed".to_owned())
}

/// Shows `file` in File Explorer, in the folder that holds it, with the file selected. Needs COM, and a thread that nobody waits for: the
/// shell may take as long as a server that has gone away. The caller has asked `dry::would`.
pub fn show_in_folder(file: &Path) -> Result<(), String> {
    control::reveal(&file.to_string_lossy()).map_err(|code| format!("wallpaper:show:{code}"))
}

// Small things Windows is asked -------------------------------------------------------------------------------------------------------------

/// The person's Pictures folder.
pub fn pictures_folder() -> Option<PathBuf> {
    // SAFETY: a plain call; the string it gives is Windows' and is freed by `take_pwstr`.
    let path = unsafe { SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: as above.
    let path = unsafe { take_pwstr(path) };
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Whether a program fills the display (a game, a full-screen video or a presentation), which is no time to draw a wallpaper.
pub fn screen_is_busy() -> bool {
    // SAFETY: a plain call.
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| state == QUNS_BUSY || state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE)
}

/// Whether Windows' energy saver is on.
pub fn energy_saver_is_on() -> bool {
    status::battery().saver
}

/// Lowers the priority of the calling thread, for drawing that must not slow down what the person is doing.
pub fn lower_priority() {
    // SAFETY: the pseudo handle of this thread.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
}

/// Takes away the pictures of ours in `folder` that are not in `keep`, and the ones that were half written. Only files named as ours are, only in
/// this folder and not in the folders inside it, and a file that cannot be deleted (one that is in use) is left. Answers how many pictures
/// of ours are left and how many bytes they take.
pub fn tidy(folder: &Path, keep: &HashSet<String>) -> (usize, u64) {
    let (mut left, mut bytes) = (0usize, 0u64);
    let Ok(entries) = fs::read_dir(folder) else { return (0, 0) };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() || !is_our_name(&name) {
            continue;
        }
        if keep.contains(&name) || fs::remove_file(entry.path()).is_err() {
            left += 1;
            bytes += meta.len();
        }
    }
    (left, bytes)
}

/// Takes away the copies of what was there before that no record needs and no display shows. `known` is what a record said until now: a copy is
/// deleted only when the picture that it was made of still lies where it lay, unchanged. Any other may be the only one left of a picture of the
/// person's (its record may be lost or damaged), and goes into the folder of the copies that are kept, `before (kept)`, once, however often the same
/// picture comes. One that a display shows stays where it is until it does not.
pub fn tidy_copies(copies: &Path, keep: &HashSet<String>, shown: &[String], known: &[Was]) {
    let Ok(entries) = fs::read_dir(copies) else { return };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let wanted = keep.contains(&name) || shown.iter().any(|shown| same_path(shown, &path.to_string_lossy()));
        if wanted || !entry.metadata().is_ok_and(|meta| meta.is_file()) {
            continue;
        }
        // A copy that was not finished, and a picture of a plain colour, are nobody's.
        let worthless = name.ends_with(".new") || is_plain_picture(&path);
        if worthless || known.iter().any(|was| was.copy.as_deref() == Some(name.as_str()) && is_there_unchanged(was)) {
            let _ = fs::remove_file(path);
        } else if let Err(error) = keep_apart(&path) {
            log::warn!("wallpaper: a copy that nothing needs now stays where it is: {error}");
        }
    }
}

/// The copies that may be the only ones left of a picture of the person's: all that lie in the folder of copies and in those that were kept apart,
/// but for one whose original still lies where it lay, unchanged. `known` is what the record says.
pub fn copies_left(copies: &Path, known: &[Was]) -> Vec<PathBuf> {
    let folders = std::iter::once(copies.to_path_buf()).chain((1..100).map(|n| kept_beside(copies, n)));
    let files = folders.filter_map(|folder| fs::read_dir(folder).ok()).flatten().filter_map(Result::ok).filter(|entry| entry.metadata().is_ok_and(|meta| meta.is_file()));
    let mut left: Vec<PathBuf> = files.map(|entry| entry.path()).filter(|path| path.extension().is_none_or(|ending| ending != "new")).collect();
    left.retain(|path| {
        let mut of_this = known.iter().filter(|was| was.copy.as_ref().is_some_and(|name| copies.join(name) == *path));
        !of_this.any(is_there_unchanged)
    });
    left.sort();
    left
}

/// Moves one copy into the folder of the copies that are kept, unless that holds the same picture already: then the copy goes.
fn keep_apart(copy: &Path) -> std::io::Result<()> {
    let folder = copy.parent().map(|copies| kept_beside(copies, 1)).ok_or(std::io::ErrorKind::NotFound)?;
    fs::create_dir_all(&folder)?;
    let bytes = fs::read(copy)?;
    let size = bytes.len() as u64;
    let mut kept = fs::read_dir(&folder)?.filter_map(Result::ok);
    if kept.any(|kept| kept.metadata().is_ok_and(|meta| meta.is_file() && meta.len() == size) && fs::read(kept.path()).is_ok_and(|other| other == bytes)) {
        return fs::remove_file(copy);
    }
    let stem = copy.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    fs::rename(copy, folder.join(free_name(&folder, &stem, &ending_of(copy))))
}

// A desktop that exists only in memory ------------------------------------------------------------------------------------------------------

/// What a pretend desktop is, and what has been done to it.
pub struct Stage {
    pub monitors: Vec<Monitor>,
    pub named: Vec<(String, String)>,
    pub position: Position,
    pub colour: (u8, u8, u8),
    pub kind: Option<u32>,
    pub slideshow: Option<Slideshow>,
    /// The copy that Windows would keep for a display.
    pub copies: Vec<(String, PathBuf)>,
    /// See [`Desktop::noted`].
    pub noted: Option<PathBuf>,
    /// Every call that changed something, in words: `set <monitor> <file name>`, `position`, `colour`, `slideshow`, `colour only`.
    pub done: Vec<String>,
    /// After a picture is set, this many questions about the display are answered with the old one: Windows works on after the call.
    pub lag: u32,
    pub lagging: Vec<(String, String, u32)>,
    /// What the next call to set a picture does: nothing at all, or an error.
    pub refuse_set: bool,
    pub ignore_set: bool,
    /// A call to set a slideshow comes back well and changes nothing: Windows did not take it.
    pub ignore_show: bool,
    /// How many questions about what a display shows have been asked.
    pub asked: u32,
    /// The next this many lists of the displays come back empty, as they do while Explorer starts anew or before it is ready at sign-in.
    pub unlisted: u32,
    /// So many come back empty after each picture that is set.
    pub unlisted_after_set: u32,
    /// Whether Explorer has hung: a call that comes in sleeps this long.
    pub hang: Option<Duration>,
    pub patience: Duration,
    /// Called, with the display and the file, just before a picture is set: a test looks at what stands on the disk at that moment.
    pub on_set: Option<Arc<dyn Fn(&str, &Path) + Send + Sync>>,
}

/// A desktop that exists only in memory, for the tests of what uses [`Desktop`], here and in the program. Clones share one stage.
#[derive(Clone)]
pub struct Pretend {
    pub stage: Arc<Mutex<Stage>>,
}

impl Pretend {
    /// A desktop with these displays, each showing nothing and having no picture of its own.
    pub fn new(monitors: &[(&str, PxRect)]) -> Pretend {
        let monitors: Vec<Monitor> = monitors.iter().map(|(id, bounds)| Monitor { id: (*id).to_owned(), bounds: *bounds }).collect();
        let named = monitors.iter().map(|monitor| (monitor.id.clone(), String::new())).collect();
        Pretend {
            stage: Arc::new(Mutex::new(Stage {
                monitors,
                named,
                position: Position::Fill,
                colour: (0, 0, 0),
                kind: Some(0),
                slideshow: None,
                copies: Vec::new(),
                noted: None,
                done: Vec::new(),
                lag: 0,
                lagging: Vec::new(),
                refuse_set: false,
                ignore_set: false,
                ignore_show: false,
                asked: 0,
                unlisted: 0,
                unlisted_after_set: 0,
                hang: None,
                patience: Duration::from_millis(300),
                on_set: None,
            })),
        }
    }

    fn stage(&self) -> std::sync::MutexGuard<'_, Stage> {
        let stage = self.stage.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(hang) = stage.hang {
            drop(stage);
            std::thread::sleep(hang);
            return self.stage.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        stage
    }

    /// What the display shows, as Explorer would say it at once.
    pub fn shows(&self, monitor: &str) -> String {
        let stage = self.stage();
        stage.named.iter().find(|(id, _)| id == monitor).map(|(_, named)| named.clone()).unwrap_or_default()
    }

    /// Makes a display show a file as if the person had chosen it, or another program had.
    pub fn choose(&self, monitor: &str, file: &str) {
        let mut stage = self.stage();
        if let Some(slot) = stage.named.iter_mut().find(|(id, _)| id == monitor) {
            slot.1 = file.to_owned();
        }
    }
}

impl Desktop for Pretend {
    fn monitors(&self) -> Result<Vec<Monitor>, String> {
        let mut stage = self.stage();
        if stage.unlisted > 0 {
            stage.unlisted -= 1;
            return Ok(Vec::new());
        }
        Ok(stage.monitors.clone())
    }

    fn named(&self, monitor: &str) -> Result<String, String> {
        let mut stage = self.stage();
        stage.asked += 1;
        if let Some(at) = stage.lagging.iter().position(|(id, _, left)| id == monitor && *left > 0) {
            stage.lagging[at].2 -= 1;
            return Ok(stage.lagging[at].1.clone());
        }
        stage.named.iter().find(|(id, _)| id == monitor).map(|(_, named)| named.clone()).ok_or_else(|| WINDOWS_SAID_NO.to_owned())
    }

    fn set_named(&self, monitor: &str, file: &Path) -> Result<(), String> {
        let mut stage = self.stage();
        if stage.refuse_set {
            return Err(WINDOWS_SAID_NO.to_owned());
        }
        if let Some(spy) = stage.on_set.clone() {
            spy(monitor, file);
        }
        stage.done.push(format!("set {monitor} {}", file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()));
        if stage.ignore_set {
            return Ok(());
        }
        let old = stage.named.iter().find(|(id, _)| id == monitor).map(|(_, named)| named.clone()).unwrap_or_default();
        stage.unlisted += stage.unlisted_after_set;
        let lag = stage.lag;
        stage.lagging.retain(|(id, _, _)| id != monitor);
        stage.lagging.push((monitor.to_owned(), old, lag));
        let slot = stage.named.iter_mut().find(|(id, _)| id == monitor).ok_or_else(|| WINDOWS_SAID_NO.to_owned())?;
        slot.1 = file.to_string_lossy().into_owned();
        // A picture takes the desktop out of a slideshow, as it does in Windows.
        stage.slideshow = None;
        stage.kind = Some(0);
        Ok(())
    }

    fn position(&self) -> Result<Position, String> {
        Ok(self.stage().position)
    }

    fn set_position(&self, position: Position) -> Result<(), String> {
        let mut stage = self.stage();
        stage.done.push("position".to_owned());
        stage.position = position;
        Ok(())
    }

    fn colour(&self) -> Result<(u8, u8, u8), String> {
        Ok(self.stage().colour)
    }

    fn set_colour(&self, colour: (u8, u8, u8)) -> Result<(), String> {
        let mut stage = self.stage();
        stage.done.push("colour".to_owned());
        stage.colour = colour;
        Ok(())
    }

    fn slideshow(&self) -> Result<Option<Slideshow>, String> {
        Ok(self.stage().slideshow.clone())
    }

    fn set_slideshow(&self, show: &Slideshow) -> Result<(), String> {
        let mut stage = self.stage();
        stage.done.push("slideshow".to_owned());
        if stage.ignore_show {
            return Ok(());
        }
        stage.slideshow = Some(show.clone());
        stage.kind = Some(2);
        Ok(())
    }

    fn show_colour_only(&self) -> Result<(), String> {
        let mut stage = self.stage();
        stage.done.push("colour only".to_owned());
        for slot in &mut stage.named {
            slot.1.clear();
        }
        Ok(())
    }

    fn kind(&self) -> Option<u32> {
        self.stage().kind
    }

    fn own_copy(&self, monitor: &str, _named: &str) -> Option<PathBuf> {
        self.stage().copies.iter().find(|(id, _)| id == monitor).map(|(_, copy)| copy.clone())
    }

    fn noted(&self) -> Option<PathBuf> {
        self.stage().noted.clone()
    }

    fn patience(&self) -> Duration {
        self.stage().patience
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::com::ComGuard;
    use crate::imaging::{Format, RowWriter};

    const ONE: &str = r"\\?\DISPLAY#ONE#1&aa&0&UID1#{e6f07b5f}";
    const TWO: &str = r"\\?\DISPLAY#TWO#1&bb&0&UID2#{e6f07b5f}";

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-wallchange-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn desktop() -> Pretend {
        Pretend::new(&[(ONE, PxRect::new(0, 0, 64, 40)), (TWO, PxRect::new(64, 0, 128, 40))])
    }

    /// A picture of one colour, 24 bits, the way the painter's rows come.
    fn flat(path: &Path, width: u32, height: u32, rgb: (u8, u8, u8)) {
        let mut writer = RowWriter::create(path, Format::Png, width, height, 0.0).unwrap();
        let row: Vec<u8> = (0..width).flat_map(|_| [rgb.2, rgb.1, rgb.0]).collect();
        for _ in 0..height {
            writer.rows(&row).unwrap();
        }
        writer.finish().unwrap();
    }

    /// A picture whose left half is one colour and whose right half is another, so that it is not alike to a flat one.
    fn halves(path: &Path, width: u32, height: u32, left: (u8, u8, u8), right: (u8, u8, u8)) {
        let mut writer = RowWriter::create(path, Format::Png, width, height, 0.0).unwrap();
        let row: Vec<u8> = (0..width).flat_map(|x| if x < width / 2 { [left.2, left.1, left.0] } else { [right.2, right.1, right.0] }).collect();
        for _ in 0..height {
            writer.rows(&row).unwrap();
        }
        writer.finish().unwrap();
    }

    /// A folder of our pictures that is not there: nothing is a copy of ours.
    const NO_PICTURES: &str = r"C:\no\such\folder";

    fn monitors(desktop: &Pretend) -> Vec<Monitor> {
        desktop.monitors().unwrap()
    }

    // The words of the record and of the paths -----------------------------------------------------------------------------------------

    #[test]
    fn a_picture_of_ours_is_known_by_its_name_and_its_folder() {
        for name in ["0123456789abcdef.png", "fedcba9876543210.jpg", "0123456789abcdef.png.new"] {
            assert!(is_our_name(name), "{name}");
        }
        for name in ["holiday.jpg", "0123456789abcde.png", "0123456789abcdeg.png", "0123456789abcdef.bmp", "0123456789ABCDEF.png", "0123456789abcdef", ".png"] {
            assert!(!is_our_name(name), "{name}");
        }
        let folder = Path::new(r"C:\Users\x\AppData\Local\WowOS\wallpapers");
        assert!(is_in_our_folder(r"C:\Users\x\AppData\Local\WowOS\wallpapers\0123456789abcdef.png", folder));
        assert!(is_in_our_folder(r"\\?\c:\users\X\appdata\local\wowos\WALLPAPERS\0123456789abcdef.png", folder), "case and the long-path prefix do not matter");
        assert!(!is_in_our_folder(r"C:\Users\x\Pictures\0123456789abcdef.png", folder), "the right name in another folder is not ours");
        assert!(!is_in_our_folder(r"C:\Users\x\AppData\Local\WowOS\wallpapers\before\0123456789abcdef.png", folder), "nor one in a folder inside it");
        assert!(!is_in_our_folder(r"C:\Users\x\AppData\Local\WowOS\wallpapers\mine.png", folder), "a picture of the person's own that lies in it is theirs");
    }

    #[test]
    fn the_notes_of_windows_say_which_picture_and_which_display_a_copy_is_for() {
        let mut note = vec![0x7a, 0xc3, 0x01, 0x00];
        note.resize(24, 0);
        let field = |text: &str, characters: usize| {
            let mut bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            bytes.resize(characters * 2, 0);
            bytes
        };
        note.extend(field(r"C:\Pictures\a.jpg", 260));
        // The copy that all displays share names none.
        let shared = [note.clone(), field("", 128)].concat();
        assert_eq!(parse_note(&shared), Some(Note { picture: Some(r"C:\Pictures\a.jpg".to_owned()), display: None }));
        note.extend(field(ONE, 128));
        assert_eq!(note.len(), 800, "as long as the notes on a real computer");
        assert_eq!(parse_note(&note), Some(Note { picture: Some(r"C:\Pictures\a.jpg".to_owned()), display: Some(ONE.to_owned()) }));
        assert_eq!(parse_note(&note[..300]), Some(Note { picture: None, display: None }), "a note that is cut off has no whole field to read");
        assert_eq!(parse_note(&[0; 800]), None, "no mark, no note");
    }

    fn candidate(file: &str, picture: Option<&str>, display: Option<&str>, age: Option<u64>) -> Candidate {
        Candidate {
            file: file.to_owned(),
            note: Some(Note { picture: picture.map(str::to_owned), display: display.map(str::to_owned) }),
            modified: age.map(|age| UNIX_EPOCH + Duration::from_secs(age)),
        }
    }

    #[test]
    fn the_copy_that_windows_keeps_is_the_one_for_that_picture_else_for_that_display_else_the_shared_one() {
        let notes = [
            candidate("Transcoded_000", Some("a.jpg"), Some(ONE), Some(10)),
            candidate("Transcoded_001", Some("b.jpg"), Some(TWO), Some(20)),
            candidate("TranscodedWallpaper", Some("c.jpg"), Some(ONE), Some(30)),
        ];
        assert_eq!(choose_copy(ONE, "x.jpg", &notes).as_deref(), Some("TranscodedWallpaper"), "of two for one display, the newer: it is what Windows draws");
        assert_eq!(choose_copy(&TWO.to_lowercase(), "x.jpg", &notes).as_deref(), Some("Transcoded_001"));
        assert_eq!(choose_copy(r"\\?\DISPLAY#NONE", "B.JPG", &notes).as_deref(), Some("Transcoded_001"), "by the picture, on whatever display");
        assert_eq!(choose_copy(r"\\?\DISPLAY#NONE", "z.jpg", &notes).as_deref(), Some("TranscodedWallpaper"));
        // A copy for one display stays behind, with an older picture, when a picture is set for all displays at once.
        let left_behind = [candidate("Transcoded_000", Some("old.jpg"), Some(ONE), Some(40)), candidate("TranscodedWallpaper", Some("now.jpg"), None, Some(30))];
        assert_eq!(choose_copy(ONE, "now.jpg", &left_behind).as_deref(), Some("TranscodedWallpaper"));
        // The same picture on two displays: the copy that was made for this one, which may have another size.
        let both = [candidate("Transcoded_000", Some("a.jpg"), Some(ONE), Some(10)), candidate("Transcoded_001", Some("a.jpg"), Some(TWO), Some(20))];
        assert_eq!(choose_copy(ONE, "a.jpg", &both).as_deref(), Some("Transcoded_000"));
        let gone = [candidate("Transcoded_000", Some("a.jpg"), Some(ONE), None), candidate("TranscodedWallpaper", None, None, None)];
        assert_eq!(choose_copy(ONE, "a.jpg", &gone), None, "a note whose file is not there counts for nothing");
    }

    #[test]
    fn a_record_is_written_whole_read_back_and_a_later_one_is_left_alone() {
        let dir = scratch("record");
        let path = dir.join("wallpaper.json");
        assert_eq!(load_record(&path), Found::Nothing);
        let mut record = Record::default();
        record.put(ONE, "0123456789abcdef.png");
        record.made(Made { design: "haze".into(), palette: "blue".into(), seed: 3, hue: 0 });
        save_record(&path, &record).unwrap();
        assert!(!path.with_extension("json.new").exists());
        assert_eq!(load_record(&path), Found::Ours(record));
        // A record of a version to come is not read, and is not touched.
        let later = br#"{"wowos":"wallpaper","version":2,"before":{"made":1,"displays":[],"new thing":true}}"#;
        fs::write(&path, later).unwrap();
        assert_eq!(load_record(&path), Found::Newer);
        assert_eq!(fs::read(&path).unwrap(), later);
        // One that is damaged is put aside, whole, and then there is none, which is said apart from a file that was never there.
        fs::write(&path, b"{ not json").unwrap();
        assert_eq!(load_record(&path), Found::Damaged);
        assert!(!path.exists());
        assert_eq!(fs::read(dir.join("wallpaper.json.unreadable")).unwrap(), b"{ not json");
        assert_eq!(load_record(&path), Found::Nothing, "and now it is not there");
        fs::write(&path, b"").unwrap();
        assert_eq!(load_record(&path), Found::Damaged);
        assert!(dir.join("wallpaper.json.unreadable.1").exists(), "the first one is not written over");
        // A file that is there and cannot be read now (a folder stands in for a file that another program holds) is not taken for no record, and
        // is not put aside or touched.
        fs::create_dir(&path).unwrap();
        assert_eq!(load_record(&path), Found::Locked);
        assert!(path.is_dir(), "it stays where it is");
    }

    #[test]
    fn copies_that_no_record_speaks_of_are_kept_apart_once_each_and_one_that_is_shown_stays() {
        let dir = scratch("apart");
        let copies = dir.join("before");
        let kept = |name: &str| fs::read(dir.join("before (kept)").join(name)).ok();
        // No folder: nothing to do.
        tidy_copies(&copies, &HashSet::new(), &[], &[]);
        fs::create_dir(&copies).unwrap();
        for (name, what) in [("a1-0.jpg", "the person's picture"), ("a1-1.jpg", "the one that is shown")] {
            fs::write(copies.join(name), what).unwrap();
        }
        let shown = copies.join("a1-1.jpg").to_string_lossy().into_owned();
        tidy_copies(&copies, &HashSet::new(), &[shown], &[]);
        assert_eq!(kept("a1-0.jpg").as_deref(), Some("the person's picture".as_bytes()));
        assert!(!copies.join("a1-0.jpg").exists() && copies.join("a1-1.jpg").is_file());
        // Another time, the same name: the first is not written over; and the same picture again is not kept twice.
        fs::write(copies.join("a1-0.jpg"), b"another").unwrap();
        fs::write(copies.join("b2-0.jpg"), b"the person's picture").unwrap();
        tidy_copies(&copies, &HashSet::new(), &[], &[]);
        assert_eq!(kept("a1-0.jpg").as_deref(), Some("the person's picture".as_bytes()));
        let mut all: Vec<Vec<u8>> = fs::read_dir(dir.join("before (kept)")).unwrap().map(|entry| fs::read(entry.unwrap().path()).unwrap()).collect();
        all.sort();
        assert_eq!(all, [b"another".to_vec(), b"the one that is shown".to_vec(), b"the person's picture".to_vec()]);
    }

    #[test]
    fn what_was_put_up_is_remembered_newest_first_and_no_longer_than_it_should() {
        let mut record = Record::default();
        for n in 0..12u32 {
            record.put(ONE, &format!("{n:016x}.png"));
            record.made(Made { design: "haze".into(), palette: "blue".into(), seed: n + 1, hue: 0 });
        }
        record.made(Made { design: "haze".into(), palette: "blue".into(), seed: 12, hue: 0 });
        assert_eq!((record.recent.len(), record.last.len(), record.ours.len()), (MOST_RECENT, MOST_LAST, 1), "the same one twice in a row counts once");
        assert_eq!(record.recent[0], format!("{:016x}.png", 11));
        assert_eq!(record.last[0].seed, 12);
        assert_eq!(record.file_of(ONE), Some(format!("{:016x}.png", 11).as_str()));
        record.put(TWO, "00000000000000aa.png");
        record.put(ONE, "00000000000000bb.png");
        assert_eq!(record.ours.len(), 2);
        assert_eq!(record.recent[..2], ["00000000000000bb.png", "00000000000000aa.png"]);
    }

    // What a display shows ---------------------------------------------------------------------------------------------------------

    #[test]
    fn a_display_shows_ours_a_copy_of_ours_somebody_elses_or_nothing() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("shows");
        let ours = dir.join("wallpapers");
        fs::create_dir_all(&ours).unwrap();
        let picture = ours.join("0123456789abcdef.png");
        halves(&picture, 64, 40, (20, 60, 160), (200, 190, 120));
        let desktop = desktop();
        // By its place.
        assert_eq!(shows(&desktop, ONE, &picture.to_string_lossy(), &ours, None), Shows::Ours);
        // A program's copy, under another name, with a little loss: a JPEG, moved by two pixels.
        let moved = dir.join("Shift-0.jpg");
        let source = imaging::load_scaled(&picture.to_string_lossy(), None, 64, 40).unwrap();
        let mut shifted = Image::new(64, 40);
        shifted.blit(&source, 2, 0);
        fs::write(&moved, imaging::encode(&shifted, false, Format::Jpeg).unwrap()).unwrap();
        assert_eq!(shows(&desktop, ONE, &moved.to_string_lossy(), &ours, Some(&picture)), Shows::Copy);
        assert_eq!(shows(&desktop, ONE, &moved.to_string_lossy(), &ours, None), Shows::Other, "nothing to compare it with");
        // The person's own picture, another look.
        let theirs = dir.join("photo.png");
        halves(&theirs, 64, 40, (250, 250, 250), (10, 10, 10));
        assert_eq!(shows(&desktop, ONE, &theirs.to_string_lossy(), &ours, Some(&picture)), Shows::Other);
        // A file that is gone is looked at through Windows' own copy of it.
        let gone = dir.join("Shift-9.jpg");
        assert_eq!(shows(&desktop, ONE, &gone.to_string_lossy(), &ours, Some(&picture)), Shows::Other, "gone, and no copy to look at");
        desktop.stage.lock().unwrap().copies.push((ONE.to_owned(), moved.clone()));
        assert_eq!(shows(&desktop, ONE, &gone.to_string_lossy(), &ours, Some(&picture)), Shows::Copy);
        assert_eq!(shows(&desktop, ONE, "", &ours, Some(&picture)), Shows::Plain);
        assert!(Shows::Ours.is_ours() && Shows::Copy.is_ours() && !Shows::Other.is_ours() && !Shows::Plain.is_ours());
    }

    #[test]
    fn two_pictures_are_alike_when_they_differ_by_under_eight_of_two_hundred_and_fifty_five_on_average() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("look");
        let (a, b, c, d) = (dir.join("a.png"), dir.join("b.png"), dir.join("c.png"), dir.join("d.png"));
        flat(&a, 96, 60, (100, 120, 140));
        flat(&b, 192, 120, (105, 124, 143));
        flat(&c, 96, 60, (130, 120, 140));
        halves(&d, 96, 60, (100, 120, 140), (30, 40, 50));
        assert!(same_look(&a, &b), "a few levels and another size");
        assert!(!same_look(&a, &c), "thirty levels in one channel is ten on average");
        assert!(!same_look(&a, &d));
        assert!(!same_look(&a, &dir.join("missing.png")));
    }

    #[test]
    fn the_display_of_explorer_is_found_by_its_bounds() {
        let found = monitors(&desktop());
        assert_eq!(monitor_for(&found, PxRect::new(64, 0, 128, 40)).map(|monitor| monitor.id.as_str()), Some(TWO));
        assert_eq!(monitor_for(&found, PxRect::new(60, 0, 124, 40)).map(|monitor| monitor.id.as_str()), Some(TWO), "else the one that holds most of it");
        assert_eq!(monitor_for(&found, PxRect::new(500, 500, 600, 600)), None);
    }

    // What acts -----------------------------------------------------------------------------------------------------------------------

    #[test]
    fn a_picture_is_set_and_held_to_what_explorer_says_afterwards() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("set");
        let file = dir.join("0123456789abcdef.png");
        flat(&file, 64, 40, (1, 2, 3));
        let desktop = desktop();
        desktop.stage.lock().unwrap().lag = 3;
        desktop.stage.lock().unwrap().position = Position::Center;
        set_picture(&desktop, ONE, &file, Position::Fill).unwrap();
        assert_eq!(desktop.shows(ONE), file.to_string_lossy());
        let stage = desktop.stage.lock().unwrap();
        assert_eq!(stage.position, Position::Fill, "the position is set when it is not that");
        assert!(stage.asked >= 4, "Explorer was asked again until it said so: {}", stage.asked);
        assert_eq!(stage.done.iter().filter(|call| call.starts_with("set")).count(), 1);
        drop(stage);
        // The position is not set again when it is right.
        set_picture(&desktop, TWO, &file, Position::Fill).unwrap();
        assert_eq!(desktop.stage.lock().unwrap().done.iter().filter(|call| *call == "position").count(), 1);
    }

    #[test]
    fn a_picture_that_explorer_does_not_show_in_time_or_that_is_gone_is_an_error_with_a_word() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("not-taken");
        let file = dir.join("0123456789abcdef.png");
        flat(&file, 8, 8, (1, 2, 3));
        let desktop = desktop();
        desktop.stage.lock().unwrap().ignore_set = true;
        assert_eq!(set_picture(&desktop, ONE, &file, Position::Fill), Err(NOT_TAKEN.to_owned()));
        desktop.stage.lock().unwrap().ignore_set = false;
        desktop.stage.lock().unwrap().refuse_set = true;
        assert_eq!(set_picture(&desktop, ONE, &file, Position::Fill), Err(WINDOWS_SAID_NO.to_owned()));
        assert_eq!(set_picture(&desktop, ONE, &dir.join("none.png"), Position::Fill), Err(GONE.to_owned()));
        assert_eq!(desktop.shows(ONE), "", "nothing was set");
    }

    /// A desktop that shows something of the person's on both displays, and what it would take to see it again.
    fn lived_in(dir: &Path) -> (Pretend, PathBuf, PathBuf) {
        let (one, two) = (dir.join("mine-one.jpg"), dir.join("mine-two.png"));
        flat(&one, 64, 40, (90, 30, 30));
        flat(&two, 64, 40, (30, 90, 30));
        let desktop = desktop();
        desktop.choose(ONE, &one.to_string_lossy());
        desktop.choose(TWO, &two.to_string_lossy());
        desktop.stage.lock().unwrap().position = Position::Center;
        desktop.stage.lock().unwrap().colour = (7, 8, 9);
        (desktop, one, two)
    }

    #[test]
    fn what_was_there_is_copied_and_flushed_and_comes_back_whole() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("back");
        let copies = dir.join("before");
        let (desktop, one, two) = lived_in(&dir);
        let before = remember(&desktop, &monitors(&desktop), &copies, Path::new(NO_PICTURES), 1000).unwrap();
        assert_eq!((before.position.as_str(), before.colour, before.kind), ("center", Some([7, 8, 9]), Some(0)));
        assert_eq!(before.displays.len(), 2);
        for (was, file) in before.displays.iter().zip([&one, &two]) {
            assert_eq!(was.named, file.to_string_lossy());
            assert_eq!(fs::read(copies.join(was.copy.as_ref().unwrap())).unwrap(), fs::read(file).unwrap(), "a copy of the very file");
            assert_eq!(was.size, fs::metadata(file).unwrap().len());
        }
        assert!(fs::read_dir(&copies).unwrap().all(|entry| !entry.unwrap().file_name().to_string_lossy().ends_with(".new")));
        // Ours goes up; the desktop is put back from the record.
        let ours = dir.join("0123456789abcdef.png");
        flat(&ours, 64, 40, (1, 1, 1));
        set_picture(&desktop, ONE, &ours, Position::Fill).unwrap();
        set_picture(&desktop, TWO, &ours, Position::Fill).unwrap();
        desktop.stage.lock().unwrap().colour = (1, 1, 1);
        let back = put_back(&desktop, &before, &copies).unwrap();
        assert_eq!(back, Back { restored: vec![ONE.to_owned(), TWO.to_owned()], failed: vec![], spotlight: false });
        assert_eq!((desktop.shows(ONE), desktop.shows(TWO)), (one.to_string_lossy().into_owned(), two.to_string_lossy().into_owned()));
        let stage = desktop.stage.lock().unwrap();
        assert_eq!((stage.position, stage.colour), (Position::Center, (7, 8, 9)));
    }

    #[test]
    fn an_original_that_has_been_written_over_is_not_put_back_but_its_copy_is() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("changed");
        let copies = dir.join("before");
        let (desktop, one, _two) = lived_in(&dir);
        let before = remember(&desktop, &monitors(&desktop)[..1], &copies, Path::new(NO_PICTURES), 2000).unwrap();
        let original = fs::read(&one).unwrap();
        flat(&one, 64, 40, (250, 250, 250));
        let back = put_back(&desktop, &before, &copies).unwrap();
        assert_eq!(back.restored, [ONE]);
        let shown = PathBuf::from(desktop.shows(ONE));
        assert_ne!(shown, one, "the file that was written over is not the one put back");
        assert_eq!(fs::read(&shown).unwrap(), original, "the copy is");
    }

    #[test]
    fn a_picture_whose_file_is_gone_is_kept_from_windows_own_copy() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("own-copy");
        let copies = dir.join("before");
        let (desktop, one, _two) = lived_in(&dir);
        // The file that Explorer names is gone, as a program that moves pictures about leaves it; Windows keeps its own copy.
        let windows_copy = dir.join("TranscodedWallpaper");
        fs::copy(&one, &windows_copy).unwrap();
        fs::remove_file(&one).unwrap();
        desktop.stage.lock().unwrap().copies.push((ONE.to_owned(), windows_copy.clone()));
        let before = remember(&desktop, &monitors(&desktop)[..1], &copies, Path::new(NO_PICTURES), 3000).unwrap();
        let was = &before.displays[0];
        assert_eq!((was.size, was.copy.is_some()), (0, true));
        assert_eq!(fs::read(copies.join(was.copy.as_ref().unwrap())).unwrap(), fs::read(&windows_copy).unwrap());
        // With neither the file nor a copy of it there is nothing to put back, and so nothing may be changed.
        desktop.stage.lock().unwrap().copies.clear();
        assert_eq!(remember(&desktop, &monitors(&desktop)[..1], &copies, Path::new(NO_PICTURES), 3001), Err(NO_COPY.to_owned()));
    }

    #[test]
    fn a_picture_that_another_program_holds_is_kept_from_windows_own_copy() {
        use std::os::windows::fs::OpenOptionsExt;
        let _com = ComGuard::multithreaded();
        let dir = scratch("held");
        let copies = dir.join("before");
        let (desktop, one, _two) = lived_in(&dir);
        // Windows' own copy has no ending; ours gets the one that fits how it begins.
        let windows_copy = dir.join("TranscodedWallpaper");
        fs::copy(&one, &windows_copy).unwrap();
        desktop.stage.lock().unwrap().copies.push((ONE.to_owned(), windows_copy.clone()));
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(&one).unwrap();
        assert!(one.is_file(), "it is there, and cannot be read");
        let before = remember(&desktop, &monitors(&desktop)[..1], &copies, Path::new(NO_PICTURES), 1000).unwrap();
        let copy = before.displays[0].copy.clone().unwrap();
        assert!(copy.ends_with(".png"), "{copy}");
        assert_eq!(fs::read(copies.join(&copy)).unwrap(), fs::read(&windows_copy).unwrap());
        // What the display shows is told from Windows' copy too, while the file is held.
        let mine = dir.join("0123456789abcdef.png");
        fs::copy(&windows_copy, &mine).unwrap();
        assert_eq!(shows(&desktop, ONE, &one.to_string_lossy(), Path::new(NO_PICTURES), Some(&mine)), Shows::Copy);
        // The file is let go of: it is what is put back, and until then the copy is.
        assert_eq!(source_of(&before.displays[0], &copies), Some(copies.join(&copy)));
        drop(held);
        assert_eq!(source_of(&before.displays[0], &copies), Some(one));
    }

    #[test]
    fn two_copies_made_in_one_second_do_not_cover_each_other() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("second");
        let copies = dir.join("before");
        let desktop = desktop();
        let (one, two) = (dir.join("mine-one.png"), dir.join("mine-two.png"));
        flat(&one, 64, 40, (90, 30, 30));
        flat(&two, 64, 40, (30, 90, 30));
        desktop.choose(ONE, &one.to_string_lossy());
        desktop.choose(TWO, &two.to_string_lossy());
        let all = monitors(&desktop);
        let first = remember(&desktop, &all, &copies, Path::new(NO_PICTURES), 1000).unwrap();
        // The first display has ours by now, a newer click stopped the pass, and the next one keeps only the second display, in the same second.
        let second = remember(&desktop, &all[1..], &copies, Path::new(NO_PICTURES), 1000).unwrap();
        let kept = |before: &Before, at: usize| fs::read(copies.join(before.displays[at].copy.as_ref().unwrap())).unwrap();
        assert!(kept(&first, 0) == fs::read(&one).unwrap(), "the copy of the first display's picture is still that");
        assert!(kept(&first, 1) == fs::read(&two).unwrap() && kept(&second, 0) == fs::read(&two).unwrap());
    }

    #[test]
    fn an_empty_answer_is_asked_for_again_unless_windows_says_that_it_is_a_plain_colour() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("empty-answer");
        let (desktop, one, _two) = lived_in(&dir);
        let odd = |times: u32| desktop.stage.lock().unwrap().lagging.push((ONE.to_owned(), String::new(), times));
        odd(2);
        assert_eq!(named_surely(&desktop, ONE).unwrap(), one.to_string_lossy());
        // It stays empty: that is what is said in the end, and it is not waited for longer than the patience.
        odd(1000);
        let started = Instant::now();
        assert_eq!(named_surely(&desktop, ONE).unwrap(), "");
        assert!(started.elapsed() >= desktop.patience() && started.elapsed() < desktop.patience() * 6);
        // A plain colour is believed at once.
        desktop.stage.lock().unwrap().kind = Some(1);
        let asked = desktop.stage.lock().unwrap().asked;
        assert_eq!(named_surely(&desktop, ONE).unwrap(), "");
        assert_eq!(desktop.stage.lock().unwrap().asked, asked + 1);
    }

    #[test]
    fn however_short_the_time_gets_an_answer_is_only_believed_after_several() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("few-answers");
        let (desktop, one, two) = lived_in(&dir);
        // On a computer that is very busy this thread may not run for seconds: then the time is over after the first answer or the second.
        desktop.stage.lock().unwrap().patience = Duration::ZERO;
        let lagging = |named: &str, times: u32| desktop.stage.lock().unwrap().lagging.push((ONE.to_owned(), named.to_owned(), times));
        lagging("", ASKS - 1);
        assert_eq!(named_surely(&desktop, ONE).unwrap(), one.to_string_lossy(), "no picture is not said after one odd answer");
        lagging(&two.to_string_lossy(), ASKS - 1);
        assert!(taken(&desktop, ONE, &one), "and neither that a picture was not taken");
        lagging("", 1000);
        assert_eq!(named_surely(&desktop, ONE).unwrap(), "", "but it comes to an end");
        assert!(!taken(&desktop, ONE, &one));
    }

    #[test]
    fn a_picture_that_is_not_taken_leaves_the_old_one_lying_as_it_lay() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("position");
        let (desktop, one, two) = lived_in(&dir);
        for refuse in [true, false] {
            let mut stage = desktop.stage.lock().unwrap();
            (stage.position, stage.refuse_set, stage.ignore_set, stage.patience) = (Position::Fit, refuse, !refuse, Duration::from_millis(30));
            drop(stage);
            assert!(set_picture(&desktop, ONE, &two, Position::Fill).is_err());
            assert_eq!(desktop.shows(ONE), one.to_string_lossy());
            assert_eq!(desktop.stage.lock().unwrap().position, Position::Fit);
        }
    }

    #[test]
    fn a_moving_copy_of_the_persons_picture_is_not_recorded_when_the_full_picture_is_beside_it() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("origin");
        let copies = dir.join("before");
        let (origin, moved) = (dir.join("Origin-ONE.jpg"), dir.join("Shift-ONE-3.jpg"));
        halves(&origin, 64, 40, (100, 120, 160), (150, 140, 110));
        // The moving copy is a JPEG of it, moved by two pixels; a bit of Windows' own copy would look the same.
        let source = imaging::load_scaled(&origin.to_string_lossy(), None, 64, 40).unwrap();
        let mut shifted = Image::new(64, 40);
        shifted.blit(&source, 2, 0);
        shifted.blit(&source, 2 - 64, 0);
        fs::write(&moved, imaging::encode(&shifted, false, Format::Jpeg).unwrap()).unwrap();
        let desktop = desktop();
        desktop.choose(ONE, &moved.to_string_lossy());
        let before = remember(&desktop, &monitors(&desktop)[..1], &copies, Path::new(NO_PICTURES), 5000).unwrap();
        let was = &before.displays[0];
        assert_eq!(was.named, origin.to_string_lossy(), "the full picture is what is kept and what would be put back");
        assert_eq!(fs::read(copies.join(was.copy.as_ref().unwrap())).unwrap(), fs::read(&origin).unwrap());
        // The moving copy is gone, as that program leaves it: the full picture is still found through Windows' own copy.
        let windows_copy = dir.join("TranscodedWallpaper");
        fs::copy(&moved, &windows_copy).unwrap();
        fs::remove_file(&moved).unwrap();
        desktop.stage.lock().unwrap().copies.push((ONE.to_owned(), windows_copy));
        let before = remember(&desktop, &monitors(&desktop)[..1], &copies, Path::new(NO_PICTURES), 5001).unwrap();
        assert_eq!(before.displays[0].named, origin.to_string_lossy());
        // A picture beside it that looks like something else is not taken for the full one, whatever the names say.
        halves(&origin, 64, 40, (250, 250, 250), (5, 5, 5));
        let before = remember(&desktop, &monitors(&desktop)[..1], &copies, Path::new(NO_PICTURES), 5002).unwrap();
        assert_ne!(before.displays[0].named, origin.to_string_lossy());
        // And a name that is not of that program's kind is not looked into.
        for name in ["Shift-ONE.jpg", "Shift-ONE-x.jpg", "holiday-3.jpg"] {
            assert_eq!(full_picture_of(&dir.join(name), &origin, Some(origin.clone())), None, "{name}");
        }
    }

    #[test]
    fn the_file_that_the_person_chose_goes_before_what_the_moving_program_made_of_it() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("noted");
        let copies = dir.join("before");
        let (own, origin, moved) = (dir.join("bear.png"), dir.join("Origin-ONE.jpg"), dir.join("Shift-ONE-3.jpg"));
        halves(&own, 64, 40, (100, 120, 160), (150, 140, 110));
        let source = imaging::load_scaled(&own.to_string_lossy(), None, 64, 40).unwrap();
        for file in [&origin, &moved] {
            fs::write(file, imaging::encode(&source, false, Format::Jpeg).unwrap()).unwrap();
        }
        let desktop = desktop();
        desktop.choose(ONE, &moved.to_string_lossy());
        let kept = |at: u64| remember(&desktop, &monitors(&desktop)[..1], &copies, Path::new(NO_PICTURES), at).unwrap().displays[0].named.clone();
        // Windows' shared note names the person's own file: that one, and not a file of the other program, which writes over its own.
        desktop.stage.lock().unwrap().noted = Some(own.clone());
        assert_eq!(kept(1), own.to_string_lossy());
        // A note that names a moving copy, or a picture that looks like something else, is no help.
        desktop.stage.lock().unwrap().noted = Some(moved.clone());
        assert_eq!(kept(2), origin.to_string_lossy());
        halves(&own, 64, 40, (250, 250, 250), (5, 5, 5));
        desktop.stage.lock().unwrap().noted = Some(own.clone());
        assert_eq!(kept(3), origin.to_string_lossy());
        // With nothing beside the moving copy the person's own file is still found, and with neither the moving copy is better than nothing.
        fs::remove_file(&origin).unwrap();
        assert_eq!(kept(4), moved.to_string_lossy());
        halves(&own, 64, 40, (100, 120, 160), (150, 140, 110));
        assert_eq!(kept(5), own.to_string_lossy());
    }

    #[test]
    fn a_moving_copy_of_a_picture_of_ours_has_nothing_of_the_persons_to_keep() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("origin-ours");
        let (copies, pictures) = (dir.join("before"), dir.join("wallpapers"));
        fs::create_dir_all(&pictures).unwrap();
        // One of ours, and what a program that moves the wallpaper makes of it: the full picture beside the moving copy is ours again.
        let ours = pictures.join("0123456789abcdef.png");
        halves(&ours, 64, 40, (100, 120, 160), (150, 140, 110));
        let source = imaging::load_scaled(&ours.to_string_lossy(), None, 64, 40).unwrap();
        let (origin, moved) = (dir.join("Origin-ONE.jpg"), dir.join("Shift-ONE-3.jpg"));
        fs::write(&origin, imaging::encode(&source, false, Format::Jpeg).unwrap()).unwrap();
        let mut shifted = Image::new(64, 40);
        shifted.blit(&source, 2, 0);
        shifted.blit(&source, 2 - 64, 0);
        fs::write(&moved, imaging::encode(&shifted, false, Format::Jpeg).unwrap()).unwrap();
        let desktop = desktop();
        desktop.choose(ONE, &moved.to_string_lossy());
        let before = remember(&desktop, &monitors(&desktop)[..1], &copies, &pictures, 6000).unwrap();
        assert!(before.displays.is_empty(), "it was ours: {:?}", before.displays);
        assert!(fs::read_dir(&copies).unwrap().next().is_none(), "no copy of it either");
        // The same pair when the person's picture is beside the moving copy, and none of ours is like it: kept as before.
        halves(&origin, 64, 40, (40, 60, 90), (110, 100, 70));
        let source = imaging::load_scaled(&origin.to_string_lossy(), None, 64, 40).unwrap();
        let mut shifted = Image::new(64, 40);
        shifted.blit(&source, 2, 0);
        shifted.blit(&source, 2 - 64, 0);
        fs::write(&moved, imaging::encode(&shifted, false, Format::Jpeg).unwrap()).unwrap();
        let before = remember(&desktop, &monitors(&desktop)[..1], &copies, &pictures, 6001).unwrap();
        assert_eq!(before.displays.len(), 1);
        assert_eq!(before.displays[0].named, origin.to_string_lossy());
    }

    #[test]
    fn a_plain_colour_comes_back_on_one_display_without_taking_the_picture_from_another() {
        // ONE was a plain colour before WowOS; TWO shows a picture that the person has chosen since.
        let _com = ComGuard::multithreaded();
        let dir = scratch("colour-beside-a-picture");
        let copies = dir.join("before");
        let desktop = desktop();
        let (ours, theirs) = (dir.join("0123456789abcdef.png"), dir.join("theirs.png"));
        flat(&ours, 64, 40, (1, 1, 1));
        flat(&theirs, 64, 40, (90, 30, 30));
        desktop.choose(ONE, &ours.to_string_lossy());
        desktop.choose(TWO, &theirs.to_string_lossy());
        let was = Was { monitor: ONE.to_owned(), bounds: PxRect::new(0, 0, 64, 40), ..Was::default() };
        let before = Before { position: "fill".to_owned(), colour: Some([200, 100, 50]), kind: Some(1), displays: vec![was], ..Before::default() };
        assert_eq!(put_back(&desktop, &before, &copies).unwrap().restored, [ONE]);
        assert_eq!(desktop.shows(TWO), theirs.to_string_lossy(), "the person's own picture is left alone");
        // The other display gets a picture that is this colour from edge to edge, which any program can read.
        let shown = PathBuf::from(desktop.shows(ONE));
        let look = look_of(&shown).expect("a picture that can be read");
        assert!(look.bgra.chunks_exact(4).all(|pixel| pixel[..3] == [50, 100, 200]), "blue, green, red");
        // It stays while it is shown, and is nobody's picture when it is not.
        tidy_copies(&copies, &HashSet::new(), &[desktop.shows(ONE)], &[]);
        assert!(shown.is_file());
        tidy_copies(&copies, &HashSet::new(), &[], &[]);
        assert!(!shown.is_file() && !kept_beside(&copies, 1).exists());
    }

    #[test]
    fn a_file_with_a_name_like_ours_in_another_folder_is_not_ours() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("name-only");
        let ours = dir.join("wallpapers");
        fs::create_dir_all(&ours).unwrap();
        let theirs = dir.join("0123456789abcdef.png");
        flat(&theirs, 64, 40, (250, 250, 250));
        assert_eq!(shows(&desktop(), ONE, &theirs.to_string_lossy(), &ours, None), Shows::Other);
    }

    #[test]
    fn what_explorer_did_not_say_is_not_put_back() {
        let dir = scratch("not-said");
        let desktop = desktop();
        desktop.stage.lock().unwrap().position = Position::Center;
        desktop.stage.lock().unwrap().colour = (7, 8, 9);
        let before = Before { displays: vec![Was { monitor: ONE.to_owned(), ..Was::default() }], ..Before::default() };
        put_back(&desktop, &before, &dir.join("before")).unwrap();
        let stage = desktop.stage.lock().unwrap();
        assert_eq!((stage.position, stage.colour), (Position::Center, (7, 8, 9)));
        // A record that was written with three numbers is read as it was.
        let read: Before = serde_json::from_str(r#"{"position":"fit","colour":[1,2,3]}"#).unwrap();
        assert_eq!((read.position.as_str(), read.colour), ("fit", Some([1, 2, 3])));
    }

    #[test]
    fn a_plain_colour_a_slideshow_and_spotlight_come_back_as_they_were() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("kinds");
        let copies = dir.join("before");
        let ours = dir.join("0123456789abcdef.png");
        flat(&ours, 64, 40, (1, 1, 1));
        // A plain colour: Windows says no path, and it comes back with the colour alone.
        let desktop = desktop();
        desktop.stage.lock().unwrap().kind = Some(1);
        desktop.stage.lock().unwrap().colour = (40, 50, 60);
        let before = remember(&desktop, &monitors(&desktop), &copies, Path::new(NO_PICTURES), 10).unwrap();
        assert!(before.displays.iter().all(|was| was.named.is_empty() && was.copy.is_none()));
        set_picture(&desktop, ONE, &ours, Position::Fill).unwrap();
        desktop.stage.lock().unwrap().colour = (1, 2, 3);
        assert_eq!(put_back(&desktop, &before, &copies).unwrap().restored.len(), 2);
        let stage = desktop.stage.lock().unwrap();
        assert!(stage.done.contains(&"colour only".to_owned()));
        assert_eq!(stage.colour, (40, 50, 60));
        drop(stage);
        // A slideshow: its folder and options are recorded and set again.
        let show = Slideshow { items: vec![dir.join("slides").to_string_lossy().into_owned()], shuffle: true, every_ms: 1_800_000 };
        let desktop = desktop_with_slideshow(&dir, &show);
        let before = remember(&desktop, &monitors(&desktop), &copies, Path::new(NO_PICTURES), 11).unwrap();
        assert_eq!((before.kind, before.slideshow.as_ref()), (Some(2), Some(&show)));
        set_picture(&desktop, ONE, &ours, Position::Fill).unwrap();
        assert_eq!(desktop.stage.lock().unwrap().slideshow, None, "a picture ends the slideshow");
        put_back(&desktop, &before, &copies).unwrap();
        let stage = desktop.stage.lock().unwrap();
        assert_eq!((stage.slideshow.as_ref(), stage.kind), (Some(&show), Some(2)));
        drop(stage);
        // Windows Spotlight: the picture it showed comes back, and the outcome says that Spotlight itself does not.
        let (desktop, _one, _two) = lived_in(&dir);
        desktop.stage.lock().unwrap().kind = Some(3);
        let before = remember(&desktop, &monitors(&desktop), &copies, Path::new(NO_PICTURES), 12).unwrap();
        set_picture(&desktop, ONE, &ours, Position::Fill).unwrap();
        let back = put_back(&desktop, &before, &copies).unwrap();
        assert!(back.spotlight && back.restored.len() == 2);
    }

    /// A folder of pictures of the person's: one in it, and one in an album inside it. Its path as the program names it.
    fn slides(dir: &Path) -> String {
        let folder = dir.join("Holiday");
        fs::create_dir_all(folder.join("Album")).unwrap();
        flat(&folder.join("first.jpg"), 8, 8, (10, 20, 30));
        flat(&folder.join("Album").join("second.png"), 8, 8, (30, 20, 10));
        folder.to_string_lossy().into_owned()
    }

    fn slideshow_of(folder: &str) -> Slideshow {
        Slideshow { items: vec![folder.to_owned()], shuffle: true, every_ms: 3_600_000 }
    }

    #[test]
    fn the_date_is_the_local_one_as_a_number_that_rises_with_the_days() {
        let today = today();
        let (year, month, day) = (today / 10_000, today / 100 % 100, today % 100);
        assert!((2024..=2200).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day), "{today}");
    }

    #[test]
    fn a_slideshow_of_a_folder_is_set_held_to_what_explorer_says_and_known_for_ours_only_while_it_is_that() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("folder-show");
        let folder = slides(&dir);
        let (desktop, _one, _two) = lived_in(&dir);
        let show = slideshow_of(&folder);
        let mut record = Record::default();
        assert!(!show_is_ours(&desktop, &record), "no record of one: the person's pictures are the person's");
        record.show = Some(show.clone());
        assert!(!show_is_ours(&desktop, &record), "the record says it, the desktop does not show it yet");
        desktop.stage.lock().unwrap().lag = 2;
        set_folder_show(&desktop, &show, Position::Fit).unwrap();
        let stage = desktop.stage.lock().unwrap();
        assert_eq!((stage.slideshow.as_ref(), stage.kind, stage.position), (Some(&show), Some(2), Position::Fit));
        assert_eq!(stage.done.iter().filter(|call| *call == "slideshow").count(), 1);
        drop(stage);
        assert!(show_is_ours(&desktop, &record));
        // How often and whether shuffled are Windows' to change; the same folder written in another way is the same.
        let mut changed = Slideshow { shuffle: false, every_ms: 60_000, items: vec![folder.to_uppercase().replace('\\', "/")] };
        desktop.stage.lock().unwrap().slideshow = Some(changed.clone());
        assert!(show_is_ours(&desktop, &record));
        // Another folder is the person's own choice, and so is a desktop that Windows says is a picture, whatever it still keeps of a slideshow.
        changed.items = vec![dir.join("Elsewhere").to_string_lossy().into_owned()];
        desktop.stage.lock().unwrap().slideshow = Some(changed);
        assert!(!show_is_ours(&desktop, &record));
        desktop.stage.lock().unwrap().slideshow = Some(show.clone());
        desktop.stage.lock().unwrap().kind = Some(0);
        assert!(!show_is_ours(&desktop, &record));
        desktop.stage.lock().unwrap().kind = None;
        assert!(show_is_ours(&desktop, &record), "Windows not saying what kind it is does not make it another");
    }

    #[test]
    fn a_folder_that_is_gone_or_holds_no_picture_is_refused_and_nothing_is_changed() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("folder-refused");
        let (desktop, one, _two) = lived_in(&dir);
        let nothing_done = |desktop: &Pretend| {
            let stage = desktop.stage.lock().unwrap();
            assert!(stage.done.is_empty() && stage.slideshow.is_none() && stage.position == Position::Center, "{:?}", stage.done);
        };
        assert_eq!(set_folder_show(&desktop, &slideshow_of(&dir.join("Gone").to_string_lossy()), Position::Fill), Err(GONE.to_owned()));
        assert_eq!(set_folder_show(&desktop, &Slideshow { items: Vec::new(), shuffle: false, every_ms: 1 }, Position::Fill), Err(GONE.to_owned()));
        // A file where a folder is meant is no folder.
        assert_eq!(set_folder_show(&desktop, &slideshow_of(&one.to_string_lossy()), Position::Fill), Err(GONE.to_owned()));
        let empty = dir.join("Empty");
        fs::create_dir_all(empty.join("Inside")).unwrap();
        fs::write(empty.join("notes.txt"), b"not a picture").unwrap();
        fs::write(empty.join("Inside").join("picture.jpg.txt"), b"not a picture either").unwrap();
        assert_eq!(set_folder_show(&desktop, &slideshow_of(&empty.to_string_lossy()), Position::Fill), Err(NO_SLIDES.to_owned()));
        nothing_done(&desktop);
        assert_eq!(desktop.shows(ONE), one.to_string_lossy(), "the person's picture is where it was");
        // A picture two albums down is found, and one that is four down is not looked for.
        assert!(has_pictures(Path::new(&slides(&dir))));
        let deep = dir.join("Deep").join("a").join("b").join("c").join("d");
        fs::create_dir_all(&deep).unwrap();
        flat(&deep.join("far.png"), 4, 4, (1, 1, 1));
        assert!(!has_pictures(&dir.join("Deep")));
        // A folder that is not there has none either.
        assert!(!has_pictures(&dir.join("Nowhere")));
    }

    #[test]
    fn what_a_slideshow_cannot_show_does_not_use_up_the_looking_and_a_folder_too_big_to_look_through_is_taken_as_one_of_pictures() {
        let dir = scratch("folder-big");
        // A camera folder: raw files and sidecars come before the first picture. They used to count against the limit, and the folder was refused
        // as having no picture although it had (the limit of looked entries is 5 here, as 4000 was before).
        let camera = dir.join("Camera");
        fs::create_dir_all(&camera).unwrap();
        for number in 0..12 {
            fs::write(camera.join(format!("IMG_{number:04}.cr2")), b"raw").unwrap();
            fs::write(camera.join(format!("IMG_{number:04}.xmp")), b"sidecar").unwrap();
        }
        fs::write(camera.join("IMG_9999.jpg"), b"not read").unwrap();
        assert!(has_pictures_within(&camera, 5, 100), "files that cannot be shown are looked past");
        // Without a picture, the whole folder is looked through and the answer is no ...
        fs::remove_file(camera.join("IMG_9999.jpg")).unwrap();
        assert!(!has_pictures_within(&camera, 5, 100));
        // ... but when the looking is cut short at the most entries the answer is yes, whatever lies behind the cut: Windows shows what there is.
        assert!(has_pictures_within(&camera, 5, 23), "24 entries are more than 23");
        assert!(!has_pictures_within(&camera, 5, 24), "exactly the most is still looked through");
        // Folders are counted as they are found: three albums and room for two is too many to look through, and that is a yes as well.
        let albums = dir.join("Albums");
        for name in ["a", "b", "c"] {
            fs::create_dir_all(albums.join(name)).unwrap();
            fs::write(albums.join(name).join("one.txt"), b"not a picture").unwrap();
        }
        assert!(has_pictures_within(&albums, 2, 100));
        assert!(!has_pictures_within(&albums, 3, 100), "all three are looked into, and none has a picture");
        fs::write(albums.join("b").join("one.png"), b"not read").unwrap();
        assert!(has_pictures_within(&albums, 3, 100));
        // The real limits are those the lead decided on.
        assert_eq!((MOST_FOLDERS, MOST_LOOKED, MOST_DEPTH), (4000, 50_000, 3));
    }

    #[test]
    #[ignore = "makes a folder of fifty thousand files in the temporary folder (some seconds) and times the looking through it"]
    fn a_folder_of_the_most_entries_is_looked_through_in_a_moment() {
        let dir = scratch("folder-most");
        for number in 0..=MOST_LOOKED {
            fs::File::create(dir.join(format!("IMG_{number:06}.cr2"))).unwrap();
        }
        let begun = Instant::now();
        assert!(has_pictures(&dir), "more entries than the most: the answer is yes");
        let took = begun.elapsed();
        eprintln!("has_pictures over {} entries without a picture: {took:?}", MOST_LOOKED + 1);
        assert!(took < Duration::from_secs(2), "{took:?}");
    }

    #[test]
    fn a_slideshow_that_holds_one_folder_more_or_less_than_ours_is_not_ours() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("folder-more");
        let folder = slides(&dir);
        let elsewhere = dir.join("Elsewhere").to_string_lossy().into_owned();
        let record = Record { show: Some(slideshow_of(&folder)), ..Record::default() };
        let shown = desktop_with_slideshow(&dir, &slideshow_of(&folder));
        let held_by = |items: Vec<String>| {
            shown.stage.lock().unwrap().slideshow = Some(Slideshow { items, shuffle: true, every_ms: 60_000 });
            show_is_ours(&shown, &record)
        };
        assert!(held_by(vec![folder.clone()]));
        assert!(!held_by(vec![folder.clone(), elsewhere.clone()]), "ours plus one of theirs is not ours, and must never be replaced or dropped");
        assert!(!held_by(vec![elsewhere.clone(), folder.clone()]));
        assert!(!held_by(Vec::new()));
        // And the other way round: ours holding two, the desktop one of them.
        let two = Record { show: Some(Slideshow { items: vec![folder.clone(), elsewhere], shuffle: true, every_ms: 1 }), ..Record::default() };
        shown.stage.lock().unwrap().slideshow = Some(slideshow_of(&folder));
        assert!(!show_is_ours(&shown, &two));
    }

    #[test]
    fn a_slideshow_that_windows_does_not_take_is_not_taken_and_the_position_goes_back() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("folder-not-taken");
        let folder = slides(&dir);
        let (desktop, one, _two) = lived_in(&dir);
        desktop.stage.lock().unwrap().ignore_show = true;
        assert_eq!(set_folder_show(&desktop, &slideshow_of(&folder), Position::Fit), Err(NOT_TAKEN.to_owned()));
        let stage = desktop.stage.lock().unwrap();
        assert_eq!((stage.position, stage.slideshow.is_none()), (Position::Center, true), "how pictures lie is as the person had it");
        drop(stage);
        assert_eq!(desktop.shows(ONE), one.to_string_lossy());
    }

    #[test]
    fn what_a_slideshow_of_ours_replaced_comes_back_and_the_record_of_it_is_written_and_read() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("folder-back");
        let (copies, folder) = (dir.join("before"), slides(&dir));
        let (desktop, one, two) = lived_in(&dir);
        let before = remember(&desktop, &monitors(&desktop), &copies, Path::new(NO_PICTURES), 30).unwrap();
        set_folder_show(&desktop, &slideshow_of(&folder), Position::Fill).unwrap();
        let back = put_back(&desktop, &before, &copies).unwrap();
        assert_eq!((back.restored.len(), back.failed.len()), (2, 0));
        assert_eq!((desktop.shows(ONE), desktop.shows(TWO)), (one.to_string_lossy().into_owned(), two.to_string_lossy().into_owned()));
        let stage = desktop.stage.lock().unwrap();
        assert_eq!((stage.slideshow.is_none(), stage.kind, stage.position), (true, Some(0), Position::Center));
        drop(stage);
        // The record keeps the slideshow that was set, and a record written before there were any reads as having none.
        let path = dir.join("wallpaper.json");
        let record = Record { show: Some(slideshow_of(&folder)), before: Some(before), ..Record::default() };
        save_record(&path, &record).unwrap();
        assert_eq!(load_record(&path), Found::Ours(record));
        fs::write(&path, br#"{"wowos":"wallpaper","version":1,"before":null,"ours":[],"recent":[],"last":[]}"#).unwrap();
        assert_eq!(load_record(&path), Found::Ours(Record::default()));
    }

    fn desktop_with_slideshow(dir: &Path, show: &Slideshow) -> Pretend {
        let (desktop, _one, _two) = lived_in(dir);
        let mut stage = desktop.stage.lock().unwrap();
        stage.kind = Some(2);
        stage.slideshow = Some(show.clone());
        drop(stage);
        desktop
    }

    #[test]
    fn a_display_that_cannot_be_put_back_is_counted_and_the_others_are_not_held_up() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("partly");
        let copies = dir.join("before");
        let (desktop, one, two) = lived_in(&dir);
        let before = remember(&desktop, &monitors(&desktop), &copies, Path::new(NO_PICTURES), 20).unwrap();
        fs::remove_file(&one).unwrap();
        fs::remove_file(copies.join(before.displays[0].copy.as_ref().unwrap())).unwrap();
        let back = put_back(&desktop, &before, &copies).unwrap();
        assert_eq!((back.restored, back.failed), (vec![TWO.to_owned()], vec![ONE.to_owned()]));
        assert_eq!(desktop.shows(TWO), two.to_string_lossy());
    }

    /// Marks a file read-only, as a person or a program that guards pictures does.
    fn make_read_only(path: &Path) {
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(path, permissions).unwrap();
    }

    fn is_read_only(path: &Path) -> bool {
        fs::metadata(path).unwrap().permissions().readonly()
    }

    #[test]
    fn a_picture_that_is_read_only_is_copied_whole_and_the_copy_can_be_written_over_and_taken_away() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("read-only-copy");
        let copies = dir.join("before");
        let (desktop, one, two) = lived_in(&dir);
        make_read_only(&one);
        make_read_only(&two);
        // Both of the person's pictures are marked read-only, as `fs::copy` would carry the mark over to each copy.
        let before = remember(&desktop, &monitors(&desktop), &copies, Path::new(NO_PICTURES), 7000).expect("a read-only picture is copied like another");
        assert_eq!(before.displays.len(), 2);
        for (was, file) in before.displays.iter().zip([&one, &two]) {
            let copy = copies.join(was.copy.as_ref().unwrap());
            assert_eq!(fs::read(&copy).unwrap(), fs::read(file).unwrap(), "a copy of the very file");
            assert!(!is_read_only(&copy), "the copy is WowOS's own and carries no mark of the person's");
            assert!(is_read_only(file), "the person's own file is left as it was");
            fs::write(&copy, b"written over").unwrap();
            fs::remove_file(&copy).unwrap();
        }
        assert!(fs::read_dir(&copies).unwrap().next().is_none(), "nothing is left beside");
        // The whole round: the picture comes back from its copy when the original is gone, and the copy is tidied away afterwards.
        let before = remember(&desktop, &monitors(&desktop)[..1], &copies, Path::new(NO_PICTURES), 7001).unwrap();
        let original = fs::read(&one).unwrap();
        make_writable(&one);
        fs::remove_file(&one).unwrap();
        let ours = dir.join("0123456789abcdef.png");
        flat(&ours, 64, 40, (1, 1, 1));
        set_picture(&desktop, ONE, &ours, Position::Fill).unwrap();
        assert_eq!(put_back(&desktop, &before, &copies).unwrap().restored, [ONE]);
        assert_eq!(fs::read(desktop.shows(ONE)).unwrap(), original);
        tidy_copies(&copies, &HashSet::new(), &[], &before.displays);
        assert!(fs::read_dir(&copies).unwrap().next().is_none(), "and tidied away");
        make_writable(&two);
    }

    #[test]
    fn a_copy_that_an_earlier_try_left_beside_is_taken_away_even_when_it_is_read_only_and_none_is_left_after() {
        let dir = scratch("read-only-beside");
        let (from, to) = (dir.join("mine.jpg"), dir.join("a1-0.jpg"));
        fs::write(&from, b"the person's picture").unwrap();
        // What a try that was cut off, or that failed on the mark, leaves: the half copy, itself read-only.
        let beside = dir.join("a1-0.jpg.new");
        fs::write(&beside, b"half").unwrap();
        make_read_only(&beside);
        copy_flushed(&from, &to).expect("a copy that is in the way is not a reason to give up");
        assert_eq!(fs::read(&to).unwrap(), b"the person's picture");
        assert!(!beside.exists(), "and nothing is left beside");
        // And the same when the original itself is read-only, which is what made the copy in the way in the first place.
        make_read_only(&from);
        let again = dir.join("a1-1.jpg");
        copy_flushed(&from, &again).unwrap();
        assert!(!is_read_only(&again) && is_read_only(&from));
        fs::write(&again, b"x").unwrap();
        // A copy of that name that is there already and is read-only is replaced by the new one.
        make_read_only(&again);
        copy_flushed(&from, &again).expect("a copy that is read-only is replaced like another");
        assert_eq!(fs::read(&again).unwrap(), b"the person's picture");
        assert!(!is_read_only(&again) && !dir.join("a1-1.jpg.new").exists());
        make_writable(&from);
    }

    #[test]
    fn the_record_is_written_over_one_that_is_read_only_and_over_a_leftover_beside_it_that_is() {
        let dir = scratch("read-only-record");
        let path = dir.join("wallpaper.json");
        let mut record = Record::default();
        record.put(ONE, "0123456789abcdef.png");
        save_record(&path, &record).unwrap();
        // Something marks the record read-only, and a write that was cut off left its file beside it, marked too.
        let beside = path.with_extension("json.new");
        fs::write(&beside, b"{").unwrap();
        make_read_only(&path);
        make_read_only(&beside);
        record.put(TWO, "fedcba9876543210.png");
        save_record(&path, &record).expect("a record that WowOS keeps is WowOS's to write");
        assert_eq!(load_record(&path), Found::Ours(record));
        assert!(!beside.exists());
    }

    #[test]
    fn what_is_read_only_among_our_pictures_and_copies_is_tidied_away_like_the_rest() {
        let dir = scratch("read-only-tidy");
        let (kept, old) = ("00000000000000aa.png", "00000000000000bb.png");
        for name in [kept, old, "00000000000000cc.png.new"] {
            fs::write(dir.join(name), [0u8; 10]).unwrap();
            make_read_only(&dir.join(name));
        }
        assert_eq!(tidy(&dir, &HashSet::from([kept.to_owned()])), (1, 10));
        assert!(dir.join(kept).exists() && !dir.join(old).exists() && !dir.join("00000000000000cc.png.new").exists());
        make_writable(&dir.join(kept));
        let copies = dir.join("before");
        fs::create_dir(&copies).unwrap();
        fs::write(copies.join("a1-0.jpg"), b"x").unwrap();
        make_read_only(&copies.join("a1-0.jpg"));
        make_read_only(&dir.join(kept));
        let meta = fs::metadata(dir.join(kept)).unwrap();
        let (named, time) = (dir.join(kept).to_string_lossy().into_owned(), meta.modified().map_or(0, seconds));
        let known = Was { named, size: meta.len(), time, copy: Some("a1-0.jpg".to_owned()), ..Was::default() };
        tidy_copies(&copies, &HashSet::new(), &[], &[known]);
        assert!(!copies.join("a1-0.jpg").exists() && !dir.join("before (kept)").exists());
        make_writable(&dir.join(kept));
    }

    #[test]
    fn a_picture_saved_into_pictures_is_not_held_by_a_mark_of_the_folder_or_of_a_file_that_was_there() {
        let dir = scratch("read-only-album");
        let (folder, written) = (dir.join("Pictures").join("WowOS"), dir.join("written"));
        fs::create_dir_all(&written).unwrap();
        fs::create_dir_all(&folder).unwrap();
        // A file of that name that the person keeps read-only is not written over, and the next name is taken as for any other file.
        let mine = folder.join("Haze.png");
        fs::write(&mine, b"mine").unwrap();
        make_read_only(&mine);
        let finished = written.join("done.png");
        fs::write(&finished, b"ours").unwrap();
        let target = save_copy(&finished, &folder, "Haze.png").unwrap();
        assert_eq!(target, folder.join("Haze (2).png"));
        assert!(!is_read_only(&target), "what WowOS saves carries no mark");
        assert_eq!(fs::read(&mine).unwrap(), b"mine");
        make_writable(&mine);
    }

    #[test]
    fn a_copy_in_pictures_never_covers_a_file_and_takes_the_next_name() {
        let dir = scratch("save");
        let (folder, written) = (dir.join("Pictures").join("WowOS"), dir.join("written"));
        fs::create_dir_all(&written).unwrap();
        let name = "Haze blue dark 64x40 seed 1.png";
        let mut names = Vec::new();
        for n in 0..3u8 {
            let finished = written.join(format!("done{n}.png"));
            fs::write(&finished, [n; 10]).unwrap();
            let target = save_copy(&finished, &folder, name).unwrap();
            assert!(!finished.exists(), "moved, not copied");
            assert_eq!(fs::read(&target).unwrap(), [n; 10]);
            names.push(target.file_name().unwrap().to_string_lossy().into_owned());
        }
        assert_eq!(names, [name, "Haze blue dark 64x40 seed 1 (2).png", "Haze blue dark 64x40 seed 1 (3).png"]);
        // Something of the person's that has the very name is not touched either.
        fs::write(folder.join("Mine.png"), b"mine").unwrap();
        let finished = written.join("again.png");
        fs::write(&finished, b"ours").unwrap();
        assert_eq!(save_copy(&finished, &folder, "Mine.png").unwrap(), folder.join("Mine (2).png"));
        assert_eq!(fs::read(folder.join("Mine.png")).unwrap(), b"mine");
        assert_eq!(save_copy(&dir.join("not-there.png"), &folder, "Gone.png"), Err("wallpaper:save-failed".to_owned()));
    }

    #[test]
    fn tidying_takes_only_our_own_pictures_in_our_own_folder_and_never_what_is_kept() {
        let dir = scratch("tidy");
        let kept = "00000000000000aa.png";
        let files = [kept, "00000000000000bb.png", "00000000000000cc.jpg", "00000000000000dd.png.new", "holiday.png", "notes.txt", "00000000000000ee.png.bak"];
        for name in files {
            fs::write(dir.join(name), [0u8; 100]).unwrap();
        }
        fs::create_dir(dir.join("0123456789abcdef.png")).unwrap();
        fs::create_dir(dir.join("before")).unwrap();
        fs::write(dir.join("before").join("00000000000000ff.png"), b"copy").unwrap();
        let (left, bytes) = tidy(&dir, &HashSet::from([kept.to_owned()]));
        assert_eq!((left, bytes), (1, 100));
        let remaining: HashSet<String> = fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(
            remaining,
            [kept, "holiday.png", "notes.txt", "00000000000000ee.png.bak", "0123456789abcdef.png", "before"].map(str::to_owned).into_iter().collect()
        );
        assert!(dir.join("before").join("00000000000000ff.png").exists(), "the folders inside are not looked into");
        assert_eq!(tidy(&dir.join("not-there"), &HashSet::new()), (0, 0));
    }

    #[test]
    fn a_copy_that_nobody_needs_is_deleted_only_when_its_original_is_still_there() {
        let root = scratch("tidy-copies");
        let (dir, kept) = (root.join("before"), root.join("before (kept)"));
        fs::create_dir_all(&dir).unwrap();
        let known = |name: &str| {
            let original = root.join(format!("original of {name}"));
            fs::write(&original, name).unwrap();
            let meta = fs::metadata(&original).unwrap();
            let (size, time) = (meta.len(), meta.modified().map_or(0, seconds));
            Was { named: original.to_string_lossy().into_owned(), size, time, copy: Some(name.to_owned()), ..Was::default() }
        };
        let known = ["there.jpg", "gone.jpg", "changed.jpg", "keep.jpg"].map(known);
        fs::remove_file(&known[1].named).unwrap();
        fs::write(&known[2].named, "something else by now").unwrap();
        for round in 0..2 {
            for name in ["keep.jpg", "shown.jpg", "there.jpg", "gone.jpg", "changed.jpg", "unknown.jpg", "half.jpg.new"] {
                fs::write(dir.join(name), name).unwrap();
            }
            tidy_copies(&dir, &HashSet::from(["keep.jpg".to_owned()]), &[dir.join("SHOWN.JPG").to_string_lossy().into_owned()], &known);
            let names = |folder: &Path| {
                let mut names: Vec<String> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
                names.sort();
                names
            };
            assert_eq!(names(&dir), ["keep.jpg", "shown.jpg"]);
            assert_eq!(names(&kept), ["changed.jpg", "gone.jpg", "unknown.jpg"], "round {round}: the only copy left of a picture is not deleted, nor kept twice");
        }
        // Another picture that has the name of one that is kept already takes the next name.
        fs::write(dir.join("gone.jpg"), "a third picture").unwrap();
        tidy_copies(&dir, &HashSet::from(["keep.jpg".to_owned(), "shown.jpg".to_owned()]), &[], &known);
        assert_eq!(fs::read_to_string(kept.join("gone.jpg")).unwrap(), "gone.jpg");
        assert_eq!(fs::read_to_string(kept.join("gone-2.jpg")).unwrap(), "a third picture");
        // What may be the only copy left of a picture: all that was kept, and of the others the one whose original is not there as it was.
        fs::write(dir.join("changed.jpg"), "changed.jpg").unwrap();
        fs::write(dir.join("half.jpg.new"), "h").unwrap();
        let expected = [dir.join("changed.jpg"), dir.join("shown.jpg"), kept.join("changed.jpg"), kept.join("gone-2.jpg"), kept.join("gone.jpg"), kept.join("unknown.jpg")];
        let left = copies_left(&dir, &known);
        assert_eq!(left.iter().collect::<HashSet<_>>(), expected.iter().collect::<HashSet<_>>(), "not keep.jpg, whose original is there");
        assert_eq!(copies_left(&root.join("never made"), &known), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_hung_explorer_makes_a_call_wait_in_the_stand_in_only_as_long_as_it_is_told() {
        let desktop = desktop();
        desktop.stage.lock().unwrap().hang = Some(Duration::from_millis(60));
        let started = Instant::now();
        assert!(desktop.monitors().is_ok());
        assert!(started.elapsed() >= Duration::from_millis(60));
    }

    /// Reads the real desktop and changes nothing: what Explorer says each display shows, how Windows keeps its own copy of it, whose it is, and a
    /// record of it in a folder of the test's own. For whoever changes how Windows is asked. Run alone:
    /// `cargo test -p wowos-shell -- --ignored --nocapture the_real_desktop_is_only_read`
    #[test]
    #[ignore = "asks Explorer about the real desktop and copies the picture on it into the temporary folder; changes nothing"]
    fn the_real_desktop_is_only_read() {
        let _com = ComGuard::apartment();
        let dir = scratch("read-only");
        let desktop = Explorer::open().expect("Explorer");
        let found = desktop.monitors().unwrap();
        assert!(!found.is_empty(), "Explorer lists no display");
        println!("kind {:?}, position {:?}, colour {:?}, slideshow {:?}", desktop.kind(), desktop.position(), desktop.colour(), desktop.slideshow().map(|show| show.map(|show| (show.items.len(), show.shuffle, show.every_ms))));
        for (index, monitor) in found.iter().enumerate() {
            let named = desktop.named(&monitor.id).unwrap();
            let copy = desktop.own_copy(&monitor.id, &named);
            println!(
                "display {index}: {}x{} at {},{}; names a {} ({}); Windows' own copy: {:?}; shows (to an empty folder): {:?}",
                monitor.bounds.width(),
                monitor.bounds.height(),
                monitor.bounds.left,
                monitor.bounds.top,
                if named.is_empty() { "no picture" } else if Path::new(&named).is_file() { "file that is there" } else { "file that is gone" },
                named.rsplit('\\').next().unwrap_or(""),
                copy.as_ref().map(|copy| (copy.file_name().map(|name| name.to_string_lossy().into_owned()), fs::metadata(copy).map(|meta| meta.len()).ok())),
                shows(&desktop, &monitor.id, &named, &dir.join("wallpapers"), None),
            );
            assert!(copy.as_ref().is_none_or(|copy| copy.is_file()));
            assert_eq!(monitor_for(&found, monitor.bounds).map(|same| &same.id), Some(&monitor.id));
        }
        let before = remember(&desktop, &found, &dir.join("before"), Path::new(NO_PICTURES), now()).unwrap();
        for was in &before.displays {
            let copy = dir.join("before").join(was.copy.as_deref().unwrap_or("none"));
            println!("record: size {} time {} copy {:?} ({} bytes)", was.size, was.time, was.copy, fs::metadata(&copy).map(|meta| meta.len()).unwrap_or(0));
            assert!(was.named.is_empty() || copy.is_file(), "a copy was made of every picture");
        }
    }

    /// For the lead, and only when the person has said yes: sets a real picture on the real desktop, reads back what Windows made of it (whether
    /// its own copy is a PNG or a JPEG, and its size) and puts the old one back from a record. It does nothing at all unless
    /// `WOWOS_MAY_SET_WALLPAPER=1` stands in the environment. Run alone:
    /// `WOWOS_MAY_SET_WALLPAPER=1 cargo test -p wowos-shell -- --ignored --nocapture the_real_desktop`
    #[test]
    #[ignore = "sets the real wallpaper, and only with WOWOS_MAY_SET_WALLPAPER=1"]
    fn the_real_desktop_takes_a_picture_and_gives_the_old_one_back() {
        if std::env::var("WOWOS_MAY_SET_WALLPAPER").as_deref() != Ok("1") {
            println!("WOWOS_MAY_SET_WALLPAPER=1 is not set: nothing is done");
            return;
        }
        let _com = ComGuard::apartment();
        let dir = scratch("real");
        let desktop = Explorer::open().unwrap();
        let found = desktop.monitors().unwrap();
        let main = found.first().expect("a display");
        let (width, height) = (main.bounds.width() as u32, main.bounds.height() as u32);
        let before = remember(&desktop, &found[..1], &dir.join("before"), Path::new(NO_PICTURES), now()).unwrap();
        println!("before: {:?} {:?}", before.kind, before.displays.iter().map(|was| (was.size, was.copy.is_some())).collect::<Vec<_>>());
        let picture = dir.join("0123456789abcdef.png");
        halves(&picture, width, height, (30, 80, 170), (220, 190, 120));
        set_picture(&desktop, &main.id, &picture, Position::Fill).unwrap();
        // Windows makes its copy a moment later.
        std::thread::sleep(Duration::from_secs(2));
        let copy = desktop.own_copy(&main.id, &picture.to_string_lossy()).expect("Windows' own copy");
        let bytes = fs::read(&copy).unwrap();
        let kind = if bytes.starts_with(b"\x89PNG") { "PNG" } else if bytes.starts_with(&[0xff, 0xd8]) { "JPEG" } else { "something else" };
        let (copy_width, copy_height) = imaging::dimensions(&copy.to_string_lossy()).unwrap();
        println!("Windows' copy: {kind}, {copy_width}x{copy_height}, {} bytes (the display is {width}x{height})", bytes.len());
        let back = put_back(&desktop, &before, &dir.join("before")).unwrap();
        println!("put back: {back:?}");
        assert!(back.failed.is_empty());
    }
}
