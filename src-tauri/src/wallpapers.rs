//! Wallpapers drawn by WowOS: the worker that draws and sets them, the record that lets the old one come back, saving a copy, the small
//! pictures the Settings page shows, and the commands of its Wallpaper page.
//!
//! What stands between this file and the person's desktop. Three locks, all closed unless a development build is told otherwise: safe mode
//! refuses, a profile folder (`WOWOS_PROFILE`) skips, and `WOWOS_DRY` only says what would have been done; and a pretend display is never
//! set. A development build with `WOWOS_MAY_SET_WALLPAPER=1` opens the first two and nothing else (`WOWOS_DRY` still wins): it is how the
//! lead tries the finished program once, with a folder of its own for everything it keeps. Whatever acts goes through `wowos_shell::wallpaper_change`,
//! whose calls are named in the dry-switch test of `commands.rs` and are made as `wallpaper_change::set_picture(` and so on, with the
//! module name in front and after `dry::would(` in the same function.
//!
//! Who does what, and who waits. The commands run on the main thread and the look thread calls [`Wallpapers::tick`] every second, so neither
//! asks Windows anything and neither waits: they write a wish into a small table under a lock, and a worker thread, which is there only while
//! there is a wish, does the rest. Every call into Explorer is made on that thread. When Explorer does not answer, the worker is stuck and
//! nothing else is: after [`slots::GIVEN_UP`] its place is given up and the next wish starts another (the places are those of `slots.rs`).
//!
//! A change, in order: the pictures that are wanted are drawn (a file named by the key of its order, so that none is drawn twice, written
//! beside and renamed); what the displays show is copied into the record and the record flushed, for each display that shows something
//! that is not ours; then each display is set, held to what Explorer says afterwards, and the record notes it at once, before anything may stop the
//! pass. A person's click waits 0.4 s, and of a run of them only the newest is drawn. By itself (dark mode, a display that comes, goes or turns) a
//! change waits two seconds for Windows to finish what it began (a theme turns dark mode and the picture together), and a display is changed only
//! while it shows our picture, by its path or, for a copy that another program has put up, by its look, as Explorer says right before the set;
//! another picture stays, and the page says so. A record that cannot be read is neither made anew over nor tidied away with its copies.
//! Putting back happens when `wallpaper.source` goes from drawn to windows however that comes, and for the button; never at a start or on quit.

use std::collections::HashSet;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use wowos_paint::{Design, Order, Painted, Palette, Picture as Painting};
use wowos_shell::com::ComGuard;
use wowos_shell::geometry::PxRect;
use wowos_shell::imaging::{self, Format, Image, RowWriter};
use wowos_shell::model::{
    SEEDS, Scheme, WallpaperChange, WallpaperDesign, WallpaperDisplays, WallpaperEvery, WallpaperFit, WallpaperPalette, WallpaperScheme, WallpaperSettings,
    WallpaperSource,
};
use wowos_shell::settings;
use wowos_shell::wallpaper::Position;
use wowos_shell::wallpaper_change::{self, Desktop, Explorer, Found, Monitor, Record, Shows, Slideshow, Was};
use serde::{Deserialize, Serialize};
use tauri::Emitter;

use crate::commands;
use crate::dry;
use crate::options::Mode;
use crate::slots::{self, Held, Slots};
use crate::store::{Shared, lock};

/// The event that tells the Settings window the wallpaper's page has changed: its payload is the whole [`WallpaperInfo`].
pub const CHANGED: &str = "wallpaper://changed";

/// The scheme of the small pictures, and the label of the only window that is served them.
pub const SCHEME: &str = "paint";
pub const WINDOW: &str = "settings";

/// How the desktop stands as far as WowOS's own picture goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Nothing is being done.
    #[default]
    Idle,
    /// A picture is being drawn or set.
    Drawing,
    /// WowOS is to draw the wallpaper but the person has chosen another one, which stays.
    Other,
    /// The last change was refused or failed: no record could be made, a disk is full, Windows did not take the file.
    Refused,
    /// Safe mode, or a profile folder: nothing is set. Saving a copy still works.
    Safe,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Idle => "idle",
            State::Drawing => "drawing",
            State::Other => "other",
            State::Refused => "refused",
            State::Safe => "safe",
        }
    }
}

/// Why a change of the folder's pictures was refused, when the person can mend it: the page says so in words of its own, and the refusal is
/// `State::Refused` all the same. Nothing was changed on the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Problem {
    /// The folder is not there, or none was chosen that can be found.
    Gone,
    /// There is no picture in the folder that Windows would show.
    Empty,
}

/// The size a copy of a picture is saved at: this display's, or one of the sizes of a screen of that name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveSize {
    #[serde(rename = "display")]
    Display,
    #[serde(rename = "4k")]
    K4,
    #[serde(rename = "5k")]
    K5,
    #[serde(rename = "6k")]
    K6,
    #[serde(rename = "8k")]
    K8,
}

impl SaveSize {
    /// The pixels of a copy: the display's own, or the named screen, turned to stand upright for a display that does.
    fn pixels(self, display: (u32, u32)) -> (u32, u32) {
        let (width, height) = match self {
            SaveSize::Display => return display,
            SaveSize::K4 => (3840, 2160),
            SaveSize::K5 => (5120, 2880),
            SaveSize::K6 => (6144, 3456),
            SaveSize::K8 => (7680, 4320),
        };
        if display.1 > display.0 { (height, width) } else { (width, height) }
    }
}

/// A set of colours of a design, as five colours for each of the light and the dark picture, written `#rrggbb`, for small discs.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PaletteEntry {
    pub id: String,
    pub light: Vec<String>,
    pub dark: Vec<String>,
}

/// A design that may be chosen, with its sets of colours. Only designs that are offered are listed.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DesignEntry {
    pub id: String,
    pub palettes: Vec<PaletteEntry>,
}

/// A display, in the order of the list that `/now/<number>` counts from 0 in, and whether the picture on it is WowOS's.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DisplayEntry {
    pub width: u32,
    pub height: u32,
    pub ours: bool,
}

/// One of the pictures that were put on the desktop before, to go back to: the words and numbers that make it again.
pub use wowos_shell::wallpaper_change::Made;

/// A copy of a picture that is being written.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Saving {
    pub size: SaveSize,
    /// From 0 to 1.
    pub done: f64,
}

/// Everything the Wallpaper page shows that the settings do not say. A path is never in it: a folder is told by its name, a file that was
/// saved by its name.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperInfo {
    pub designs: Vec<DesignEntry>,
    pub displays: Vec<DisplayEntry>,
    pub state: State,
    /// The name, and never the place, of the folder that the person chose pictures from; none while none was chosen.
    pub folder: Option<String>,
    /// Why the last change of the folder's pictures was refused, when it was because of the folder; none otherwise and as soon as a change goes through.
    pub problem: Option<Problem>,
    /// There is a record of what was there before, and so `restore_wallpaper` has something to put back.
    pub can_restore: bool,
    /// The background that was there before was Windows Spotlight, and it is not back: while WowOS's picture is up its daily pictures have
    /// stopped, and what is put back is the one picture it showed. Windows Spotlight itself is switched on again in Windows Settings, which
    /// WowOS cannot do for the person. Stays true after the putting back, until WowOS puts up another picture.
    pub spotlight: bool,
    /// At most eight, the newest first.
    pub last: Vec<Made>,
    pub saving: Option<Saving>,
    /// The name of the file that was saved last.
    pub saved: Option<String>,
}

/// A small picture for the page, and whether the browser may keep it (`max-age=600`) or must ask again (`no-store`).
pub struct Picture {
    pub bytes: Vec<u8>,
    pub keep: bool,
}

/// How a small picture is handed back: at once or later, from any thread; none is a picture that cannot be had.
pub type Reply = Box<dyn FnOnce(Option<Picture>) + Send>;

/// What an address of the scheme `paint` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// A design in a set of colours, as the settings would draw it, to the size given: `/<design>/<palette>/<light|dark>/<seed>?w=&h=&hue=`.
    Design { design: String, palette: String, dark: bool, seed: u32, width: u32, height: u32, hue: i32 },
    /// What a display shows now, by its place in `WallpaperInfo::displays`, while it shows WowOS's picture: `/now/<number>`, and the size in `w`
    /// and `h`. It comes from what the worker saw the last time it looked, and never asks Windows.
    Now { display: usize, width: u32, height: u32 },
}

/// The longest side of a small picture.
pub const MOST_PIXELS: u32 = 640;

/// Reads an address of the scheme `paint`: the path without its first slash and the query, as the toolkit gives them. Words are lower
/// case letters; a seed outside the range is brought into it; the size is brought to 1..=640 on each side, as is the hue to -180..=180. An
/// address that does not read is none, and a picture is not made for it.
pub fn ask_of(path: &str, query: Option<&str>) -> Option<Ask> {
    let number = |key: &str| query?.split('&').find_map(|pair| pair.strip_prefix(key)?.strip_prefix('=')?.parse::<i64>().ok());
    let side = |key: &str| number(key).map(|pixels| pixels.clamp(1, i64::from(MOST_PIXELS)) as u32);
    let word = |text: &str| (!text.is_empty() && text.len() <= 16 && text.bytes().all(|byte| byte.is_ascii_lowercase())).then(|| text.to_owned());
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match parts.as_slice() {
        ["now", display] => Some(Ask::Now { display: display.parse().ok()?, width: side("w")?, height: side("h")? }),
        [design, palette, scheme, seed] => Some(Ask::Design {
            design: word(design)?,
            palette: word(palette)?,
            dark: match *scheme {
                "dark" => true,
                "light" => false,
                _ => return None,
            },
            seed: seed.parse::<i64>().ok()?.clamp(i64::from(*SEEDS.start()), i64::from(*SEEDS.end())) as u32,
            width: side("w")?,
            height: side("h")?,
            hue: number("hue").unwrap_or(0).clamp(-180, 180) as i32,
        }),
        _ => None,
    }
}

/// The seed after `seed`, for Another One: another one in the range, whatever the number that comes in, the same for the same one, and
/// not the one next to it, so that two pictures after each other are not alike.
pub fn next_seed(seed: u32) -> u32 {
    let most = u64::from(*SEEDS.end());
    let next = ((u64::from(seed) * 48_271 + 11) % most) as u32 + *SEEDS.start();
    if next == seed { seed % *SEEDS.end() + *SEEDS.start() } else { next }
}

// What the worker needs from the program ----------------------------------------------------------------------------------------------

/// A display of the program, as far as a wallpaper cares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub id: String,
    pub bounds: PxRect,
    /// Exists only in a file of a test: Windows knows nothing of it, so it is never set.
    pub pretend: bool,
}

impl Place {
    fn size(&self) -> (u32, u32) {
        (self.bounds.width().max(1) as u32, self.bounds.height().max(1) as u32)
    }
}

/// What stands between the program and the desktop. Safe mode refuses, a profile folder skips, and the development switch opens both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Locks {
    pub safe: bool,
    pub profile: bool,
    pub may: bool,
}

/// Whether a development build has been told, with the word `1`, that it may set wallpapers although it is in safe mode or has a profile folder.
/// A release build never reads the variable.
fn may_set() -> bool {
    cfg!(debug_assertions) && std::env::var("WOWOS_MAY_SET_WALLPAPER").as_deref() == Ok("1")
}

impl Locks {
    fn now(safe: bool) -> Locks {
        Locks { safe, profile: settings::profile_in_use(), may: may_set() }
    }

    /// Nothing is set, put back or looked into.
    pub fn closed(self) -> bool {
        !self.may && (self.safe || self.profile)
    }
}

/// Where what is kept lies: the record, the pictures that are shown, the copies of what was there before, and what is being saved.
#[derive(Clone, Debug)]
pub struct Places {
    pub record: PathBuf,
    pub pictures: PathBuf,
    pub copies: PathBuf,
    pub saving: PathBuf,
    /// Where copies are saved for the person. A picture that a display shows from here was put there by the person, however much it looks like the one
    /// of ours that was up.
    pub album: Option<PathBuf>,
}

impl Places {
    pub fn under(data: &Path) -> Places {
        let pictures = data.join("wallpapers");
        Places { record: data.join("wallpaper.json"), copies: pictures.join("before"), saving: pictures.join("saving"), pictures, album: None }
    }

    /// The program's own folder: the profile's when there is one.
    fn real() -> Places {
        Places { album: album(), ..Places::under(&settings::local_dir()) }
    }

    /// The file of ours to compare what a display shows with: none when the person has chosen one of the saved copies.
    fn to_compare(&self, named: &str, file: &str) -> Option<PathBuf> {
        let folder = Path::new(named).parent().map(|folder| folder.to_string_lossy().into_owned());
        let saved = self.album.as_ref().zip(folder).is_some_and(|(album, folder)| wallpaper_change::same_path(&folder, &album.to_string_lossy()));
        (!saved).then(|| self.pictures.join(file))
    }
}

/// The folder that copies are saved into: Pictures\WowOS, and under a profile folder one inside it.
fn album() -> Option<PathBuf> {
    let profile = std::env::var_os("WOWOS_PROFILE").filter(|folder| !folder.is_empty());
    let base = match profile {
        Some(folder) => PathBuf::from(folder).join("Pictures"),
        None => wallpaper_change::pictures_folder()?,
    };
    Some(base.join("WowOS"))
}

/// The program as the worker sees it. The real one is `Live`; the tests have one of their own and a pretend desktop.
pub trait Host: Send + Sync + 'static {
    fn settings(&self) -> WallpaperSettings;
    /// Whether Windows is in dark mode.
    fn dark(&self) -> bool;
    /// The displays, the main one first.
    fn displays(&self) -> Vec<Place>;
    fn locks(&self) -> Locks;
    fn places(&self) -> Places;
    /// Explorer, made on the calling thread, which has COM.
    fn desktop(&self) -> Result<Box<dyn Desktop>, String>;
    /// A program fills the display, or Windows saves energy: no time to draw by itself.
    fn busy(&self) -> bool;
    /// Where copies are saved.
    fn album(&self) -> Option<PathBuf>;
    /// The page is told, whole.
    fn told(&self, info: &WallpaperInfo);
    /// The look thread is asked to read the wallpaper again now.
    fn poke(&self);
    /// Shows a file in its folder.
    fn show(&self, file: &Path);
    /// The date on the person's clock, as the number that `wallpaper_change::today` makes of it.
    fn today(&self) -> u32;
    /// The folder of pictures that the person chose for the wallpaper, if one was.
    fn folder(&self) -> Option<PathBuf>;
}

struct Live(Arc<Shared>);

impl Host for Live {
    fn settings(&self) -> WallpaperSettings {
        self.0.wallpaper_settings()
    }

    fn dark(&self) -> bool {
        self.0.theme() == Scheme::Dark
    }

    fn displays(&self) -> Vec<Place> {
        let screens = lock(&self.0.screens);
        let place = |screen: &crate::screens::Screen| Place { id: screen.display.id.clone(), bounds: screen.display.bounds, pretend: screen.display.is_pretend() };
        screens.all().iter().map(place).collect()
    }

    fn locks(&self) -> Locks {
        Locks::now(self.0.options.mode == Mode::Safe)
    }

    fn places(&self) -> Places {
        Places::real()
    }

    fn desktop(&self) -> Result<Box<dyn Desktop>, String> {
        Ok(Box::new(Explorer::open()?))
    }

    fn busy(&self) -> bool {
        wallpaper_change::screen_is_busy() || wallpaper_change::energy_saver_is_on()
    }

    fn album(&self) -> Option<PathBuf> {
        album()
    }

    fn told(&self, info: &WallpaperInfo) {
        let _ = self.0.app.emit_to(WINDOW, CHANGED, info);
    }

    fn poke(&self) {
        self.0.nudge.poke();
    }

    fn show(&self, file: &Path) {
        let file = file.to_path_buf();
        let _ = thread::Builder::new().name("wowos-wallpaper-show".into()).spawn(move || {
            let _com = ComGuard::apartment();
            if dry::would("show a saved picture in its folder") {
                return;
            }
            if let Err(code) = wallpaper_change::show_in_folder(&file) {
                log::warn!("wallpaper: showing the saved picture failed: {code}");
            }
        });
    }

    fn today(&self) -> u32 {
        wallpaper_change::today()
    }

    fn folder(&self) -> Option<PathBuf> {
        self.0.wallpaper_folder.get().map(PathBuf::from)
    }
}

// What is wanted, and how it is drawn --------------------------------------------------------------------------------------------------

/// Whether a design may be drawn and shown: the painter says that it is offered, or a development build has been told with `WOWOS_ALL_DESIGNS=1`
/// to take all of them, which is how a design that is not offered yet is looked at in the program. A release build never reads the variable.
fn may_show(info: &wowos_paint::DesignInfo) -> bool {
    info.offered || (cfg!(debug_assertions) && std::env::var("WOWOS_ALL_DESIGNS").as_deref() == Ok("1"))
}

/// The designs that may be shown, as the painter lists them.
fn shown_designs() -> impl Iterator<Item = &'static wowos_paint::DesignInfo> {
    wowos_paint::designs().iter().filter(|info| may_show(info))
}

/// The painter's design for a word of the settings. One that may not be shown yet is drawn as the first, as a design the table does not know
/// would be, and so is `any`, which `resolved` has taken apart before this is asked.
fn design_of(design: WallpaperDesign) -> Design {
    let wanted = match design {
        WallpaperDesign::Haze | WallpaperDesign::Any => Design::Haze,
        WallpaperDesign::Ridges => Design::Ridges,
        WallpaperDesign::Silk => Design::Silk,
        WallpaperDesign::Paper => Design::Paper,
        WallpaperDesign::Ribbons => Design::Ribbons,
        WallpaperDesign::Night => Design::Night,
        WallpaperDesign::Shallows => Design::Shallows,
        WallpaperDesign::Sands => Design::Sands,
    };
    if shown_designs().any(|info| info.design == wanted) { wanted } else { Design::Haze }
}

fn palette_of(palette: WallpaperPalette) -> Palette {
    match palette {
        WallpaperPalette::Blue => Palette::Blue,
        WallpaperPalette::Green => Palette::Green,
        WallpaperPalette::Rose => Palette::Rose,
        WallpaperPalette::Violet => Palette::Violet,
        WallpaperPalette::Graphite => Palette::Graphite,
        WallpaperPalette::Sand => Palette::Sand,
    }
}

/// The word of the design that goes into the list of pictures that were made: `any` stays `any`, as it was chosen, and a design that may not be shown
/// yet is the one that was drawn in its place.
fn design_word(settings: &WallpaperSettings) -> &'static str {
    if settings.design == WallpaperDesign::Any { "any" } else { design_of(settings.design).word() }
}

/// The name of a folder, and never its place: its last part, or for the top of a drive the drive's name.
fn name_of(folder: &Path) -> Option<String> {
    let text = |part: &std::ffi::OsStr| part.to_string_lossy().trim_start_matches(r"\\?\").trim_end_matches(['\\', '/']).to_owned();
    let name = folder.file_name().map(text).or_else(|| folder.components().next().map(|first| text(first.as_os_str())));
    name.filter(|name| !name.is_empty())
}

/// Whether the picture is the dark one: always one of them, or as Windows is.
fn dark_of(scheme: WallpaperScheme, windows_is_dark: bool) -> bool {
    match scheme {
        WallpaperScheme::Theme => windows_is_dark,
        WallpaperScheme::Light => false,
        WallpaperScheme::Dark => true,
    }
}

/// Two numbers into one, the same on every computer and in every run (a finalizer of the kind that mixes all bits): what makes the picture of
/// a day, of a display, and the design of `any`, out of the seed that the person chose.
fn mix(seed: u32, with: u32) -> u32 {
    let mut hash = seed ^ with.wrapping_mul(0x9e37_79b9).rotate_left(15);
    hash = (hash ^ (hash >> 16)).wrapping_mul(0x85eb_ca6b);
    hash = (hash ^ (hash >> 13)).wrapping_mul(0xc2b2_ae35);
    hash ^ (hash >> 16)
}

/// The seed a picture is drawn with. What the person chose is the picture of the cards on the page, and of the main display; a new one by day is
/// that mixed with the date, and a display of its own beyond the main one is that mixed with its place in the list of displays. The same date and
/// the same display give the same picture, whenever and as often as it is drawn.
fn seed_of(settings: &WallpaperSettings, today: u32, display: usize) -> u32 {
    let mut seed = settings.seed;
    if settings.change == WallpaperChange::Day {
        seed = mix(seed, today);
    }
    if settings.displays == WallpaperDisplays::Own && display > 0 {
        seed = mix(seed, display as u32);
    }
    seed
}

/// What is drawn for a display: the design after `any` is taken apart, the set the person chose, and the seed. `any` is one of the designs that may
/// be shown, taken by the seed that this picture has, so that every new picture is another design and the same one is the same. The set stays the
/// person's, as the colours row says: a design that lacks it is drawn in its first, which the painter does.
fn resolved(settings: &WallpaperSettings, today: u32, display: usize) -> (Design, Palette, u32) {
    let seed = seed_of(settings, today, display);
    if settings.design != WallpaperDesign::Any {
        return (design_of(settings.design), palette_of(settings.palette), seed);
    }
    let designs: Vec<&wowos_paint::DesignInfo> = shown_designs().collect();
    let pick = mix(seed, 0x414e_59);
    let design = designs.get(pick as usize % designs.len().max(1)).map_or(Design::Haze, |info| info.design);
    (design, palette_of(settings.palette), seed)
}

fn order_for(settings: &WallpaperSettings, dark: bool, (width, height): (u32, u32), today: u32, display: usize) -> Order {
    let (design, palette, seed) = resolved(settings, today, display);
    Order { design, palette, dark, seed, hue: settings.hue.clamp(-180, 180) as i16, width, height }
}

/// How long a picture of a folder stays: Windows' slideshow is told in milliseconds.
fn every_ms(every: WallpaperEvery) -> u32 {
    match every {
        WallpaperEvery::HalfHour => 30 * 60 * 1000,
        WallpaperEvery::Hour => 60 * 60 * 1000,
        WallpaperEvery::Day => 24 * 60 * 60 * 1000,
    }
}

/// The pictures of a display over this many pixels are JPEG, at .97 and with full colour: very large copies that Windows makes of a PNG are
/// said to turn black. Everything below is a PNG, which Windows keeps as one.
const MOST_PNG_PIXELS: u64 = 16_000_000;

/// A saved copy is a PNG up to 4K and a JPEG above it.
const MOST_SAVED_PNG_PIXELS: u64 = 3840 * 2160;

fn extension_of(width: u32, height: u32, most: u64) -> &'static str {
    if u64::from(width) * u64::from(height) > most { "jpg" } else { "png" }
}

/// The side of a picture as the painter will draw it.
fn drawn_size(order: &Order) -> (u32, u32) {
    (order.width.clamp(1, wowos_paint::MAX_SIDE), order.height.clamp(1, wowos_paint::MAX_SIDE))
}

/// The name of the file of an order: its key, so that the same order is never drawn twice, and the kind of file.
fn file_name(order: &Order) -> String {
    let (width, height) = drawn_size(order);
    format!("{:016x}.{}", order.key(), extension_of(width, height, MOST_PNG_PIXELS))
}

/// What a pass was drawn for: when it is the same again, nothing is to be done.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Want {
    design: WallpaperDesign,
    palette: WallpaperPalette,
    dark: bool,
    seed: u32,
    hue: i32,
    displays: WallpaperDisplays,
    /// The date, while a new picture comes every day, so that midnight makes this differ; else 0.
    day: u32,
    screens: Vec<(String, u32, u32)>,
}

impl Want {
    fn of(settings: &WallpaperSettings, dark: bool, real: &[(usize, Place)], today: u32) -> Want {
        let screens = real.iter().map(|(_, place)| (place.id.clone(), place.size().0, place.size().1)).collect();
        let day = if settings.change == WallpaperChange::Day { today } else { 0 };
        Want { design: settings.design, palette: settings.palette, dark, seed: settings.seed, hue: settings.hue, displays: settings.displays, day, screens }
    }
}

/// How an error of Windows' encoder is told: a full disk has a word of its own.
fn code_of(error: &windows::core::Error) -> String {
    // HRESULT_FROM_WIN32 of ERROR_DISK_FULL and ERROR_HANDLE_DISK_FULL.
    if matches!(error.code().0 as u32, 0x8007_0070 | 0x8007_0027) { wallpaper_change::DISK_FULL.to_owned() } else { "wallpaper:draw-failed".to_owned() }
}

/// Why a job ended before its end.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    /// A newer wish, the end of the program, or a stopped save: nothing is wrong.
    Cancelled,
    /// A code word for what went wrong.
    Failed(String),
}

/// How many drawing threads: all but one of the cores, and no more than eight.
fn threads() -> usize {
    thread::available_parallelism().map_or(2, |cores| cores.get().saturating_sub(1).clamp(1, 8))
}

/// Draws an order into a file, strip by strip, so that a picture of 8K is never held whole. `cancelled` is asked before each strip; a
/// job that is stopped or fails leaves no file. `progress` is told how far it is, from 0 to 1.
fn paint_to(order: &Order, target: &Path, most_png: u64, cancelled: &dyn Fn() -> bool, progress: &mut dyn FnMut(f64)) -> Result<(), Stop> {
    let picture = Painting::new(order);
    let (width, height) = (picture.width(), picture.height());
    let format = if extension_of(width, height, most_png) == "jpg" { Format::Jpeg } else { Format::Png };
    let mut writer = RowWriter::create(target, format, width, height, 0.97).map_err(|error| Stop::Failed(code_of(&error)))?;
    let mut failed = None;
    let painted = picture.paint_with(threads(), 32, &wallpaper_change::lower_priority, |strip| {
        if cancelled() {
            return ControlFlow::Break(());
        }
        if let Err(error) = writer.rows(strip.bytes) {
            failed = Some(code_of(&error));
            return ControlFlow::Break(());
        }
        progress(f64::from(strip.first + strip.rows) / f64::from(height));
        ControlFlow::Continue(())
    });
    if let Some(code) = failed {
        return Err(Stop::Failed(code));
    }
    if painted == Painted::Stopped {
        return Err(Stop::Cancelled);
    }
    writer.finish().map_err(|error| Stop::Failed(code_of(&error)))
}

/// Rows from the painter, blue first, as a JPEG for a page.
fn jpeg(bgr: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut image = Image::new(width, height);
    for (pixel, rgb) in image.bgra.chunks_exact_mut(4).zip(bgr.chunks_exact(3)) {
        pixel.copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
    }
    imaging::encode(&image, false, Format::Jpeg).ok()
}

/// The designs that may be chosen, with the colours of their sets, as the page shows them.
fn designs_info() -> Vec<DesignEntry> {
    let hex = |colours: &[u32]| colours.iter().map(|colour| format!("#{colour:06x}")).collect();
    shown_designs()
        .map(|design| DesignEntry {
            id: design.word.to_owned(),
            palettes: design.palettes.iter().map(|set| PaletteEntry { id: set.word.to_owned(), light: hex(&set.light), dark: hex(&set.dark) }).collect(),
        })
        .collect()
}

// The worker ---------------------------------------------------------------------------------------------------------------------------

/// What a wish is for. A higher rank is not given up for a lower one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Looks at what the displays show, for the page.
    Look,
    /// By itself: dark mode, a display or a day has moved.
    Itself,
    /// A person's choice: every display gets the picture.
    Choice,
    /// What was there before comes back.
    PutBack,
}

impl Kind {
    fn rank(self) -> u8 {
        match self {
            Kind::Look => 0,
            Kind::Itself => 1,
            Kind::Choice | Kind::PutBack => 2,
        }
    }
}

struct Wish {
    kind: Kind,
    due: Instant,
}

/// The places in a change where a power cut is tried in the tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Looked,
    Drawn,
    Recorded,
    Set,
    Noted,
    Back,
}

/// What the page is told that comes from jobs rather than from the settings.
#[derive(Default)]
struct Facts {
    state: State,
    looked: Option<Instant>,
    can_restore: bool,
    /// See `WallpaperInfo::spotlight`.
    spotlight: bool,
    last: Vec<Made>,
    /// For each display of the program, in the order of the page's list: the file of WowOS's picture that it shows, or none when it shows
    /// another's. What `/now/<number>` is answered from, so that no small picture waits for Explorer.
    shown: Vec<Option<PathBuf>>,
    /// See `WallpaperInfo::problem`.
    problem: Option<Problem>,
    saved: Option<String>,
    /// How many pictures of ours lie on the disk, and how many bytes they take: for the report.
    kept: (usize, u64),
}

struct Saved {
    size: SaveSize,
    done: f64,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    wish: Option<Wish>,
    /// Since when the worker is there; none while there is none.
    working: Option<Instant>,
    /// What the worker is doing just now.
    doing: Option<Kind>,
    /// Counts the workers: one that finds another number is not the worker any more and does nothing more.
    epoch: u64,
    quit: bool,
    facts: Facts,
    /// What the last pass drew for.
    done: Option<Want>,
    /// No pass by itself before this, after one that failed or was put off.
    retry_after: Option<Instant>,
    /// A choice of the person's found no display to set (Explorer was starting anew) and is tried again as a choice, which takes a display that
    /// shows another picture too; a pass by itself would leave that one alone and the click would be lost.
    owed: bool,
    /// WowOS itself has switched dark mode, to this and at this moment: see `Engine::switched`.
    switched: Option<(bool, Instant)>,
    saving: Option<Saved>,
    saved_path: Option<PathBuf>,
    /// The small pictures that wait, the newest last, and whether the thread that draws them is there.
    paints: Vec<(Ask, Reply)>,
    painting: bool,
}

impl Inner {
    fn wish(&mut self, kind: Kind, due: Instant) {
        match &self.wish {
            Some(old) if old.kind.rank() > kind.rank() => {}
            // A look is part of every pass, and a pass by itself is part of a choice: the later asks for no more than the earlier.
            Some(old) if old.kind == kind && kind.rank() < 2 => {}
            _ => self.wish = Some(Wish { kind, due }),
        }
    }

    /// Whether a picture is on its way: a wish that is more than a look, or a pass that is.
    fn pending(&self) -> bool {
        self.wish.as_ref().is_some_and(|wish| wish.kind != Kind::Look) || self.doing.is_some_and(|kind| kind != Kind::Look)
    }
}

/// How long things wait.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// A choice is waited for, so that twenty quick clicks make one picture.
    quiet: Duration,
    /// A pass by itself that finds the screen busy tries again after this, and so does a pass that finds no display listed.
    busy: Duration,
    /// After a pass that failed nothing is tried by itself for this long.
    retry: Duration,
    /// A change by itself waits this long after it was seen to be due. Windows works on after a change of theme, which turns dark mode and
    /// the picture together, and what Explorer names for a display is not to be trusted for a moment: the picture that a theme has put up is
    /// the person's, and is not written over.
    settle: Duration,
    /// How often a worker that waits for its time looks again.
    step: Duration,
    /// How long a worker may be silent before another is started in its place.
    given_up: Duration,
    /// How long the end of the program waits for the worker.
    leaving: Duration,
    /// How old what the page was last told may be before a look is asked for.
    stale: Duration,
}

impl Pace {
    fn usual() -> Pace {
        Pace {
            quiet: Duration::from_millis(400),
            busy: Duration::from_secs(30),
            retry: Duration::from_secs(60),
            settle: Duration::from_secs(2),
            step: Duration::from_millis(40),
            given_up: slots::given_up(),
            leaving: Duration::from_millis(300),
            stale: Duration::from_secs(20),
        }
    }
}

/// Explorer lists no display.
const NO_DISPLAY: &str = "wallpaper:no-display";

/// How long after WowOS switched dark mode itself a change to that is still taken for its own.
const OWN_SWITCH: Duration = Duration::from_secs(10);

/// The most small pictures that wait: the oldest are let go.
const MOST_WAITING: usize = 200;

/// The state that the page is told: nothing is done at all while the locks are closed, and a picture is on its way while there is a wish that is
/// more than a look.
fn told_state(locks: &Locks, inner: &Inner) -> State {
    if locks.closed() {
        State::Safe
    } else if inner.pending() {
        State::Drawing
    } else {
        inner.facts.state
    }
}

/// The worker with everything it keeps. One lives in `Wallpapers`; a test has its own.
pub struct Engine {
    inner: Mutex<Inner>,
    slots: &'static Slots,
    pace: Pace,
    #[cfg(test)]
    cut: Mutex<Option<Arc<dyn Fn(Step) -> bool + Send + Sync>>>,
}

/// Which displays are real, with their place in the whole list that the page counts in.
fn real_displays(all: &[Place]) -> Vec<(usize, Place)> {
    all.iter().cloned().enumerate().filter(|(_, place)| !place.pretend).collect()
}

/// A display of Explorer's, with what it shows and whose that is.
struct Target {
    index: usize,
    place: Place,
    monitor: Monitor,
    named: String,
    shows: Shows,
    /// The file of our picture that the display shows, when it does.
    file: Option<PathBuf>,
}

/// Asks Explorer what each of the displays shows, and whose that is. Needs COM.
fn survey(desktop: &dyn Desktop, real: &[(usize, Place)], record: &Record, places: &Places) -> Result<Vec<Target>, String> {
    let monitors = desktop.monitors()?;
    // A slideshow is one for all displays: when it is ours, none of them shows the person's picture, whichever of their files it names just now.
    let show = wallpaper_change::show_is_ours(desktop, record);
    let mut found = Vec::new();
    for (index, place) in real {
        let Some(monitor) = wallpaper_change::monitor_for(&monitors, place.bounds) else {
            log::info!("wallpaper: display {index} is not one of Explorer's");
            continue;
        };
        let named = wallpaper_change::named_surely(desktop, &monitor.id)?;
        let expected = record.file_of(&monitor.id).and_then(|file| places.to_compare(&named, file));
        let shows = if show { Shows::Show } else { wallpaper_change::shows(desktop, &monitor.id, &named, &places.pictures, expected.as_deref()) };
        log::info!("wallpaper: display {index} shows {}", shows.words());
        let file = match shows {
            Shows::Ours => Some(PathBuf::from(&named)),
            Shows::Copy => expected,
            Shows::Other | Shows::Plain | Shows::Show => None,
        };
        found.push(Target { index: *index, place: place.clone(), monitor: monitor.clone(), named, shows, file });
    }
    Ok(found)
}

/// Asks Explorer again whether a display shows ours, with the file that the record says was put on it last.
fn still_ours(desktop: &dyn Desktop, target: &Target, record: &Record, places: &Places) -> Result<bool, String> {
    let named = wallpaper_change::named_surely(desktop, &target.monitor.id)?;
    let expected = record.file_of(&target.monitor.id).and_then(|file| places.to_compare(&named, file));
    Ok(wallpaper_change::show_is_ours(desktop, record)
        || wallpaper_change::shows(desktop, &target.monitor.id, &named, &places.pictures, expected.as_deref()).is_ours())
}

/// The pictures of ours that Explorer names for some display at this moment, by name. The tidying leaves them where they are, whatever the record
/// says or has forgotten: a desktop that names a file that is gone shows nothing after the next start of Windows.
fn named_now(desktop: &dyn Desktop, places: &Places) -> Result<HashSet<String>, String> {
    let ours = all_named(desktop)?.into_iter().filter(|named| wallpaper_change::is_in_our_folder(named, &places.pictures));
    Ok(ours.filter_map(|named| Path::new(&named).file_name().map(|name| name.to_string_lossy().into_owned())).collect())
}

/// What Explorer names for every display, for a tidying. An error when it lists none: it is starting anew, and what is shown is not known.
fn all_named(desktop: &dyn Desktop) -> Result<Vec<String>, String> {
    let monitors = desktop.monitors()?;
    if monitors.is_empty() {
        return Err(NO_DISPLAY.to_owned());
    }
    monitors.iter().map(|monitor| desktop.named(&monitor.id)).collect()
}

/// For each of the program's displays, the file of ours that it shows: the one that was put on it just now, else the one that the look found, unless
/// the display was found to show another picture since (`gone`).
fn shown_after(targets: &[Target], displays: usize, places: &Places, put: &[(usize, String)], gone: &[usize]) -> Vec<Option<PathBuf>> {
    let file = |index: usize| targets.iter().find(|target| target.index == index && !gone.contains(&index)).and_then(|target| target.file.clone());
    let now = |index: usize| put.iter().find(|(at, _)| *at == index).map(|(_, name)| places.pictures.join(name));
    (0..displays).map(|index| now(index).or_else(|| file(index))).collect()
}

/// What a putting back came to.
#[derive(Debug, PartialEq, Eq)]
enum Given {
    /// There is no record, or nothing in it.
    Nothing,
    /// The person has chosen another picture since: it stays, and the record goes.
    Stays,
    /// Only said what it would do.
    Dry,
    Restored,
    /// Some displays could not be put back, or show ours and nothing says what was on them: what the record holds stays.
    Partly,
}

/// What was on a display that has another id since. The id is a device path, and another port, a dock, a driver or a switch between two graphics
/// cards gives a new one: the entry then belongs to a display that is not there, and the display that shows ours has none. The two are brought
/// together when they lie at the same place with the same size, or when there is one of each. Anything else would be a guess.
fn adopt(displays: &mut [Was], monitors: &[Monitor], ours: &[&Monitor]) {
    let here = |id: &str| monitors.iter().any(|monitor| monitor.id == id);
    for by_place in [true, false] {
        let strays: Vec<usize> = (0..displays.len()).filter(|at| !here(&displays[*at].monitor)).collect();
        let bare: Vec<&Monitor> = ours.iter().copied().filter(|monitor| displays.iter().all(|was| was.monitor != monitor.id)).collect();
        for monitor in &bare {
            let found = if by_place {
                strays.iter().copied().find(|at| displays[*at].bounds == monitor.bounds)
            } else {
                strays.first().copied().filter(|_| strays.len() == 1 && bare.len() == 1)
            };
            if let Some(at) = found {
                log::info!("wallpaper: a display has another id since; what was on it is known by {}", if by_place { "its place" } else { "being the only one" });
                displays[at].monitor = monitor.id.clone();
            }
        }
    }
}

/// Puts back what the record holds, on the displays that show our picture now, and tidies the record. Used by the worker and by the errand of the
/// uninstaller. Needs COM.
fn give_back(desktop: &dyn Desktop, places: &Places) -> Result<Given, String> {
    give_back_from(desktop, places, wallpaper_change::load_record(&places.record))
}

/// The same, with the record that was read already: a damaged one is put aside when it is read, and would not be found a second time.
fn give_back_from(desktop: &dyn Desktop, places: &Places, found: Found) -> Result<Given, String> {
    let mut record = match found {
        Found::Nothing => return Ok(Given::Nothing),
        Found::Ours(record) => record,
        Found::Newer => return Err("wallpaper:record-newer".to_owned()),
        // Held, or damaged and put aside just now: whether a picture is owed is not known. The errand of the uninstaller then ends with a
        // failure, and what it keeps (the record that was put aside, and the copies) is not deleted with the rest.
        Found::Locked | Found::Damaged => return Err("wallpaper:record".to_owned()),
    };
    let Some(mut before) = record.before.clone() else { return Ok(Given::Nothing) };
    let monitors = desktop.monitors()?;
    if monitors.is_empty() {
        // Explorer lists no display at all: it is starting anew. That is not a person who chose another picture, and it is not that every display
        // is gone: nothing is known, so nothing is changed and the record, which is the way back, stays as it is.
        return Err(NO_DISPLAY.to_owned());
    }
    let here = |id: &str| monitors.iter().any(|monitor| monitor.id == id);
    // The slideshow of the person's folder that WowOS set is on every display or on none: what its pictures name is not the person's choice.
    let show_ours = wallpaper_change::show_is_ours(desktop, &record);
    let mut ours: Vec<&Monitor> = Vec::new();
    for monitor in &monitors {
        let named = wallpaper_change::named_surely(desktop, &monitor.id)?;
        // What was put on this display last; and for one with an id that the record does not know, on any display that is not there.
        let known = record.file_of(&monitor.id);
        let files = record.ours.iter().filter(|put| if known.is_some() { put.monitor == monitor.id } else { !here(&put.monitor) });
        let expected: Vec<PathBuf> = files.filter_map(|put| places.to_compare(&named, &put.file)).collect();
        let shows = |file: Option<&Path>| wallpaper_change::shows(desktop, &monitor.id, &named, &places.pictures, file);
        let shows = expected.iter().map(|file| shows(Some(file))).find(|shows| shows.is_ours()).unwrap_or_else(|| shows(None));
        log::info!("wallpaper: putting back, a display shows {}", if show_ours { Shows::Show.words() } else { shows.words() });
        if shows.is_ours() || show_ours {
            ours.push(monitor);
        }
    }
    let is_ours = |id: &str| ours.iter().any(|monitor| monitor.id == id);
    adopt(&mut before.displays, &monitors, &ours);
    let known = before.displays.clone();
    // Only a display that is here and shows ours is put back; one that is gone is still owed its picture, and one with the person's own keeps it.
    let absent: Vec<Was> = known.iter().filter(|was| !here(&was.monitor)).cloned().collect();
    let mut wanted = wallpaper_change::Before { displays: known.iter().filter(|was| is_ours(&was.monitor)).cloned().collect(), ..before.clone() };
    // A slideshow is there for every display or for none: over a picture of the person's own on another display it is not put back, and the
    // picture is that it showed.
    if monitors.iter().any(|monitor| !is_ours(&monitor.id)) {
        wanted.slideshow = None;
    }
    // Ours is up where nothing says what was there, and something is owed to a display that is not here: which goes where is not known.
    let unclear = !absent.is_empty() && ours.iter().any(|monitor| known.iter().all(|was| was.monitor != monitor.id));
    let tidy_up = |desktop: &dyn Desktop, record: &Record| {
        let keep: HashSet<String> = record.before.iter().flat_map(|before| before.displays.iter().filter_map(|was| was.copy.clone())).collect();
        // A display may show one of the copies. Without an answer nothing is tidied away this time.
        if let Ok(shown) = all_named(desktop) {
            wallpaper_change::tidy_copies(&places.copies, &keep, &shown, &known);
        }
    };
    // The record stops saying that a slideshow of ours is up when it is not any more.
    let store = |record: &mut Record| {
        if record.show.is_some() && !wallpaper_change::show_is_ours(desktop, record) {
            record.show = None;
        }
        wallpaper_change::save_record(&places.record, record).map_err(|error| wallpaper_change::disk_code(&error, "wallpaper:record"))
    };
    if wanted.displays.is_empty() {
        // The person's own choice stays, and what the record held for these displays is of no use now. A display that is not here is still owed.
        record.before = (!absent.is_empty()).then(|| wallpaper_change::Before { displays: absent, ..before });
        record.ours.retain(|put| !here(&put.monitor));
        store(&mut record)?;
        tidy_up(desktop, &record);
        return Ok(if unclear { Given::Partly } else { Given::Stays });
    }
    if dry::would("put back the wallpaper that was there before") {
        return Ok(Given::Dry);
    }
    let back = wallpaper_change::put_back(desktop, &wanted, &places.copies)?;
    if back.spotlight {
        log::info!("wallpaper: the picture of Windows Spotlight is back; Spotlight itself is switched on again in Windows Settings");
    }
    // What came back is no longer ours and no longer needed, and neither is what a display with the person's own picture showed once. What did not
    // come back is kept for another try, and so is what belongs to a display that is not here.
    let undone: Vec<Was> = known.iter().filter(|was| !here(&was.monitor) || back.failed.contains(&was.monitor)).cloned().collect();
    record.ours.retain(|put| !back.restored.contains(&put.monitor));
    record.before = (!undone.is_empty()).then(|| wallpaper_change::Before { displays: undone, ..before });
    store(&mut record)?;
    tidy_up(desktop, &record);
    Ok(if back.failed.is_empty() && !unclear { Given::Restored } else { Given::Partly })
}

impl Engine {
    pub fn new(slots: &'static Slots, pace: Pace) -> Engine {
        Engine {
            inner: Mutex::new(Inner::default()),
            slots,
            pace,
            #[cfg(test)]
            cut: Mutex::new(None),
        }
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        lock(&self.inner)
    }

    /// Whether the job of this worker is to stop: a newer choice or a putting back, another worker, or the end of the program.
    fn cancelled(&self, epoch: u64) -> bool {
        let inner = self.inner();
        inner.quit || inner.epoch != epoch || inner.wish.as_ref().is_some_and(|wish| wish.kind.rank() == 2)
    }

    /// A place between two steps of a change: where a test may cut the power, and where a job that has been given up stops.
    fn step(&self, at: Step, epoch: u64) -> Result<(), Stop> {
        #[cfg(test)]
        {
            let cut = lock(&self.cut).clone();
            if cut.is_some_and(|cut| (*cut)(at)) {
                return Err(Stop::Cancelled);
            }
        }
        let _ = at;
        if self.cancelled(epoch) { Err(Stop::Cancelled) } else { Ok(()) }
    }

    /// Changes what the page is told, unless this worker has been replaced.
    fn settle(&self, epoch: u64, change: impl FnOnce(&mut Facts)) {
        let mut inner = self.inner();
        if inner.epoch == epoch {
            change(&mut inner.facts);
        }
    }

    /// Whether another worker has taken the place of this one, which had been silent for too long.
    fn replaced(&self, epoch: u64) -> bool {
        self.inner().epoch != epoch
    }

    /// Notes that nothing by itself is to be done before `after`.
    fn later(&self, epoch: u64, after: Duration) {
        let mut inner = self.inner();
        if inner.epoch == epoch {
            inner.retry_after = Some(Instant::now() + after);
        }
    }

    /// Writes a wish down and makes sure that a worker is there to see to it.
    fn ask(self: &Arc<Self>, host: &Arc<dyn Host>, kind: Kind, due: Instant) {
        let mut inner = self.inner();
        if inner.quit {
            return;
        }
        inner.wish(kind, due);
        if let Some(since) = inner.working {
            if since.elapsed() < self.pace.given_up {
                return;
            }
            // Explorer has not answered for minutes: this worker is let go, and what it does when it wakes is nothing.
            log::warn!("wallpaper: the worker has not come back for {} s; another takes its place", since.elapsed().as_secs());
            inner.epoch += 1;
            inner.working = None;
            inner.facts.state = State::Refused;
        }
        let held = match self.slots.take_at("worker", Instant::now(), self.pace.given_up) {
            Ok(held) => held,
            Err(why) => {
                log::info!("wallpaper: no worker is started: {why:?}");
                return;
            }
        };
        inner.epoch += 1;
        let epoch = inner.epoch;
        inner.working = Some(Instant::now());
        drop(inner);
        let (engine, host) = (self.clone(), host.clone());
        let spawned = thread::Builder::new().name("wowos-wallpaper".into()).spawn(move || engine.work(&host, epoch, held));
        if let Err(error) = spawned {
            log::warn!("wallpaper: could not start a thread: {error}");
            let mut inner = self.inner();
            if inner.epoch == epoch {
                inner.working = None;
            }
        }
    }

    /// The thread: takes the wish when its time has come, does it, and goes when there is none. Its place in the set is given back before it
    /// says that it is gone, under the same lock, so that a wish that comes in the next moment finds a place free and does not wait for a
    /// worker that is not there.
    fn work(self: &Arc<Self>, host: &Arc<dyn Host>, epoch: u64, held: Held) {
        let mut place = Some(held);
        let _com = ComGuard::apartment();
        wallpaper_change::lower_priority();
        loop {
            let wish = {
                let mut inner = self.inner();
                if inner.epoch != epoch {
                    return;
                }
                if inner.quit {
                    place.take();
                    inner.working = None;
                    return;
                }
                match inner.wish.as_ref().map(|wish| wish.due) {
                    None => {
                        place.take();
                        inner.working = None;
                        return;
                    }
                    Some(due) if due <= Instant::now() => {
                        let wish = inner.wish.take();
                        inner.doing = wish.as_ref().map(|wish| wish.kind);
                        wish
                    }
                    Some(_) => None,
                }
            };
            match wish {
                Some(wish) => {
                    self.pass(host, epoch, wish.kind);
                    let mut inner = self.inner();
                    if inner.epoch == epoch {
                        inner.doing = None;
                    }
                }
                None => thread::sleep(self.pace.step),
            }
        }
    }

    fn pass(&self, host: &Arc<dyn Host>, epoch: u64, kind: Kind) {
        // A reason that a change of the folder was refused is of that change only.
        if kind != Kind::Look {
            self.settle(epoch, |facts| facts.problem = None);
        }
        let result = match kind {
            Kind::Look => self.look(host, epoch),
            Kind::Itself => self.draw(host, epoch, false),
            Kind::Choice => self.draw(host, epoch, true),
            Kind::PutBack => self.bring_back(host, epoch),
        };
        if let Err(Stop::Failed(code)) = result {
            log::warn!("wallpaper: not done: {code}");
            let mut inner = self.inner();
            if inner.epoch == epoch {
                inner.facts.state = State::Refused;
                inner.retry_after = Some(Instant::now() + self.pace.retry);
            }
        }
        if !self.inner().quit {
            host.told(&self.compose(host));
        }
    }

    /// Looks at what the displays show, for the page: whose it is, and whether there is something to put back.
    fn look(&self, host: &Arc<dyn Host>, epoch: u64) -> Result<(), Stop> {
        if host.locks().closed() {
            return Ok(());
        }
        let places = host.places();
        let record = match wallpaper_change::load_record(&places.record) {
            Found::Nothing | Found::Damaged => Record::default(),
            Found::Ours(record) => record,
            Found::Newer => return Err(Stop::Failed("wallpaper:record-newer".to_owned())),
            // Held for a moment by another program: what the page was told stays what it was told, and is looked at again later.
            Found::Locked => {
                self.settle(epoch, |facts| facts.looked = Some(Instant::now()));
                return Ok(());
            }
        };
        let all = host.displays();
        let desktop = host.desktop().map_err(Stop::Failed)?;
        let targets = survey(&*desktop, &real_displays(&all), &record, &places).map_err(Stop::Failed)?;
        let ours_wanted = host.settings().source != WallpaperSource::Windows;
        self.settle(epoch, |facts| {
            facts.looked = Some(Instant::now());
            facts.can_restore = record.before.is_some();
            // After a putting back the record has nothing before, and what was learnt of Spotlight is kept until another picture is put up.
            facts.spotlight = record.before.as_ref().map_or(facts.spotlight, |before| before.kind == Some(3));
            facts.last = record.last.clone();
            facts.shown = (0..all.len()).map(|index| targets.iter().find(|target| target.index == index).and_then(|target| target.file.clone())).collect();
            if facts.state != State::Refused {
                facts.state = if ours_wanted && targets.iter().any(|target| !target.shows.is_ours()) { State::Other } else { State::Idle };
            }
        });
        Ok(())
    }

    /// Draws what is wanted and sets it. `explicit` is a person's choice, which takes every display; by itself only the displays that show ours.
    fn draw(&self, host: &Arc<dyn Host>, epoch: u64, explicit: bool) -> Result<(), Stop> {
        let locks = host.locks();
        if locks.closed() {
            return Ok(());
        }
        let settings = host.settings();
        match settings.source {
            WallpaperSource::Windows => return Ok(()),
            // A slideshow is only ever set by a choice: by itself, nothing is drawn or changed for a folder.
            WallpaperSource::Folder => return if explicit { self.show_folder(host, epoch, &settings) } else { Ok(()) },
            WallpaperSource::Drawn => {}
        }
        let all = host.displays();
        let real = real_displays(&all);
        if real.is_empty() {
            return Ok(());
        }
        if !explicit && host.busy() {
            log::info!("wallpaper: a program fills the display, or energy is saved: the picture waits");
            self.later(epoch, self.pace.busy);
            return Ok(());
        }
        let dark = dark_of(settings.scheme, host.dark());
        let today = host.today();
        let want = Want::of(&settings, dark, &real, today);
        let places = host.places();
        let mut record = match wallpaper_change::load_record(&places.record) {
            Found::Ours(record) => record,
            // No record, or one that was damaged and has been put aside: a new one is begun. The copies that are in their folder were made for the
            // record that is gone, and may be the only ones left of what the person had. They stay where they are, since a display may show one, and
            // the tidying after the change keeps them (`tidy_copies`).
            Found::Nothing | Found::Damaged => Record::default(),
            Found::Newer => return Err(Stop::Failed("wallpaper:record-newer".to_owned())),
            // Held by another program just now: it is not made anew over what may be a good one.
            Found::Locked => return Err(Stop::Failed("wallpaper:record".to_owned())),
        };
        let desktop = host.desktop().map_err(Stop::Failed)?;
        let targets = survey(&*desktop, &real, &record, &places).map_err(Stop::Failed)?;
        self.step(Step::Looked, epoch)?;
        if targets.is_empty() {
            self.wait_for_displays(epoch, explicit);
            return Ok(());
        }
        if explicit {
            let mut inner = self.inner();
            if inner.epoch == epoch {
                inner.owed = false;
            }
        }
        let change: Vec<&Target> = targets.iter().filter(|target| explicit || target.shows.is_ours()).collect();
        if change.is_empty() {
            log::info!("wallpaper: no display shows ours, and the person's own pictures stay");
            let mut inner = self.inner();
            if inner.epoch == epoch {
                inner.done = Some(want);
                // A refusal stays what the page says until a change goes through.
                if inner.facts.state != State::Refused {
                    inner.facts.state = State::Other;
                }
                inner.facts.shown = shown_after(&targets, all.len(), &places, &[], &[]);
            }
            return Ok(());
        }
        // The pictures first: a change that cannot be drawn changes nothing.
        let mut protected: HashSet<String> = record.recent.iter().cloned().chain(record.ours.iter().map(|put| put.file.clone())).collect();
        match named_now(&*desktop, &places) {
            Ok(shown) => protected.extend(shown),
            Err(code) if code == NO_DISPLAY => {
                self.wait_for_displays(epoch, explicit);
                return Ok(());
            }
            Err(code) => return Err(Stop::Failed(code)),
        }
        let drawn: HashSet<usize> = change.iter().map(|target| target.index).collect();
        for target in &change {
            let order = order_for(&settings, dark, target.place.size(), today, target.index);
            self.make(epoch, &places, &protected, &order, &places.pictures.join(file_name(&order)))?;
        }
        self.step(Step::Drawn, epoch)?;
        // Drawing takes up to some seconds, in which the person or a theme may have put up another picture. What is on the displays is looked at
        // once more, and what is kept, and what is left alone, is decided from that.
        let targets = survey(&*desktop, &real, &record, &places).map_err(Stop::Failed)?;
        if targets.is_empty() {
            self.wait_for_displays(epoch, explicit);
            return Ok(());
        }
        let change: Vec<&Target> = targets.iter().filter(|target| drawn.contains(&target.index) && (explicit || target.shows.is_ours())).collect();
        let others = targets.iter().filter(|target| !target.shows.is_ours()).count();
        let shown_now = |put: &[(usize, String)], gone: &[usize]| shown_after(&targets, all.len(), &places, put, gone);
        let planned: Vec<(&Target, PathBuf)> = change
            .iter()
            .map(|target| (*target, places.pictures.join(file_name(&order_for(&settings, dark, target.place.size(), today, target.index)))))
            .collect();
        // The record before anything is set, for each display that shows something that is not ours.
        let earlier: Vec<Was> = record.before.iter().flat_map(|before| before.displays.clone()).collect();
        let renew: Vec<Monitor> = change.iter().filter(|target| !target.shows.is_ours()).map(|target| target.monitor.clone()).collect();
        if !renew.is_empty() && !dry::would("keep a record of what the desktop shows") {
            let fresh = wallpaper_change::remember(&*desktop, &renew, &places.copies, &places.pictures, wallpaper_change::now()).map_err(Stop::Failed)?;
            // A display that shows another program's moving copy of a picture of ours has nothing of the person's to keep, and is left out.
            if !fresh.displays.is_empty() {
                merge(&mut record, fresh, targets.iter().any(|target| target.shows.is_ours()));
                wallpaper_change::save_record(&places.record, &record).map_err(|error| Stop::Failed(wallpaper_change::disk_code(&error, "wallpaper:record")))?;
            }
        }
        self.step(Step::Recorded, epoch)?;
        // What the person chose, and not what a day or a display made of it: the picture is chosen again from these words and numbers.
        let made = Made { design: design_word(&settings).to_owned(), palette: palette_of(settings.palette).word().to_owned(), seed: settings.seed, hue: settings.hue };
        let mut put: Vec<(usize, String)> = Vec::new();
        let mut failure = None;
        let mut left_alone: Vec<usize> = Vec::new();
        let mut unsaved = false;
        for (target, file) in &planned {
            let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            // A display that shows this very picture is not set again: each setting makes Windows keep another copy.
            if target.shows == Shows::Ours && wallpaper_change::same_path(&target.named, &file.to_string_lossy()) {
                record.put(&target.monitor.id, &name);
                put.push((target.index, name));
                unsaved = true;
                continue;
            }
            if dry::would("set the wallpaper") {
                continue;
            }
            // By itself, what Explorer names is asked again right before the picture goes up: since the look at the displays a theme may have put
            // up its own, or the person theirs, and that one is not written over.
            if !explicit && !still_ours(&*desktop, target, &record, &places).map_err(Stop::Failed)? {
                log::info!("wallpaper: display {} shows another picture than a moment ago, and it stays", target.index);
                left_alone.push(target.index);
                continue;
            }
            match wallpaper_change::set_picture(&*desktop, &target.monitor.id, file, Position::Fill) {
                Ok(()) => {
                    // Explorer may have held this call for minutes, and another worker have written the record meanwhile: this picture is then noted
                    // in that one, and nothing of it is lost.
                    if self.replaced(epoch) {
                        if let Found::Ours(now) = wallpaper_change::load_record(&places.record) {
                            record = now;
                        }
                    }
                    record.put(&target.monitor.id, &name);
                    put.push((target.index, name));
                    if explicit {
                        record.made(made.clone());
                    }
                    // At once, and before anything may stop this pass (a newer click, the end of the program, a power cut): a picture of ours that is
                    // up and not in the record would be taken for the person's own by whoever looks next, and what was there before replaced by it.
                    wallpaper_change::save_record(&places.record, &record).map_err(|error| Stop::Failed(wallpaper_change::disk_code(&error, "wallpaper:record")))?;
                    unsaved = false;
                }
                Err(code) => {
                    log::warn!("wallpaper: display {} did not take the picture: {code}", target.index);
                    failure.get_or_insert(code);
                }
            }
            self.step(Step::Set, epoch)?;
        }
        // A picture on a display ends the slideshow that was on the desktop: the record stops saying that one of ours is up when it is not.
        if !put.is_empty() && record.show.is_some() && !wallpaper_change::show_is_ours(&*desktop, &record) {
            record.show = None;
            unsaved = true;
        }
        if !put.is_empty() {
            if explicit {
                record.made(made);
                unsaved = true;
            }
            if unsaved {
                wallpaper_change::save_record(&places.record, &record).map_err(|error| Stop::Failed(wallpaper_change::disk_code(&error, "wallpaper:record")))?;
            }
            host.poke();
        }
        self.step(Step::Noted, epoch)?;
        // The twin, so that dark mode can be switched at once; and the tidying of what is not needed.
        let mut keep: HashSet<String> = record.recent.iter().cloned().chain(record.ours.iter().map(|put| put.file.clone())).collect();
        if settings.scheme == WallpaperScheme::Theme && failure.is_none() && !dry::is_on() {
            for (target, _) in &planned {
                let twin = order_for(&settings, !dark, target.place.size(), today, target.index);
                let file = places.pictures.join(file_name(&twin));
                if self.make(epoch, &places, &keep, &twin, &file).is_ok() {
                    keep.insert(file_name(&twin));
                }
            }
        }
        // What cannot be known is no reason to delete: without an answer nothing is tidied away this time.
        let kept = named_now(&*desktop, &places).ok().map(|shown| wallpaper_change::tidy(&places.pictures, &keep.union(&shown).cloned().collect()));
        let shown: Vec<String> = targets.iter().map(|target| target.named.clone()).collect();
        let copies: HashSet<String> = record.before.iter().flat_map(|before| before.displays.iter().filter_map(|was| was.copy.clone())).collect();
        wallpaper_change::tidy_copies(&places.copies, &copies, &shown, &earlier);
        let mut inner = self.inner();
        if inner.epoch == epoch {
            inner.done = failure.is_none().then_some(want);
            inner.facts.kept = kept.unwrap_or(inner.facts.kept);
            inner.facts.last = record.last.clone();
            inner.facts.can_restore = record.before.is_some();
            inner.facts.spotlight = record.before.as_ref().is_some_and(|before| before.kind == Some(3));
            inner.facts.shown = shown_now(&put, &left_alone);
            inner.facts.state = match &failure {
                Some(_) => State::Refused,
                None if others + left_alone.len() > 0 && !explicit => State::Other,
                None => State::Idle,
            };
            if failure.is_some() {
                inner.retry_after = Some(Instant::now() + self.pace.retry);
            }
        }
        Ok(())
    }

    /// Sets the slideshow of the person's folder on the desktop, for every display: a choice, which takes the displays that show another picture too.
    /// From then on Windows runs it, a new picture at the time that `every` says, and WowOS draws and changes nothing. What is there is recorded first,
    /// as before a drawn picture, and so is the slideshow that is to be ours, before the call that sets it: a slideshow whose pictures are the
    /// person's own would otherwise be taken for their choice at the next look, and what was there before overwritten by one of their pictures.
    /// A folder that is gone or holds no picture is refused with nothing changed (`Problem`).
    fn show_folder(&self, host: &Arc<dyn Host>, epoch: u64, settings: &WallpaperSettings) -> Result<(), Stop> {
        let all = host.displays();
        let real = real_displays(&all);
        if real.is_empty() {
            return Ok(());
        }
        let folder = host.folder().filter(|folder| folder.is_dir());
        match &folder {
            None => return self.refuse_folder(epoch, Problem::Gone, wallpaper_change::GONE),
            Some(folder) if !wallpaper_change::has_pictures(folder) => return self.refuse_folder(epoch, Problem::Empty, wallpaper_change::NO_SLIDES),
            Some(_) => {}
        }
        let places = host.places();
        let mut record = match wallpaper_change::load_record(&places.record) {
            Found::Ours(record) => record,
            // As for a drawn picture: a new one is begun where there is none, and not made anew over one that is only held by another program.
            Found::Nothing | Found::Damaged => Record::default(),
            Found::Newer => return Err(Stop::Failed("wallpaper:record-newer".to_owned())),
            Found::Locked => return Err(Stop::Failed("wallpaper:record".to_owned())),
        };
        let desktop = host.desktop().map_err(Stop::Failed)?;
        let targets = survey(&*desktop, &real, &record, &places).map_err(Stop::Failed)?;
        self.step(Step::Looked, epoch)?;
        if targets.is_empty() {
            self.wait_for_displays(epoch, true);
            return Ok(());
        }
        {
            let mut inner = self.inner();
            if inner.epoch == epoch {
                inner.owed = false;
            }
        }
        let items = folder.iter().map(|folder| folder.to_string_lossy().into_owned()).collect();
        let show = Slideshow { items, shuffle: settings.shuffle, every_ms: every_ms(settings.every) };
        let position = if settings.fit == WallpaperFit::Fit { Position::Fit } else { Position::Fill };
        if dry::would("set the slideshow of the wallpaper") {
            return Ok(());
        }
        // For each display that shows what is not ours, what is there: the record and its copies are on the disk before the first call that sets.
        let renew: Vec<Monitor> = targets.iter().filter(|target| !target.shows.is_ours()).map(|target| target.monitor.clone()).collect();
        if !renew.is_empty() {
            let fresh = wallpaper_change::remember(&*desktop, &renew, &places.copies, &places.pictures, wallpaper_change::now()).map_err(Stop::Failed)?;
            if !fresh.displays.is_empty() {
                merge(&mut record, fresh, targets.iter().any(|target| target.shows.is_ours()));
            }
        }
        record.show = Some(show.clone());
        let store = |record: &Record| wallpaper_change::save_record(&places.record, record).map_err(|error| Stop::Failed(wallpaper_change::disk_code(&error, "wallpaper:record")));
        store(&record)?;
        self.step(Step::Recorded, epoch)?;
        let done = wallpaper_change::set_folder_show(&*desktop, &show, position);
        // Explorer may have held the call for minutes, and another worker have written the record meanwhile: this slideshow is noted in that one.
        if done.is_ok() && self.replaced(epoch) {
            if let Found::Ours(now) = wallpaper_change::load_record(&places.record) {
                record = Record { show: Some(show), ..now };
                store(&record)?;
            }
        }
        // A slideshow that was not taken is not noted as ours, unless Explorer shows it all the same.
        if done.is_err() && !wallpaper_change::show_is_ours(&*desktop, &record) {
            record.show = None;
            store(&record)?;
        }
        self.step(Step::Set, epoch)?;
        host.poke();
        let mut inner = self.inner();
        if inner.epoch == epoch {
            inner.done = None;
            inner.facts.can_restore = record.before.is_some();
            inner.facts.spotlight = record.before.as_ref().is_some_and(|before| before.kind == Some(3));
            inner.facts.shown = vec![None; all.len()];
            inner.facts.problem = match &done {
                Err(code) if code == wallpaper_change::GONE => Some(Problem::Gone),
                Err(code) if code == wallpaper_change::NO_SLIDES => Some(Problem::Empty),
                _ => None,
            };
            inner.facts.state = if done.is_ok() { State::Idle } else { State::Refused };
        }
        drop(inner);
        done.map_err(Stop::Failed)
    }

    /// A folder that cannot be shown: the page is told why, and nothing was changed.
    fn refuse_folder(&self, epoch: u64, problem: Problem, code: &str) -> Result<(), Stop> {
        self.settle(epoch, |facts| facts.problem = Some(problem));
        Err(Stop::Failed(code.to_owned()))
    }

    /// Draws one order into its file unless the file is there. A full disk is helped by tidying away what is not needed, once.
    fn make(&self, epoch: u64, places: &Places, protected: &HashSet<String>, order: &Order, file: &Path) -> Result<(), Stop> {
        if file.is_file() {
            return Ok(());
        }
        fs::create_dir_all(&places.pictures).map_err(|error| Stop::Failed(wallpaper_change::disk_code(&error, "wallpaper:folder")))?;
        let cancelled = || self.cancelled(epoch);
        let first = paint_to(order, file, MOST_PNG_PIXELS, &cancelled, &mut |_| {});
        match first {
            Err(Stop::Failed(code)) if code == wallpaper_change::DISK_FULL => {
                log::warn!("wallpaper: the disk is full; what is not needed is taken away and the picture tried once more");
                wallpaper_change::tidy(&places.pictures, protected);
                paint_to(order, file, MOST_PNG_PIXELS, &cancelled, &mut |_| {})
            }
            other => other,
        }
    }

    /// Explorer lists none of the program's displays: it is starting anew, or the program began at sign-in before it was ready. That is not another
    /// picture that was chosen in Windows. Nothing was done, so nothing is marked as done: the wish stands, and is tried again later as it is while
    /// a program fills the display (a choice of the person's as a choice).
    fn wait_for_displays(&self, epoch: u64, explicit: bool) {
        log::info!("wallpaper: Explorer lists no display of this program's; the picture waits");
        let mut inner = self.inner();
        if inner.epoch == epoch {
            inner.retry_after = Some(Instant::now() + self.pace.busy);
            inner.owed = explicit;
        }
    }

    /// Puts back what was there before, for the displays that show ours.
    fn bring_back(&self, host: &Arc<dyn Host>, epoch: u64) -> Result<(), Stop> {
        if host.locks().closed() {
            return Ok(());
        }
        let places = host.places();
        let desktop = host.desktop().map_err(Stop::Failed)?;
        self.step(Step::Looked, epoch)?;
        // The record no longer says it when the picture is back: the page is told that Windows Spotlight has to be switched on again.
        let found = wallpaper_change::load_record(&places.record);
        let spotlight = matches!(&found, Found::Ours(record) if record.before.as_ref().is_some_and(|before| before.kind == Some(3)));
        let given = give_back_from(&*desktop, &places, found).map_err(Stop::Failed)?;
        log::info!("wallpaper: putting back came to {given:?}");
        self.step(Step::Back, epoch)?;
        let record = match wallpaper_change::load_record(&places.record) {
            Found::Ours(record) => record,
            _ => Record::default(),
        };
        // What is not needed any more is tidied away, as after any change: what a display may still show, or may show again, stays.
        let keep: HashSet<String> = record.recent.iter().cloned().chain(record.ours.iter().map(|put| put.file.clone())).collect();
        let named = named_now(&*desktop, &places);
        let kept = named.as_ref().ok().map(|shown| wallpaper_change::tidy(&places.pictures, &keep.union(shown).cloned().collect()));
        // Nothing is known of what was there before (the record is lost), and ours is still up: that is not what was asked for.
        let lost = given == Given::Nothing && named.is_ok_and(|shown| !shown.is_empty());
        let mut inner = self.inner();
        if inner.epoch == epoch {
            inner.done = None;
            inner.facts.kept = kept.unwrap_or(inner.facts.kept);
            inner.facts.can_restore = record.before.is_some();
            inner.facts.spotlight = spotlight && matches!(given, Given::Restored | Given::Partly);
            inner.facts.last = record.last.clone();
            inner.facts.shown = vec![None; inner.facts.shown.len()];
            inner.facts.state = if given == Given::Partly || lost { State::Refused } else { State::Idle };
        }
        drop(inner);
        host.poke();
        Ok(())
    }

    fn line(&self) -> String {
        let inner = self.inner();
        format!("wallpapers state={} pictures={} bytes={}", inner.facts.state.word(), inner.facts.kept.0, inner.facts.kept.1)
    }

    /// What the page is shown now.
    fn compose(&self, host: &Arc<dyn Host>) -> WallpaperInfo {
        let (locks, all) = (host.locks(), host.displays());
        let inner = self.inner();
        let state = told_state(&locks, &inner);
        WallpaperInfo {
            designs: designs_info(),
            displays: all
                .iter()
                .enumerate()
                .map(|(index, place)| {
                    let ours = inner.facts.shown.get(index).is_some_and(Option::is_some);
                    DisplayEntry { width: place.size().0, height: place.size().1, ours }
                })
                .collect(),
            state,
            folder: host.folder().and_then(|folder| name_of(&folder)),
            problem: inner.facts.problem,
            can_restore: inner.facts.can_restore && !locks.closed(),
            spotlight: inner.facts.spotlight && !locks.closed(),
            last: inner.facts.last.clone(),
            saving: inner.saving.as_ref().map(|saving| Saving { size: saving.size, done: saving.done }),
            saved: inner.facts.saved.clone(),
        }
    }

    /// What the page shows. A look at the displays is asked for when it has not been made lately.
    fn info(self: &Arc<Self>, host: &Arc<dyn Host>) -> WallpaperInfo {
        let stale = self.inner().facts.looked.is_none_or(|looked| looked.elapsed() > self.pace.stale);
        if stale && !host.locks().closed() {
            self.ask(host, Kind::Look, Instant::now());
        }
        self.compose(host)
    }

    /// Some `wallpaper.*` setting changed. What each change of the source comes to: leaving for Windows puts back, whether the picture was drawn or
    /// a slideshow; drawn pictures are a choice from wherever; a folder is a choice from Windows or from drawn pictures, which it replaces without
    /// putting back what was there before them (that is what the record keeps, and goes back to in the end), and from a folder again only when
    /// what the slideshow is made of changed. The folder itself is chosen through `folder_chosen`.
    fn asked(self: &Arc<Self>, host: &Arc<dyn Host>, before: &WallpaperSettings, after: &WallpaperSettings) {
        use WallpaperSource::{Drawn, Folder, Windows};
        let slideshow = |settings: &WallpaperSettings| (settings.every, settings.shuffle, settings.fit);
        match (before.source, after.source) {
            (Drawn | Folder, Windows) => self.ask(host, Kind::PutBack, Instant::now()),
            (_, Drawn) => {
                self.inner().done = None;
                self.ask(host, Kind::Choice, Instant::now() + self.pace.quiet);
            }
            (Windows | Drawn, Folder) => self.ask(host, Kind::Choice, Instant::now() + self.pace.quiet),
            (Folder, Folder) if slideshow(before) != slideshow(after) => self.ask(host, Kind::Choice, Instant::now() + self.pace.quiet),
            (Folder, Folder) | (Windows, Windows) => {}
        }
    }

    /// The person chose a folder of pictures, or the same one again, while the source is the folder: the slideshow is set again, from that folder.
    /// (A source that changes to the folder with it is `asked`'s.) Called by `choose_pictures` after it has kept the folder.
    fn folder_chosen(self: &Arc<Self>, host: &Arc<dyn Host>) {
        if host.locks().closed() || host.settings().source != WallpaperSource::Folder {
            return;
        }
        self.ask(host, Kind::Choice, Instant::now());
    }

    /// The person chose the design that is chosen already. That changes no setting, so `asked` has not been called. What the page is told decides:
    /// while another picture is up (`other`) or the last change failed (`refused`) it is a wish for the picture of the settings, at once and as any
    /// click is, and it takes a display that shows another picture too, which is recorded first like any other. In every other state there is
    /// nothing to do: no picture, no setting, no message.
    fn chosen_again(self: &Arc<Self>, host: &Arc<dyn Host>) {
        let locks = host.locks();
        let state = told_state(&locks, &self.inner());
        if host.settings().source != WallpaperSource::Drawn || !matches!(state, State::Other | State::Refused) {
            return;
        }
        self.inner().done = None;
        self.ask(host, Kind::Choice, Instant::now());
    }

    /// WowOS itself switches dark mode, to `dark`. No theme of Windows is behind that, which would put up a picture of its own as well, so the
    /// desktop follows with the rest and not after `Pace::settle`. What the displays show is looked at all the same before anything is set.
    fn switched(&self, dark: bool) {
        self.inner().switched = Some((dark, Instant::now()));
    }

    /// Once a look pass: has dark mode, a display or the seed moved since the last picture was drawn? Then a change by itself is asked for, to
    /// begin when `Pace::settle` has gone, or at once when it is WowOS's own switch of dark mode and nothing else.
    fn tick(self: &Arc<Self>, host: &Arc<dyn Host>) {
        let settings = host.settings();
        match settings.source {
            WallpaperSource::Windows => {
                let mut inner = self.inner();
                inner.done = None;
                inner.owed = false;
                return;
            }
            // Windows runs the slideshow, and nothing is drawn by itself. Only a choice that found no display is tried again.
            WallpaperSource::Folder => {
                let owed = {
                    let mut inner = self.inner();
                    inner.done = None;
                    let waiting = inner.retry_after.is_some_and(|after| Instant::now() < after);
                    inner.owed && !inner.quit && !waiting && inner.wish.is_none() && inner.working.is_none()
                };
                if owed && !host.locks().closed() {
                    self.ask(host, Kind::Choice, Instant::now() + self.pace.quiet);
                }
                return;
            }
            WallpaperSource::Drawn => {}
        }
        if host.locks().closed() {
            return;
        }
        let want = Want::of(&settings, dark_of(settings.scheme, host.dark()), &real_displays(&host.displays()), host.today());
        let (owed, own) = {
            let mut inner = self.inner();
            let waiting = inner.retry_after.is_some_and(|after| Instant::now() < after);
            if inner.quit || waiting || inner.wish.is_some() || inner.working.is_some() || inner.done.as_ref() == Some(&want) {
                return;
            }
            let only_dark = inner.done.as_ref().is_some_and(|done| Want { dark: want.dark, ..done.clone() } == want);
            let own = inner.switched.take_if(|(dark, _)| *dark == want.dark).is_some_and(|(_, at)| at.elapsed() < OWN_SWITCH);
            (inner.owed, own && only_dark)
        };
        if owed {
            self.ask(host, Kind::Choice, Instant::now() + self.pace.quiet);
        } else {
            self.ask(host, Kind::Itself, Instant::now() + if own { Duration::ZERO } else { self.pace.settle });
        }
    }

    /// The program ends: whatever is under way is told to stop, and given a moment. What is on the desktop stays.
    fn stop(&self) {
        let waiting = {
            let mut inner = self.inner();
            inner.quit = true;
            if let Some(saving) = &inner.saving {
                saving.cancel.store(true, Ordering::SeqCst);
            }
            std::mem::take(&mut inner.paints)
        };
        for (_, reply) in waiting {
            reply(None);
        }
        let until = Instant::now() + self.pace.leaving;
        while Instant::now() < until {
            let busy = {
                let inner = self.inner();
                inner.working.is_some() || inner.saving.is_some() || inner.painting
            };
            if !busy {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    // Putting back by the button -------------------------------------------------------------------------------------------------------

    /// The button as the page sees it. With the source at `drawn` or `folder` it is a change of the source to `windows`, which `to_windows` makes
    /// and which asks for the rest as any change of it does: the folder's slideshow is WowOS's as well, and what the settings say must be what the
    /// desktop shows (with the source still at `folder` the pictures would be put back and the page would say folder). Nothing is touched while
    /// the locks are closed. With the source at `windows` already it is the worker's own putting back.
    fn restore_button(self: &Arc<Self>, host: &Arc<dyn Host>, to_windows: impl FnOnce()) -> Result<(), String> {
        if matches!(host.settings().source, WallpaperSource::Drawn | WallpaperSource::Folder) {
            if host.locks().closed() {
                return Err("wallpaper:safe".to_owned());
            }
            to_windows();
            return Ok(());
        }
        self.restore(host)
    }

    /// The worker's putting back, with the source at `windows`: after a failure, or a lost settings file.
    fn restore(self: &Arc<Self>, host: &Arc<dyn Host>) -> Result<(), String> {
        if host.locks().closed() {
            return Err("wallpaper:safe".to_owned());
        }
        {
            let inner = self.inner();
            if inner.facts.looked.is_some() && !inner.facts.can_restore {
                return Err("wallpaper:no-record".to_owned());
            }
        }
        self.ask(host, Kind::PutBack, Instant::now());
        Ok(())
    }

    // Saving a copy --------------------------------------------------------------------------------------------------------------------

    /// Starts writing a copy, or stops the one that is under way. Answers at once.
    fn save(self: &Arc<Self>, host: &Arc<dyn Host>, size: Option<SaveSize>) -> Result<(), String> {
        let Some(size) = size else {
            if let Some(saving) = &self.inner().saving {
                saving.cancel.store(true, Ordering::SeqCst);
            }
            return Ok(());
        };
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut inner = self.inner();
            if inner.quit {
                return Err("wallpaper:quitting".to_owned());
            }
            if inner.saving.is_some() {
                return Err("wallpaper:busy".to_owned());
            }
            inner.saving = Some(Saved { size, done: 0.0, cancel: cancel.clone() });
        }
        let (engine, host_for_thread) = (self.clone(), host.clone());
        let spawned = thread::Builder::new().name("wowos-wallpaper-save".into()).spawn(move || engine.saving(&host_for_thread, size, &cancel));
        if let Err(error) = spawned {
            log::warn!("wallpaper: could not start a thread to save a copy: {error}");
            self.inner().saving = None;
            return Err("wallpaper:save-failed".to_owned());
        }
        host.told(&self.compose(host));
        Ok(())
    }

    fn saving(&self, host: &Arc<dyn Host>, size: SaveSize, cancel: &Arc<AtomicBool>) {
        let _com = ComGuard::apartment();
        wallpaper_change::lower_priority();
        let result = self.save_job(host, size, cancel);
        {
            let mut inner = self.inner();
            inner.saving = None;
            match &result {
                Ok(Some((name, path))) => {
                    inner.facts.saved = Some(name.clone());
                    inner.saved_path = Some(path.clone());
                }
                Ok(None) => {}
                Err(Stop::Cancelled) => log::info!("wallpaper: saving a copy was stopped"),
                Err(Stop::Failed(code)) => log::warn!("wallpaper: saving a copy failed: {code}"),
            }
        }
        if !self.inner().quit {
            host.told(&self.compose(host));
        }
    }

    /// Draws the copy beside, in a folder of ours, and then moves it into the album. None when a dry run only said so.
    fn save_job(&self, host: &Arc<dyn Host>, size: SaveSize, cancel: &AtomicBool) -> Result<Option<(String, PathBuf)>, Stop> {
        let settings = host.settings();
        let dark = dark_of(settings.scheme, host.dark());
        let displays = host.displays();
        let main = displays.first().ok_or_else(|| Stop::Failed(NO_DISPLAY.to_owned()))?;
        let (width, height) = size.pixels(main.size());
        let today = host.today();
        let order = order_for(&settings, dark, (width, height), today, 0);
        let (width, height) = drawn_size(&order);
        let extension = extension_of(width, height, MOST_SAVED_PNG_PIXELS);
        let capital = {
            let word = order.design.word();
            format!("{}{}", word[..1].to_uppercase(), &word[1..])
        };
        // The name tells what makes the picture again: the seed that was chosen, the turn of the colours when there is one, and the day when a new
        // picture comes every day.
        let hue = if settings.hue == 0 { String::new() } else { format!(" hue {}", settings.hue) };
        let day = if settings.change == WallpaperChange::Day { format!(" day {today}") } else { String::new() };
        let name = format!(
            "{capital} {} {} {width}x{height} seed {}{hue}{day}.{extension}",
            order.design.set(order.palette).word(),
            if dark { "dark" } else { "light" },
            settings.seed
        );
        let places = host.places();
        fs::create_dir_all(&places.saving).map_err(|error| Stop::Failed(wallpaper_change::disk_code(&error, "wallpaper:folder")))?;
        // What an earlier save left behind, which only this folder holds.
        for entry in fs::read_dir(&places.saving).into_iter().flatten().filter_map(Result::ok) {
            let _ = fs::remove_file(entry.path());
        }
        let beside = places.saving.join(format!("{:016x}.{extension}", order.key()));
        let (mut told_at, mut told_done) = (Instant::now(), 0.0);
        let cancelled = || cancel.load(Ordering::SeqCst) || self.inner().quit;
        paint_to(&order, &beside, MOST_SAVED_PNG_PIXELS, &cancelled, &mut |done| {
            if let Some(saving) = &mut self.inner().saving {
                saving.done = done;
            }
            // The page is told about every few hundredths, and never more often than a few times a second.
            if done - told_done >= 0.02 && told_at.elapsed() >= Duration::from_millis(150) {
                (told_at, told_done) = (Instant::now(), done);
                host.told(&self.compose(host));
            }
        })?;
        let Some(album) = host.album() else {
            let _ = fs::remove_file(&beside);
            return Err(Stop::Failed("wallpaper:no-pictures".to_owned()));
        };
        if dry::would("save a copy of the wallpaper") {
            let _ = fs::remove_file(&beside);
            return Ok(None);
        }
        let path = wallpaper_change::save_copy(&beside, &album, &name).map_err(Stop::Failed)?;
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or(name);
        Ok(Some((name, path)))
    }

    fn show_saved(&self, host: &Arc<dyn Host>) -> Result<(), String> {
        let path = self.inner().saved_path.clone().filter(|path| path.is_file()).ok_or_else(|| "wallpaper:nothing-saved".to_owned())?;
        host.show(&path);
        Ok(())
    }

    // Small pictures for the page --------------------------------------------------------------------------------------------------------

    /// A small picture, drawn on a thread of its own, one at a time, the newest asked for first. That thread never asks Windows, so that a
    /// look at Explorer that hangs cannot hold up the pictures of the designs.
    fn paint(self: &Arc<Self>, ask: Ask, reply: Reply) {
        let mut dropped = Vec::new();
        {
            let mut inner = self.inner();
            if inner.quit {
                drop(inner);
                return reply(None);
            }
            inner.paints.push((ask, reply));
            while inner.paints.len() > MOST_WAITING {
                dropped.push(inner.paints.remove(0).1);
            }
            if !inner.painting {
                inner.painting = true;
                let engine = self.clone();
                let spawned = thread::Builder::new().name("wowos-wallpaper-paint".into()).spawn(move || engine.painting());
                if let Err(error) = spawned {
                    log::warn!("wallpaper: could not start a thread for small pictures: {error}");
                    inner.painting = false;
                    dropped.extend(std::mem::take(&mut inner.paints).into_iter().map(|(_, reply)| reply));
                }
            }
        }
        for reply in dropped {
            reply(None);
        }
    }

    fn painting(&self) {
        let _com = ComGuard::apartment();
        wallpaper_change::lower_priority();
        loop {
            let (next, quit) = {
                let mut inner = self.inner();
                let next = inner.paints.pop();
                if next.is_none() || inner.quit {
                    inner.painting = false;
                }
                (next, inner.quit)
            };
            let Some((ask, reply)) = next else { return };
            if quit {
                return reply(None);
            }
            reply(self.small(&ask));
        }
    }
}

/// Puts what a display's record says into a record that may have one already: the displays are replaced one by one, and how pictures lie and
/// the colour behind stay as the first record has them while some display still shows ours.
fn merge(record: &mut Record, fresh: wallpaper_change::Before, one_shows_ours: bool) {
    let Some(old) = record.before.as_mut() else {
        record.before = Some(fresh);
        return;
    };
    for was in &fresh.displays {
        old.displays.retain(|older| older.monitor != was.monitor);
    }
    let displays = std::mem::take(&mut old.displays).into_iter().chain(fresh.displays.iter().cloned()).collect();
    *old = if one_shows_ours {
        wallpaper_change::Before { displays, ..old.clone() }
    } else {
        wallpaper_change::Before { displays, ..fresh }
    };
}

impl Engine {
    /// One small picture. Drawn designs are the same each time and may be kept; what a display shows is not. What a display shows is only
    /// asked for while it shows WowOS's picture, and is that picture's file as the worker saw it at the last look: Windows is not asked.
    fn small(&self, ask: &Ask) -> Option<Picture> {
        match ask {
            Ask::Design { design, palette, dark, seed, width, height, hue } => {
                let design = Design::from_word(design)?;
                if !shown_designs().any(|info| info.design == design) {
                    return None;
                }
                let order = Order { design, palette: Palette::from_word(palette)?, dark: *dark, seed: *seed, hue: *hue as i16, width: *width, height: *height };
                let painting = Painting::new(&order);
                let (width, height) = (painting.width(), painting.height());
                let mut rows = vec![0u8; width as usize * height as usize * 3];
                painting.rows(0, &mut rows);
                Some(Picture { bytes: jpeg(&rows, width, height)?, keep: true })
            }
            Ask::Now { display, width, height } => {
                let file = self.inner().facts.shown.get(*display)?.clone().filter(|file| file.is_file())?;
                let image = imaging::load_scaled(&file.to_string_lossy(), None, *width, *height).ok()?;
                Some(Picture { bytes: imaging::encode(&image, false, Format::Jpeg).ok()?, keep: false })
            }
        }
    }
}

/// The program's one worker, if it has been needed.
static WORK: Slots = Slots::new("wallpaper", 1);

/// The worker, the record and the small pictures. One lives in `Shared`.
pub struct Wallpapers {
    engine: Arc<Engine>,
}

impl Default for Wallpapers {
    fn default() -> Self {
        Wallpapers { engine: Arc::new(Engine::new(&WORK, Pace::usual())) }
    }
}

fn live(shared: &Arc<Shared>) -> Arc<dyn Host> {
    Arc::new(Live(shared.clone()))
}

impl Wallpapers {
    /// Some `wallpaper.*` setting changed, whichever way (a click, a batch, a reset, an undo, a loaded file, `next-wallpaper`); called by
    /// `commands::after_change` with the group as it was just before and as it is just after. A change from `drawn` to `windows` puts
    /// back what was there, and any other change draws what is wanted, after a moment, and only the newest of a run of them.
    pub fn asked(&self, shared: &Arc<Shared>, before: &WallpaperSettings, after: &WallpaperSettings) {
        self.engine.asked(&live(shared), before, after);
    }

    /// A page wrote `wallpaper.source` = `drawn` where it is that already and changed nothing of the wallpaper: a click on the design that is
    /// chosen already. Called by `commands::after_choice` for `set_setting` and `change_settings` and by nothing else, so that neither the start
    /// of the program, nor a reset, nor Undo, nor an action can draw a picture this way. See `Engine::chosen_again`.
    pub fn chosen_again(&self, shared: &Arc<Shared>) {
        self.engine.chosen_again(&live(shared));
    }

    /// The person chose a folder of pictures and it is kept: see `Engine::folder_chosen`. Called by `choose_pictures` and by nothing else.
    pub fn folder_chosen(&self, shared: &Arc<Shared>) {
        self.engine.folder_chosen(&live(shared));
    }

    /// WowOS is about to switch dark mode itself (the action `toggle-theme`): see `Engine::switched`.
    pub fn switched(&self, dark: bool) {
        self.engine.switched(dark);
    }

    /// Called by every pass of the look thread: the place to compare the theme, the date and the displays with what was drawn for, and to
    /// ask for a change by itself when dark mode, a day or a display has moved. Does not wait.
    pub fn tick(&self, shared: &Arc<Shared>) {
        self.engine.tick(&live(shared));
    }

    /// The program ends: the worker is told and given a moment. What is on the desktop stays, as dark mode does. Called by `shell::stop`
    /// on the main thread, which holds the ending's clock: it does not wait for long.
    pub fn stop(&self) {
        self.engine.stop();
    }

    /// What the Wallpaper page shows. Never asks Windows: what the displays show was looked at by the worker, which is asked to look again
    /// when that was long ago.
    pub fn info(&self, shared: &Arc<Shared>) -> Result<WallpaperInfo, String> {
        Ok(self.engine.info(&live(shared)))
    }

    /// Puts back what was there before WowOS's picture, from the record; works with the source at `windows` already. The command does not
    /// ask `dry::would`: the function that calls `wallpaper_change::put_back(` does, in its own body and before the call, and the dry-switch
    /// test of `commands.rs` holds every source file to that. The answer for the page is a refusal as a code word.
    pub fn restore(&self, shared: &Arc<Shared>) -> Result<(), String> {
        let host = live(shared);
        self.engine.restore_button(&host, || commands::make_change(shared, |settings| settings.wallpaper.source = WallpaperSource::Windows))
    }

    /// Saves a copy at `size` into Pictures (into the profile's folder under a profile); none stops the one that is under way. Answers at
    /// once, and the progress comes in [`CHANGED`]. A save that is under way is refused as busy.
    pub fn save(&self, shared: &Arc<Shared>, size: Option<SaveSize>) -> Result<(), String> {
        self.engine.save(&live(shared), size)
    }

    /// Shows the file that was saved last in its folder.
    pub fn show_saved(&self, shared: &Arc<Shared>) -> Result<(), String> {
        self.engine.show_saved(&live(shared))
    }

    /// Another One, the action `next-wallpaper`: a new `wallpaper.seed`, and nothing when WowOS does not draw the wallpaper. It writes a
    /// setting only; the drawing follows from the change, through `asked`.
    pub fn next(&self, shared: &Arc<Shared>) -> Result<(), String> {
        if shared.settings().wallpaper.source != WallpaperSource::Drawn {
            return Ok(());
        }
        commands::make_change(shared, |settings| settings.wallpaper.seed = next_seed(settings.wallpaper.seed));
        Ok(())
    }

    /// A small picture for the page of the Settings window, asked for by an address that `ask_of` has read (an address that does not read is
    /// answered as not found before this). Drawn on a thread of its own, one at a time, the newest asked for first; the reply may come
    /// from there.
    pub fn paint(&self, ask: Ask, reply: Reply) {
        self.engine.paint(ask, reply);
    }

    /// The line of `--report`: the state, how many pictures are kept and how many bytes they take. No path, no name of a design that the
    /// person made. Nothing is read from the disk for it: the numbers are those of the last tidying.
    pub fn line(&self) -> String {
        self.engine.line()
    }
}

/// The errand `--restore-wallpaper` of the uninstaller: puts back what was there from the record, in a process of its own that has no
/// window and no copy of the program to ask. The exit code says whether what WowOS keeps is still needed: see [`errand`].
pub fn restore_errand() -> i32 {
    // The errand has no safe mode of its own; a profile folder or a dry run leaves the person's desktop alone, as everything else does.
    let locks = Locks::now(false);
    if locks.closed() {
        log::info!("wallpaper restore requested: a profile folder is in use, so the desktop is left alone");
        return 0;
    }
    let _com = ComGuard::apartment();
    let desktop = match Explorer::open() {
        Ok(desktop) => desktop,
        Err(code) => {
            log::warn!("wallpaper restore requested: {code}");
            return 1;
        }
    };
    let Some(album) = album() else {
        log::warn!("wallpaper restore requested: there is no Pictures folder");
        return 1;
    };
    errand(&desktop, &Places::real(), &album)
}

/// What the errand does with a desktop. After it the uninstaller deletes everything that WowOS keeps, unless it ends with 1:
/// 0: nothing is owed, or it was put back, and nobody's picture is left only with us;
/// 1: it could not be done now (Explorer does not answer, a record that does not read, a disk that is full): what we keep must stay;
/// 2: a picture whose own file is gone or has changed was left only with us, and is in Pictures now. That may be one that a display shows since it
///    was put back from our copy, one for a display that is not attached, or one that was kept from an earlier time.
/// Needs COM.
fn errand(desktop: &dyn Desktop, places: &Places, album: &Path) -> i32 {
    let done = give_back(desktop, places).and_then(|given| Ok((move_out(desktop, places, album)?, given)));
    log::info!("wallpaper restore requested: (pictures that were left only with WowOS, putting back) = {done:?}");
    match done {
        Ok((0, Given::Partly)) | Err(_) => 1,
        Ok((0, _)) => 0,
        Ok(_) => 2,
    }
}

/// Saves into Pictures every picture that may be left only with us, and has a display that shows it from our folder show the saved one. How many
/// there are. One that is in Pictures already is not saved a second time.
fn move_out(desktop: &dyn Desktop, places: &Places, album: &Path) -> Result<usize, String> {
    let known: Vec<Was> = match wallpaper_change::load_record(&places.record) {
        Found::Ours(record) => record.before.map(|before| before.displays).unwrap_or_default(),
        _ => Vec::new(),
    };
    let mut left = wallpaper_change::copies_left(&places.copies, &known);
    // A picture of a plain colour is nobody's: it is only saved for a display that shows it, which would name a file that is gone.
    let shown = all_named(desktop);
    let is_shown = |copy: &Path| shown.as_ref().map_or(true, |shown| shown.iter().any(|named| wallpaper_change::same_path(named, &copy.to_string_lossy())));
    left.retain(|copy| !wallpaper_change::is_plain_picture(copy) || is_shown(copy));
    if left.is_empty() || dry::would("save the pictures from before into Pictures") {
        return Ok(0);
    }
    let failed = |error: std::io::Error| wallpaper_change::disk_code(&error, "wallpaper:save-failed");
    fs::create_dir_all(&places.saving).map_err(failed)?;
    for copy in &left {
        let bytes = fs::read(copy).map_err(failed)?;
        let mut there = fs::read_dir(album).into_iter().flatten().filter_map(Result::ok).filter(|entry| entry.metadata().is_ok_and(|meta| meta.len() == bytes.len() as u64));
        let saved = there.find(|entry| fs::read(entry.path()).is_ok_and(|other| other == bytes)).map(|entry| entry.path());
        let file = match saved {
            Some(file) => file,
            None => {
                let ending = copy.extension().map_or("jpg".to_owned(), |ending| ending.to_string_lossy().into_owned());
                let beside = places.saving.join(format!("before.{ending}"));
                fs::write(&beside, &bytes).map_err(failed)?;
                wallpaper_change::save_copy(&beside, album, &format!("Wallpaper from before.{ending}"))?
            }
        };
        for monitor in desktop.monitors()? {
            if wallpaper_change::same_path(&desktop.named(&monitor.id)?, &copy.to_string_lossy()) {
                wallpaper_change::set_picture(desktop, &monitor.id, &file, desktop.position()?)?;
            }
        }
    }
    Ok(left.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design(design: &str, palette: &str, dark: bool, seed: u32, width: u32, height: u32, hue: i32) -> Ask {
        Ask::Design { design: design.into(), palette: palette.into(), dark, seed, width, height, hue }
    }

    #[test]
    fn the_address_of_a_design_is_read_with_its_words_its_seed_its_size_and_its_hue() {
        assert_eq!(ask_of("/haze/blue/dark/42", Some("w=320&h=200&hue=-30")), Some(design("haze", "blue", true, 42, 320, 200, -30)));
        assert_eq!(ask_of("ridges/rose/light/7", Some("h=100&w=160")), Some(design("ridges", "rose", false, 7, 160, 100, 0)), "the toolkit's path has no first slash");
    }

    #[test]
    fn numbers_that_do_not_fit_are_brought_into_range_and_what_does_not_read_is_nothing() {
        // The seed, the sides and the hue are clamped, never refused.
        assert_eq!(ask_of("/silk/green/dark/0", Some("w=9999&h=0&hue=900")), Some(design("silk", "green", true, 1, 640, 1, 180)));
        assert_eq!(ask_of("/silk/green/dark/99999999999", Some("w=2&h=2&hue=-900")), Some(design("silk", "green", true, 1_000_000, 2, 2, -180)));
        // A size is needed, and so are four parts and a scheme that is one.
        assert_eq!(ask_of("/haze/blue/dark/42", None), None);
        assert_eq!(ask_of("/haze/blue/dark/42", Some("w=320")), None);
        assert_eq!(ask_of("/haze/blue/dim/42", Some("w=320&h=200")), None);
        assert_eq!(ask_of("/haze/blue/dark", Some("w=320&h=200")), None);
        assert_eq!(ask_of("/haze/blue/dark/42/more", Some("w=320&h=200")), None);
        assert_eq!(ask_of("/haze/blue/dark/x", Some("w=320&h=200")), None);
        assert_eq!(ask_of("", None), None);
    }

    #[test]
    fn a_word_is_a_few_lower_case_letters_and_never_a_path() {
        for bad in ["..", "Haze", "ha ze", "ha%20ze", "ha.ze", "", "abcdefghijklmnopq"] {
            assert_eq!(ask_of(&format!("/{bad}/blue/dark/1"), Some("w=1&h=1")), None, "{bad:?}");
            assert_eq!(ask_of(&format!("/haze/{bad}/dark/1"), Some("w=1&h=1")), None, "{bad:?}");
        }
        assert!(ask_of("/abcdefghijklmnop/blue/dark/1", Some("w=1&h=1")).is_some());
    }

    #[test]
    fn what_a_display_shows_now_is_asked_for_by_its_place_in_the_list() {
        assert_eq!(ask_of("/now/1", Some("w=300&h=200")), Some(Ask::Now { display: 1, width: 300, height: 200 }));
        assert_eq!(ask_of("/now/-1", Some("w=300&h=200")), None);
        assert_eq!(ask_of("/now/one", Some("w=300&h=200")), None);
        assert_eq!(ask_of("/now", Some("w=300&h=200")), None);
    }

    #[test]
    fn another_one_is_another_seed_in_the_range_whatever_comes_in() {
        for seed in [0, 1, 2, 999_999, 1_000_000, 1_000_001, u32::MAX] {
            let next = next_seed(seed);
            assert!(SEEDS.contains(&next), "{seed} -> {next}");
            assert_ne!(next, seed, "{seed}");
            assert_eq!(next, next_seed(seed), "the same one every time");
        }
        // Not the next number, and no picture comes round again within the first hundred times of pressing.
        assert_ne!(next_seed(5), 6);
        let (mut seed, mut seen) = (1, std::collections::HashSet::new());
        for _ in 0..100 {
            assert!(seen.insert(seed), "{seed} came twice");
            seed = next_seed(seed);
        }
    }

    #[test]
    fn what_the_page_is_told_has_the_names_of_the_interface_and_no_path() {
        let info = WallpaperInfo {
            designs: vec![DesignEntry {
                id: "haze".into(),
                palettes: vec![PaletteEntry { id: "blue".into(), light: vec!["#aabbcc".into()], dark: vec!["#112233".into()] }],
            }],
            displays: vec![DisplayEntry { width: 1920, height: 1200, ours: true }],
            state: State::Other,
            folder: Some("Holiday".into()),
            problem: Some(Problem::Empty),
            can_restore: true,
            spotlight: true,
            last: vec![Made { design: "silk".into(), palette: "rose".into(), seed: 9, hue: -10 }],
            saving: Some(Saving { size: SaveSize::K4, done: 0.5 }),
            saved: Some("Haze blue 4k.png".into()),
        };
        let told = serde_json::to_value(&info).unwrap();
        assert_eq!(
            told,
            serde_json::json!({
                "designs": [{ "id": "haze", "palettes": [{ "id": "blue", "light": ["#aabbcc"], "dark": ["#112233"] }] }],
                "displays": [{ "width": 1920, "height": 1200, "ours": true }],
                "state": "other",
                "folder": "Holiday",
                "problem": "empty",
                "canRestore": true,
                "spotlight": true,
                "last": [{ "design": "silk", "palette": "rose", "seed": 9, "hue": -10 }],
                "saving": { "size": "4k", "done": 0.5 },
                "saved": "Haze blue 4k.png"
            })
        );
        let words = [State::Idle, State::Drawing, State::Other, State::Refused, State::Safe].map(|state| serde_json::to_value(state).unwrap());
        assert_eq!(words, ["idle", "drawing", "other", "refused", "safe"].map(serde_json::Value::from));
        let problems = [Problem::Gone, Problem::Empty].map(|problem| serde_json::to_value(problem).unwrap());
        assert_eq!(problems, ["gone", "empty"].map(serde_json::Value::from));
        assert_eq!(serde_json::to_value(WallpaperInfo::default()).unwrap()["problem"], serde_json::Value::Null);
    }

    #[test]
    fn the_names_of_the_scheme_the_event_and_the_window_are_the_ones_the_pages_and_the_policy_have() {
        let stand_in = include_str!("../../ui/src/lib/mock/wallpaper.ts");
        assert!(stand_in.contains(CHANGED), "the stand-in sends {CHANGED}");
        assert!(include_str!("../tauri.conf.json").contains(&format!("http://{SCHEME}.localhost")), "the policy lets the pictures in");
    }

    /// The texts of the installer are the person's too: the spelling is the program's, which is that of Windows' own pages.
    #[test]
    fn put_back_goes_through_the_button_that_ends_the_programs_own_pictures_first() {
        let own = include_str!("wallpapers.rs");
        let button = &own[own.find("    pub fn restore(&self, shared: &Arc<Shared>)").unwrap()..];
        let button = &button[..button.find("\n    }\n").unwrap()];
        assert!(button.contains("self.engine.restore_button(&host, || commands::make_change(") && button.contains("source = WallpaperSource::Windows"), "{button}");
    }

    #[test]
    fn the_texts_of_the_installer_are_spelled_as_the_program_spells_them() {
        let script = include_str!("../installer/hooks.nsh");
        assert!(script.contains("Settings, Personalization, Taskbar, Taskbar behaviors."));
        assert!(script.contains("Windows Settings, Personalization, Background,"));
        let others = ["isation", "behaviour", "colour", "centre", "licence", "programme", "grey", "catalogue", "favour", "neighbour", "organis", "recognis"];
        let said: Vec<&str> = script.lines().map(str::trim_start).filter(|line| line.starts_with("MessageBox") || line.starts_with("DetailPrint")).collect();
        // So that the check cannot come to look at nothing.
        assert!(said.len() >= 20, "only {} lines that say something to the person were found", said.len());
        for line in said {
            for word in others {
                assert!(!line.to_lowercase().contains(word), "`{word}` in a text of the installer: {line}");
            }
        }
    }

    #[test]
    fn the_sizes_of_a_saved_copy_are_the_words_of_the_interface() {
        let read = |word: &str| serde_json::from_value::<SaveSize>(serde_json::json!(word)).ok();
        assert_eq!(
            ["display", "4k", "5k", "6k", "8k"].map(read),
            [Some(SaveSize::Display), Some(SaveSize::K4), Some(SaveSize::K5), Some(SaveSize::K6), Some(SaveSize::K8)]
        );
        assert_eq!(read("2k"), None);
        assert_eq!(read("K4"), None);
    }

    // The worker, against a desktop that exists only in memory -------------------------------------------------------------------------------------

    use std::sync::atomic::{AtomicU32, AtomicUsize};

    use wowos_shell::wallpaper_change::{Before, Pretend, Was};

    const ONE: &str = r"\\?\DISPLAY#ONE#1&aa&0&UID1#{e6f07b5f}";
    const TWO: &str = r"\\?\DISPLAY#TWO#1&bb&0&UID2#{e6f07b5f}";

    /// A test run with `WOWOS_DRY=1` sets nothing by design, so there is nothing for these to see.
    fn dry_run() -> bool {
        dry::is_on()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-wallpapers-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The program as the worker sees it, with settings, themes and displays that a test changes by hand.
    struct Fake {
        settings: Mutex<WallpaperSettings>,
        dark: AtomicBool,
        displays: Mutex<Vec<Place>>,
        locks: Mutex<Locks>,
        places: Places,
        desktop: Pretend,
        album: PathBuf,
        told: Mutex<Vec<WallpaperInfo>>,
        pokes: AtomicUsize,
        busy: AtomicBool,
        shown: Mutex<Vec<PathBuf>>,
        today: AtomicU32,
        folder: Mutex<Option<PathBuf>>,
    }

    impl Host for Fake {
        fn settings(&self) -> WallpaperSettings {
            lock(&self.settings).clone()
        }
        fn dark(&self) -> bool {
            self.dark.load(Ordering::SeqCst)
        }
        fn displays(&self) -> Vec<Place> {
            lock(&self.displays).clone()
        }
        fn locks(&self) -> Locks {
            *lock(&self.locks)
        }
        fn places(&self) -> Places {
            self.places.clone()
        }
        fn desktop(&self) -> Result<Box<dyn Desktop>, String> {
            Ok(Box::new(self.desktop.clone()))
        }
        fn busy(&self) -> bool {
            self.busy.load(Ordering::SeqCst)
        }
        fn album(&self) -> Option<PathBuf> {
            Some(self.album.clone())
        }
        fn told(&self, info: &WallpaperInfo) {
            lock(&self.told).push(info.clone());
        }
        fn poke(&self) {
            self.pokes.fetch_add(1, Ordering::SeqCst);
        }
        fn show(&self, file: &Path) {
            lock(&self.shown).push(file.to_path_buf());
        }
        fn today(&self) -> u32 {
            self.today.load(Ordering::SeqCst)
        }
        fn folder(&self) -> Option<PathBuf> {
            lock(&self.folder).clone()
        }
    }

    fn quick() -> Pace {
        Pace {
            quiet: Duration::from_millis(30),
            busy: Duration::from_millis(300),
            retry: Duration::from_millis(400),
            settle: Duration::from_millis(30),
            step: Duration::from_millis(5),
            given_up: Duration::from_secs(60),
            leaving: Duration::from_millis(300),
            stale: Duration::from_millis(200),
        }
    }

    fn slots() -> &'static Slots {
        Box::leak(Box::new(Slots::new("test wallpaper", 1)))
    }

    struct Rig {
        dir: PathBuf,
        fake: Arc<Fake>,
        host: Arc<dyn Host>,
        engine: Arc<Engine>,
        mine: Vec<PathBuf>,
    }

    /// Display sizes of the pretend desktop: each shows a picture of the person's own, which is a JPEG so that it is not taken for ours.
    fn rig(name: &str, sizes: &[(i32, i32)]) -> Rig {
        let dir = scratch(name);
        let mut found = Vec::new();
        let mut places = Vec::new();
        let (mut left, ids) = (0, [ONE, TWO]);
        for (n, (width, height)) in sizes.iter().enumerate() {
            let bounds = PxRect::new(left, 0, left + width, *height);
            found.push((ids[n], bounds));
            places.push(Place { id: format!(r"\\.\DISPLAY{}", n + 1), bounds, pretend: false });
            left += width;
        }
        let desktop = Pretend::new(&found);
        let mut mine = Vec::new();
        for (n, (id, bounds)) in found.iter().enumerate() {
            let file = dir.join(format!("mine-{n}.png"));
            plain(&file, bounds.width() as u32, bounds.height() as u32, (200 - 60 * n as u8, 90, 40));
            desktop.choose(id, &file.to_string_lossy());
            mine.push(file);
        }
        let fake = Arc::new(Fake {
            settings: Mutex::new(WallpaperSettings::default()),
            dark: AtomicBool::new(true),
            displays: Mutex::new(places),
            locks: Mutex::new(Locks { safe: false, profile: false, may: false }),
            places: Places { album: Some(dir.join("Pictures").join("WowOS")), ..Places::under(&dir.join("data")) },
            desktop,
            album: dir.join("Pictures").join("WowOS"),
            told: Mutex::new(Vec::new()),
            pokes: AtomicUsize::new(0),
            busy: AtomicBool::new(false),
            shown: Mutex::new(Vec::new()),
            today: AtomicU32::new(20_261_226),
            folder: Mutex::new(None),
        });
        let host: Arc<dyn Host> = fake.clone();
        Rig { dir, fake, host, engine: Arc::new(Engine::new(slots(), quick())), mine }
    }

    /// A picture of one colour, written as the person's own would be.
    fn plain(path: &Path, width: u32, height: u32, rgb: (u8, u8, u8)) {
        let _com = ComGuard::apartment();
        let mut writer = RowWriter::create(path, Format::Png, width, height, 0.0).unwrap();
        let row: Vec<u8> = (0..width).flat_map(|_| [rgb.2, rgb.1, rgb.0]).collect();
        for _ in 0..height {
            writer.rows(&row).unwrap();
        }
        writer.finish().unwrap();
    }

    impl Rig {
        /// The program as it is after a restart: a worker that knows nothing, over what is on the disk and on the desktop.
        fn restarted(&self) -> Rig {
            Rig { dir: self.dir.clone(), fake: self.fake.clone(), host: self.host.clone(), engine: Arc::new(Engine::new(slots(), quick())), mine: self.mine.clone() }
        }

        /// Changes a setting the way the program does: the settings are changed, and the worker is told what they were and are.
        fn change(&self, edit: impl FnOnce(&mut WallpaperSettings)) {
            let before = self.fake.settings();
            edit(&mut lock(&self.fake.settings));
            self.engine.asked(&self.host, &before, &self.fake.settings());
        }

        fn drawn(&self) {
            self.change(|settings| settings.source = WallpaperSource::Drawn);
        }

        /// Waits until the worker has nothing more to do.
        fn settle(&self) {
            let started = Instant::now();
            loop {
                let busy = {
                    let inner = self.engine.inner();
                    inner.working.is_some() || inner.wish.is_some() || inner.saving.is_some() || inner.painting
                };
                if !busy {
                    return;
                }
                assert!(started.elapsed() < Duration::from_secs(60), "the worker did not come to rest");
                thread::sleep(Duration::from_millis(10));
            }
        }

        fn record(&self) -> Record {
            match wallpaper_change::load_record(&self.fake.places.record) {
                Found::Ours(record) => record,
                other => panic!("no record of ours: {other:?}"),
            }
        }

        fn shows(&self, display: usize) -> String {
            self.fake.desktop.shows([ONE, TWO][display])
        }

        /// The pictures of ours on the disk, by name.
        fn files(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(&self.fake.places.pictures)
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| wallpaper_change::is_our_name(name))
                .collect();
            names.sort();
            names
        }

        fn sets(&self) -> usize {
            self.fake.desktop.stage.lock().unwrap().done.iter().filter(|call| call.starts_with("set ")).count()
        }

        fn tick(&self) {
            self.engine.tick(&self.host);
        }

        fn info(&self) -> WallpaperInfo {
            self.engine.compose(&self.host)
        }

        fn is_ours(&self, display: usize) -> bool {
            wallpaper_change::is_in_our_folder(&self.shows(display), &self.fake.places.pictures)
        }
    }

    #[test]
    fn a_choice_draws_a_picture_of_the_display_s_own_size_records_what_was_there_and_sets_it() {
        if dry_run() {
            return;
        }
        let rig = rig("choice", &[(96, 60)]);
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0), "{}", rig.shows(0));
        let shown = PathBuf::from(rig.shows(0));
        let _com = ComGuard::apartment();
        assert_eq!(imaging::dimensions(&shown.to_string_lossy()).unwrap(), (96, 60), "exactly the display's pixels");
        assert_eq!(&fs::read(&shown).unwrap()[..4], b"\x89PNG", "a PNG for a display of this size");
        // Blue is blue in the file that Windows is given: the rows come from the painter blue first and are written so.
        let (small, sum) = (imaging::load_scaled(&shown.to_string_lossy(), None, 24, 15).unwrap(), |image: &Image, channel: usize| {
            image.bgra.chunks_exact(4).map(|pixel| u64::from(pixel[channel])).sum::<u64>()
        });
        assert!(sum(&small, 0) > sum(&small, 2), "a blue picture has more blue than red in it");
        let record = rig.record();
        let before = record.before.as_ref().expect("the record");
        assert_eq!(before.displays[0].named, rig.mine[0].to_string_lossy());
        assert_eq!(record.file_of(ONE), shown.file_name().and_then(|name| name.to_str()));
        assert_eq!(record.last, [Made { design: "haze".into(), palette: "blue".into(), seed: 1, hue: 0 }]);
        let info = rig.info();
        assert_eq!((info.state, info.can_restore, info.displays[0].ours), (State::Idle, true, true));
        assert!(rig.fake.pokes.load(Ordering::SeqCst) >= 1, "the look thread is told");
        assert!(!lock(&rig.fake.told).is_empty(), "and so is the page");
    }

    #[test]
    fn the_record_stands_on_the_disk_with_its_copies_before_the_first_picture_is_set() {
        if dry_run() {
            return;
        }
        let rig = rig("record-first", &[(64, 40)]);
        let seen: Arc<Mutex<Vec<(bool, bool)>>> = Arc::default();
        let (record, copies, spy_seen) = (rig.fake.places.record.clone(), rig.fake.places.copies.clone(), seen.clone());
        rig.fake.desktop.stage.lock().unwrap().on_set = Some(Arc::new(move |_, _| {
            let on_disk = match wallpaper_change::load_record(&record) {
                Found::Ours(record) => record.before.is_some_and(|before| {
                    before.displays.iter().all(|was| was.copy.as_ref().is_some_and(|copy| copies.join(copy).is_file()))
                }),
                _ => false,
            };
            lock(&spy_seen).push((on_disk, record.with_extension("json.new").exists()));
        }));
        rig.drawn();
        rig.settle();
        assert_eq!(*lock(&seen), [(true, false)], "the record and its copies were whole on the disk when the picture was set, and nothing was half written");
    }

    #[test]
    fn twenty_quick_clicks_make_one_picture_and_one_setting() {
        if dry_run() {
            return;
        }
        let rig = rig("clicks", &[(64, 40)]);
        rig.drawn();
        for number in 2..=21 {
            rig.change(|settings| settings.seed = number);
        }
        rig.settle();
        assert_eq!(rig.sets(), 1, "only the newest was drawn and set");
        let names = rig.files();
        assert!(names.len() <= 2, "the picture and its twin: {names:?}");
        let order = order_for(&rig.fake.settings(), true, (64, 40), rig.fake.today(), 0);
        assert!(rig.shows(0).ends_with(&file_name(&order)), "the one of seed 21");
        assert_eq!(rig.record().last.len(), 1, "a run of clicks is one picture");
    }

    #[test]
    fn by_itself_a_display_is_changed_only_while_it_shows_ours_and_a_moved_copy_still_counts() {
        if dry_run() {
            return;
        }
        let rig = rig("itself", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let dark = rig.shows(0);
        // Dark mode goes off: the twin is there already, and the display shows it by itself.
        rig.fake.dark.store(false, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        let light = rig.shows(0);
        assert_ne!(light, dark);
        assert!(rig.is_ours(0) && rig.sets() == 2);
        // Another program puts up a copy of ours, moved a little, with the loss of a JPEG, under a name of its own.
        let _com = ComGuard::apartment();
        let source = imaging::load_scaled(&light, None, 64, 40).unwrap();
        let mut moved = Image::new(64, 40);
        // Moved three pixels to the right, what leaves on one side coming in on the other.
        moved.blit(&source, 3, 0);
        moved.blit(&source, 3 - 64, 0);
        let copy = rig.dir.join("Shift-0.jpg");
        fs::write(&copy, imaging::encode(&moved, false, Format::Jpeg).unwrap()).unwrap();
        rig.fake.desktop.choose(ONE, &copy.to_string_lossy());
        rig.fake.dark.store(true, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert_eq!(rig.shows(0), dark, "it was known for ours, and was changed");
        // The person chooses a picture of their own: it stays, however the theme goes, and the page says so.
        let theirs = rig.dir.join("theirs.png");
        plain(&theirs, 64, 40, (250, 250, 20));
        rig.fake.desktop.choose(ONE, &theirs.to_string_lossy());
        let sets = rig.sets();
        rig.fake.dark.store(false, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert_eq!((rig.shows(0), rig.sets()), (theirs.to_string_lossy().into_owned(), sets));
        assert_eq!(rig.info().state, State::Other);
        assert!(!rig.info().displays[0].ours);
        // And it is not looked at again every second.
        let asked = rig.fake.desktop.stage.lock().unwrap().asked;
        for _ in 0..5 {
            rig.tick();
        }
        rig.settle();
        assert_eq!(rig.fake.desktop.stage.lock().unwrap().asked, asked);
    }

    #[test]
    fn dark_mode_switched_ten_times_quickly_ends_on_the_right_picture_without_drawing_more_than_two() {
        if dry_run() {
            return;
        }
        let rig = rig("ten-times", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        for round in 0..10 {
            rig.fake.dark.store(round % 2 == 1, Ordering::SeqCst);
            rig.tick();
            thread::sleep(Duration::from_millis(3));
        }
        rig.settle();
        // The last round was the ninth, which is odd: dark.
        rig.tick();
        rig.settle();
        let settings = rig.fake.settings();
        assert!(rig.shows(0).ends_with(&file_name(&order_for(&settings, true, (64, 40), rig.fake.today(), 0))));
        assert!(rig.files().len() <= 2, "one picture and its twin, however often it was switched: {:?}", rig.files());
        assert!(rig.sets() <= 11);
    }

    #[test]
    fn the_source_switched_to_and_fro_while_it_draws_ends_as_the_last_switch_says_with_the_old_picture_safe() {
        if dry_run() {
            return;
        }
        for ends_drawn in [false, true] {
            let rig = rig(&format!("to-and-fro-{ends_drawn}"), &[(480, 300)]);
            for _ in 0..4 {
                rig.drawn();
                thread::sleep(Duration::from_millis(15));
                rig.change(|settings| settings.source = WallpaperSource::Windows);
                thread::sleep(Duration::from_millis(15));
            }
            if ends_drawn {
                rig.drawn();
            }
            rig.settle();
            if ends_drawn {
                assert!(rig.is_ours(0));
                assert_eq!(rig.record().before.unwrap().displays[0].named, rig.mine[0].to_string_lossy(), "what was there was recorded, and never our own picture");
            } else {
                assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy(), "put back, or never taken");
                assert!(!rig.info().can_restore);
            }
        }
    }

    /// A change by a worker that is cut off at the nth step, and what the desktop and the record are like then.
    fn cut_at(nth: usize, name: &str) -> (Rig, bool) {
        let rig = rig(name, &[(64, 40)]);
        let count = Arc::new(AtomicUsize::new(0));
        let fired = Arc::new(AtomicBool::new(false));
        let (counter, flag) = (count.clone(), fired.clone());
        *lock(&rig.engine.cut) = Some(Arc::new(move |_: Step| {
            let at = counter.fetch_add(1, Ordering::SeqCst);
            if at == nth {
                flag.store(true, Ordering::SeqCst);
            }
            at == nth
        }));
        rig.drawn();
        rig.settle();
        (rig, fired.load(Ordering::SeqCst))
    }

    #[test]
    fn power_goes_at_every_step_of_a_change_and_the_old_picture_can_still_be_put_back() {
        if dry_run() {
            return;
        }
        let mut cuts = 0;
        for nth in 0..12 {
            let (cut, fired) = cut_at(nth, &format!("power-{nth}"));
            if !fired {
                // The change ran to its end without a cut: there are no more steps to cut at.
                assert!(cut.is_ours(0));
                break;
            }
            cuts += 1;
            // The program starts again. The desktop shows the person's picture or a whole picture of ours, never half of anything.
            let again = cut.restarted();
            let shown = cut.shows(0);
            if cut.is_ours(0) {
                assert!(Path::new(&shown).is_file(), "step {nth}: ours is up and its file is there");
            } else {
                assert_eq!(shown, cut.mine[0].to_string_lossy(), "step {nth}");
            }
            assert!(cut.files().iter().all(|name| !name.ends_with(".new")) || cut.fake.places.pictures.exists());
            // The old picture can be put back whatever the step was.
            again.change(|settings| settings.source = WallpaperSource::Drawn);
            again.change(|settings| settings.source = WallpaperSource::Windows);
            again.settle();
            assert_eq!(again.shows(0), cut.mine[0].to_string_lossy(), "step {nth}: back to the person's picture");
            // And the change can simply be done again.
            again.change(|settings| settings.source = WallpaperSource::Drawn);
            again.settle();
            assert!(again.is_ours(0), "step {nth}");
            assert_eq!(again.record().before.unwrap().displays[0].named, cut.mine[0].to_string_lossy());
        }
        assert!(cuts >= 5, "only {cuts} steps were cut at");
    }

    /// What another program that protects an OLED screen does with a picture that is up: it puts up a copy of it moved by three pixels, as
    /// `Shift-0-0.jpg`, and keeps a full copy beside it as `Origin-0.jpg`. Both are made of what the display showed, which is ours.
    fn put_up_a_moving_copy_of(rig: &Rig, shown: &str, (width, height): (u32, u32)) {
        let _com = ComGuard::apartment();
        let source = imaging::load_scaled(shown, None, width, height).unwrap();
        fs::write(rig.dir.join("Origin-0.jpg"), imaging::encode(&source, false, Format::Jpeg).unwrap()).unwrap();
        let mut moved = Image::new(width, height);
        moved.blit(&source, 3, 0);
        moved.blit(&source, 3 - width as i32, 0);
        let shift = rig.dir.join("Shift-0-0.jpg");
        fs::write(&shift, imaging::encode(&moved, false, Format::Jpeg).unwrap()).unwrap();
        rig.fake.desktop.choose(ONE, &shift.to_string_lossy());
    }

    #[test]
    fn a_plain_colour_from_before_does_not_hide_the_picture_the_person_chose_for_another_display() {
        if dry_run() {
            return;
        }
        let rig = rig("colour-only", &[(64, 40), (64, 40)]);
        {
            let mut stage = rig.fake.desktop.stage.lock().unwrap();
            stage.kind = Some(1);
            stage.colour = (40, 50, 60);
            stage.named.iter_mut().for_each(|slot| slot.1.clear());
        }
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0) && rig.is_ours(1));
        rig.fake.desktop.choose(TWO, &rig.mine[1].to_string_lossy());
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert_eq!(rig.shows(1), rig.mine[1].to_string_lossy(), "the person's own picture is still there");
        assert!(!rig.is_ours(0) && !rig.shows(0).is_empty(), "and the first display has a picture of its colour: {}", rig.shows(0));
        assert_eq!((rig.info().state, rig.record().before), (State::Idle, None));
        // The uninstaller deletes our folders next: a display that shows a file in them gets it from Pictures.
        assert_eq!(rig.errand(), 2);
        assert!(rig.shows(0).starts_with(&*rig.fake.album.to_string_lossy()), "{}", rig.shows(0));
    }

    /// Two displays that were a plain colour, after WowOS's pictures, a picture of the person's own on the second, and the way back: the first shows a
    /// small picture of its colour, from our folder of copies.
    fn with_a_picture_of_a_plain_colour(name: &str) -> Rig {
        let rig = rig(name, &[(64, 40), (64, 40)]);
        {
            let mut stage = rig.fake.desktop.stage.lock().unwrap();
            stage.kind = Some(1);
            stage.colour = (40, 50, 60);
            stage.named.iter_mut().for_each(|slot| slot.1.clear());
        }
        rig.drawn();
        rig.settle();
        rig.fake.desktop.choose(TWO, &rig.mine[1].to_string_lossy());
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert!(Path::new(&rig.shows(0)).starts_with(&rig.fake.places.copies), "{}", rig.shows(0));
        rig
    }

    #[test]
    fn a_picture_of_a_plain_colour_that_nobody_shows_is_not_saved_as_the_persons_old_wallpaper() {
        if dry_run() {
            return;
        }
        let rig = with_a_picture_of_a_plain_colour("colour-not-saved");
        rig.fake.desktop.choose(ONE, &rig.mine[0].to_string_lossy());
        assert_eq!(rig.errand(), 0, "nothing of the person's was left only with us");
        assert!(!rig.fake.album.exists());
    }

    #[test]
    fn a_lost_record_does_not_put_a_picture_of_a_plain_colour_among_what_is_kept_for_the_person() {
        if dry_run() {
            return;
        }
        let rig = with_a_picture_of_a_plain_colour("colour-not-kept");
        fs::remove_file(&rig.fake.places.record).unwrap();
        rig.fake.desktop.choose(ONE, &rig.mine[0].to_string_lossy());
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0));
        assert!(!rig.fake.places.copies.with_file_name("before (kept)").exists());
    }

    #[test]
    fn a_picture_that_is_shown_from_our_copy_can_be_changed_and_comes_back_though_the_record_is_lost() {
        if dry_run() {
            return;
        }
        let rig = rig("shown-from-the-copy", &[(64, 40)]);
        let picture = fs::read(&rig.mine[0]).unwrap();
        rig.drawn();
        rig.settle();
        // The person's file is gone, so the way back leads to our copy of it. Then the record is lost.
        fs::remove_file(&rig.mine[0]).unwrap();
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        let shown = rig.shows(0);
        assert!(Path::new(&shown).starts_with(&rig.fake.places.copies), "{shown}");
        fs::remove_file(&rig.fake.places.record).unwrap();
        // Another design, and back again: the picture is there at every moment.
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0), "{:?}: {}", rig.info().state, rig.shows(0));
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert_eq!(fs::read(rig.shows(0)).unwrap(), picture);
    }

    #[test]
    fn a_saved_picture_that_the_person_puts_up_is_theirs_however_much_it_looks_like_ours() {
        if dry_run() {
            return;
        }
        let rig = rig("saved-is-theirs", &[(192, 120)]);
        rig.change(|settings| settings.scheme = WallpaperScheme::Theme);
        rig.drawn();
        rig.settle();
        // The very picture that is up, saved with the page's button and then chosen in Windows.
        let theirs = rig.fake.album.join("Haze blue dark.png");
        fs::create_dir_all(&rig.fake.album).unwrap();
        fs::copy(rig.shows(0), &theirs).unwrap();
        rig.fake.desktop.choose(ONE, &theirs.to_string_lossy());
        rig.fake.dark.store(false, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert_eq!(rig.shows(0), theirs.to_string_lossy(), "by itself, only a display that shows ours is changed");
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert_eq!(rig.shows(0), theirs.to_string_lossy(), "and it is not taken down either");
    }

    #[test]
    fn a_moving_copy_of_ours_with_no_full_picture_beside_it_is_not_made_the_picture_to_put_back() {
        if dry_run() {
            return;
        }
        let rig = rig("no-origin", &[(480, 300)]);
        rig.drawn();
        rig.settle();
        put_up_a_moving_copy_of(&rig, &rig.shows(0), (480, 300));
        fs::remove_file(rig.dir.join("Origin-0.jpg")).unwrap();
        // The record has forgotten what it put on the display.
        let mut record = rig.record();
        record.ours.clear();
        wallpaper_change::save_record(&rig.fake.places.record, &record).unwrap();
        let again = rig.restarted();
        again.change(|settings| settings.seed = 9);
        again.settle();
        again.change(|settings| settings.source = WallpaperSource::Windows);
        again.settle();
        assert_eq!(again.shows(0), rig.mine[0].to_string_lossy(), "the person's picture comes back, and not a copy of ours");
    }

    #[test]
    fn nothing_is_tidied_away_while_explorer_does_not_say_what_is_shown() {
        if dry_run() {
            return;
        }
        let rig = rig("tidy-unlisted", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        // The person's file is gone, so our copy of it is what is put back; and right after that Explorer lists no display.
        fs::remove_file(&rig.mine[0]).unwrap();
        rig.fake.desktop.stage.lock().unwrap().unlisted_after_set = 1;
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        let shown = PathBuf::from(rig.shows(0));
        assert!(shown.starts_with(&rig.fake.places.copies) && shown.is_file(), "what the desktop names is there: {}", shown.display());
    }

    #[test]
    fn a_change_by_itself_leaves_a_picture_that_the_person_chooses_right_before_ours_goes_up() {
        if dry_run() {
            return;
        }
        let rig = rig("right-before", &[(64, 40)]);
        rig.change(|settings| settings.scheme = WallpaperScheme::Theme);
        rig.drawn();
        rig.settle();
        // After the second look at the displays, and before the set.
        let (desktop, theirs) = (rig.fake.desktop.clone(), rig.dir.join("later.png"));
        plain(&theirs, 64, 40, (1, 2, 3));
        let name = theirs.to_string_lossy().into_owned();
        *lock(&rig.engine.cut) = Some(Arc::new(move |at: Step| {
            if at == Step::Recorded {
                desktop.choose(ONE, &name);
            }
            false
        }));
        rig.fake.dark.store(false, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert_eq!(rig.shows(0), theirs.to_string_lossy());
    }

    #[test]
    fn the_errand_ends_with_one_when_which_picture_went_where_is_not_known() {
        if dry_run() {
            return;
        }
        const NEW: [&str; 2] = [r"\\?\DISPLAY#ONE#9&aa&0&UID7#{e6f07b5f}", r"\\?\DISPLAY#TWO#9&bb&0&UID8#{e6f07b5f}"];
        let rig = rig("errand-partly", &[(64, 40), (64, 40)]);
        rig.drawn();
        rig.settle();
        for (display, id) in NEW.into_iter().enumerate() {
            rig.renamed(display, id);
            let left = 500 + 64 * display as i32;
            rig.fake.desktop.stage.lock().unwrap().monitors[display].bounds = PxRect::new(left, 0, left + 64, 40);
        }
        assert_eq!(rig.errand(), 1, "what is kept stays");
    }

    #[test]
    fn a_worker_that_was_replaced_while_explorer_held_it_does_not_write_an_old_record_over_the_new_one() {
        if dry_run() {
            return;
        }
        let rig = rig("replaced", &[(64, 40)]);
        // While the call to set the picture is held, another worker takes over and notes something that this one knows nothing of.
        let (engine, file) = (rig.engine.clone(), rig.fake.places.record.clone());
        rig.fake.desktop.stage.lock().unwrap().on_set = Some(Arc::new(move |_, _| {
            engine.inner().epoch += 1;
            let Found::Ours(mut record) = wallpaper_change::load_record(&file) else { panic!("the record stands before the set") };
            let noted = Was { monitor: TWO.to_owned(), named: "noted meanwhile".to_owned(), ..Was::default() };
            record.before.as_mut().unwrap().displays.push(noted);
            wallpaper_change::save_record(&file, &record).unwrap();
        }));
        rig.drawn();
        let until = Instant::now() + Duration::from_secs(20);
        while rig.fake.places.record.is_file().then(|| rig.record().file_of(ONE).is_none()).unwrap_or(true) {
            assert!(Instant::now() < until, "the picture was not noted");
            thread::sleep(Duration::from_millis(10));
        }
        let record = rig.record();
        assert!(record.before.unwrap().displays.iter().any(|was| was.named == "noted meanwhile"));
    }

    /// The copies that the record's folder holds, and whether each is a copy of the person's picture (`mine`).
    fn copies_of(rig: &Rig, folder: &Path) -> (usize, usize) {
        let mine = fs::read(&rig.mine[0]).unwrap();
        let files: Vec<bool> = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|entry| fs::read(entry.path()).unwrap() == mine).collect();
        (files.len(), files.iter().filter(|same| **same).count())
    }

    #[test]
    fn the_record_knows_what_is_up_as_soon_as_it_is_so_a_cut_after_the_set_loses_nothing_of_the_persons() {
        if dry_run() {
            return;
        }
        for cut_after_the_set in [true, false] {
            let rig = rig(&format!("after-the-set-{cut_after_the_set}"), &[(480, 300)]);
            if cut_after_the_set {
                // The pass is stopped right after the set, as a newer click, the end of the program or a power cut does.
                *lock(&rig.engine.cut) = Some(Arc::new(|at: Step| at == Step::Set));
            }
            rig.drawn();
            rig.settle();
            assert!(rig.is_ours(0));
            let shown = rig.shows(0);
            let file = Path::new(&shown).file_name().unwrap().to_string_lossy().into_owned();
            assert_eq!(rig.record().file_of(ONE), Some(file.as_str()), "cut: {cut_after_the_set}: the record says what is up");
            // Another program puts up a moved copy of ours beside a full one of ours; the program starts again and the person clicks.
            put_up_a_moving_copy_of(&rig, &shown, (480, 300));
            let again = rig.restarted();
            again.change(|settings| settings.seed = 9);
            again.settle();
            let before = again.record().before.unwrap();
            assert_eq!(before.displays[0].named, rig.mine[0].to_string_lossy(), "cut: {cut_after_the_set}: what was there before is still the person's picture");
            assert_eq!(copies_of(&again, &again.fake.places.copies), (1, 1), "cut: {cut_after_the_set}: the one copy is a copy of the person's picture");
            again.change(|settings| settings.source = WallpaperSource::Windows);
            again.settle();
            assert_eq!(again.shows(0), rig.mine[0].to_string_lossy(), "cut: {cut_after_the_set}: putting back gives the person's picture");
        }
    }

    #[test]
    fn a_moving_copy_of_ours_is_never_made_the_picture_to_put_back_even_when_the_record_has_lost_what_is_up() {
        if dry_run() {
            return;
        }
        let rig = rig("lost-ours", &[(480, 300)]);
        rig.drawn();
        rig.settle();
        let shown = rig.shows(0);
        put_up_a_moving_copy_of(&rig, &shown, (480, 300));
        // The record has forgotten what it put on the display (the display's name changed, or the file was edited).
        let mut record = rig.record();
        record.ours.clear();
        wallpaper_change::save_record(&rig.fake.places.record, &record).unwrap();
        let again = rig.restarted();
        again.change(|settings| settings.seed = 9);
        again.settle();
        assert!(again.is_ours(0));
        assert_eq!(again.record().before.unwrap().displays[0].named, rig.mine[0].to_string_lossy(), "the person's picture is still what is kept");
        assert_eq!(copies_of(&again, &again.fake.places.copies), (1, 1));
        again.change(|settings| settings.source = WallpaperSource::Windows);
        again.settle();
        assert_eq!(again.shows(0), rig.mine[0].to_string_lossy());
    }

    #[test]
    fn a_record_that_is_damaged_takes_no_copy_with_it_and_one_that_is_only_held_is_not_made_anew() {
        if dry_run() {
            return;
        }
        // Damaged: put aside, and the copy of the person's picture, which may be the only one left, is kept out of the tidying.
        let rig = rig("damaged", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        assert_eq!(copies_of(&rig, &rig.fake.places.copies), (1, 1));
        fs::write(&rig.fake.places.record, b"{ this is not json").unwrap();
        rig.change(|settings| settings.seed = 5);
        rig.settle();
        assert!(rig.fake.places.record.with_extension("json.unreadable").is_file(), "the damaged record is put aside whole");
        assert!(rig.is_ours(0));
        let apart = rig.fake.places.pictures.join("before (kept)");
        assert_eq!(copies_of(&rig, &apart), (1, 1), "the copy of the person's picture is still there");
        assert!(rig.record().before.is_none(), "the new record has nothing of before, and says so");
        // Held by another program (a folder stands in for a file that cannot be read): nothing is changed, nothing is made anew over it.
        let rig = self::rig("held", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let (shown, sets) = (rig.shows(0), rig.sets());
        fs::remove_file(&rig.fake.places.record).unwrap();
        fs::create_dir(&rig.fake.places.record).unwrap();
        rig.change(|settings| settings.seed = 5);
        rig.settle();
        assert_eq!((rig.shows(0), rig.sets()), (shown, sets), "nothing was set");
        assert!(rig.fake.places.record.is_dir(), "it was not written over");
        assert_eq!(copies_of(&rig, &rig.fake.places.copies), (1, 1), "and no copy was tidied away");
        assert_eq!(rig.info().state, State::Refused);
        // Putting back does not take it for none either.
        assert_eq!(give_back(&rig.fake.desktop, &rig.fake.places), Err("wallpaper:record".to_owned()));
        // Nor does it take a damaged one for none: it is put aside, and the errand of the uninstaller, which keeps the data when it fails, says so.
        let rig = self::rig("damaged-errand", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        fs::write(&rig.fake.places.record, b"{ this is not json").unwrap();
        assert_eq!(give_back(&rig.fake.desktop, &rig.fake.places), Err("wallpaper:record".to_owned()));
        assert!(rig.fake.places.record.with_extension("json.unreadable").is_file());
        assert_eq!((copies_of(&rig, &rig.fake.places.copies), rig.is_ours(0)), ((1, 1), true), "nothing was put back, and nothing was tidied away");
        assert_eq!(give_back(&rig.fake.desktop, &rig.fake.places), Ok(Given::Nothing), "once it is put aside there is no record, which owes nothing");
    }

    #[test]
    fn the_desktop_follows_at_once_when_wowos_itself_switched_dark_mode_and_still_looks_before_it_sets() {
        if dry_run() {
            return;
        }
        let mut pace = quick();
        pace.settle = Duration::from_secs(30);
        let mut rig = rig("own-switch", &[(64, 40)]);
        rig.engine = Arc::new(Engine::new(slots(), pace));
        rig.drawn();
        rig.settle();
        let dark = rig.shows(0);
        let due = || rig.engine.inner().wish.as_ref().map(|wish| wish.due.saturating_duration_since(Instant::now()));
        let flip = |to: bool| {
            rig.fake.dark.store(to, Ordering::SeqCst);
            rig.tick();
        };
        let started = Instant::now();
        rig.engine.switched(false);
        flip(false);
        rig.settle();
        assert!(started.elapsed() < Duration::from_secs(20), "not after the wait");
        assert!(rig.is_ours(0) && rig.shows(0) != dark);
        // The next switch is not WowOS's: it waits, as a theme may be behind it.
        flip(true);
        assert!(due().is_some_and(|due| due > Duration::from_secs(20)), "{:?}", due());
        rig.engine.inner().wish = None;
        rig.settle();
        // One that says the other way, or that is long past, is not WowOS's either.
        rig.engine.switched(false);
        rig.tick();
        assert!(due().is_some_and(|due| due > Duration::from_secs(20)));
        rig.engine.inner().wish = None;
        rig.settle();
        rig.engine.inner().switched = Instant::now().checked_sub(OWN_SWITCH * 2).map(|long_ago| (true, long_ago));
        rig.tick();
        assert!(due().is_some_and(|due| due > Duration::from_secs(20)));
        rig.engine.inner().wish = None;
        rig.settle();
        // A picture that the person put up in the meantime stays, however fast it goes.
        let theirs = rig.later(0);
        rig.engine.switched(true);
        flip(true);
        rig.settle();
        assert_eq!(rig.shows(0), theirs.to_string_lossy());
    }

    #[test]
    fn a_change_by_itself_waits_for_windows_to_finish_a_change_of_theme_and_looks_again_before_it_sets() {
        if dry_run() {
            return;
        }
        // It waits: a theme that is chosen turns dark mode and the picture together, and the picture is the person's.
        let mut pace = quick();
        pace.settle = Duration::from_millis(3000);
        let mut rig = rig("theme-wait", &[(64, 40)]);
        rig.engine = Arc::new(Engine::new(slots(), pace));
        rig.drawn();
        rig.settle();
        let questions = || rig.fake.desktop.stage.lock().unwrap().asked;
        let (asked, sets) = (questions(), rig.sets());
        rig.fake.dark.store(false, Ordering::SeqCst);
        let flipped = Instant::now();
        rig.tick();
        thread::sleep(Duration::from_millis(300));
        assert_eq!((questions(), rig.sets()), (asked, sets), "nothing has looked at the displays yet");
        rig.settle();
        assert!(flipped.elapsed() >= Duration::from_millis(3000) && rig.sets() == sets + 1, "then it changes");
        // A click does not wait for that: what it asks for is due after the moment that a click waits for, which is not the time to settle.
        let clicked = Instant::now();
        rig.change(|settings| settings.seed = 4);
        {
            let inner = rig.engine.inner();
            let at_once = match &inner.wish {
                Some(wish) => wish.kind == Kind::Choice && wish.due < clicked + pace.settle / 2,
                None => inner.doing == Some(Kind::Choice),
            };
            assert!(at_once, "a click is waited for a moment and not for a change of theme to be over");
        }
        rig.settle();
        assert_eq!(rig.sets(), sets + 2);
        // It looks again right before the set: Explorer says ours when the displays are looked at, and by the time of the set it is the theme's.
        let rig = self::rig("theme-recheck", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let (dark, sets) = (rig.shows(0), rig.sets());
        let theme_picture = rig.dir.join("theme-picture.png");
        plain(&theme_picture, 64, 40, (240, 240, 250));
        {
            let mut stage = rig.fake.desktop.stage.lock().unwrap();
            stage.named[0].1 = theme_picture.to_string_lossy().into_owned();
            stage.lagging.push((ONE.to_owned(), dark, 1));
        }
        rig.fake.dark.store(false, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert_eq!((rig.shows(0), rig.sets()), (theme_picture.to_string_lossy().into_owned(), sets), "the picture that the theme put up stays");
        assert_eq!(rig.info().state, State::Other);
        assert!(!rig.info().displays[0].ours);
    }

    #[test]
    fn with_the_dry_switch_on_nothing_is_set_put_back_or_saved_by_the_worker() {
        if dry_run() {
            return;
        }
        let _com = ComGuard::apartment();
        let rig = rig("dry", &[(64, 40)]);
        lock(&rig.fake.settings).source = WallpaperSource::Drawn;
        let (shown, cancel) = (rig.shows(0), AtomicBool::new(false));
        // A change and a save, called as the worker calls them, with the switch on for this thread: the picture is drawn and nothing else happens.
        dry::forced(|| {
            rig.engine.draw(&rig.host, 0, true).unwrap();
            assert_eq!(rig.engine.save_job(&rig.host, SaveSize::Display, &cancel), Ok(None));
        });
        assert_eq!((rig.shows(0), rig.fake.desktop.stage.lock().unwrap().done.len()), (shown.clone(), 0), "nothing was set on the desktop");
        assert!(!rig.fake.places.record.exists(), "and nothing was recorded of what the desktop shows");
        assert!(fs::read_dir(&rig.fake.album).map_or(true, |mut album| album.next().is_none()), "and nothing was saved into the pictures");
        // The same with our picture up: putting back, called as the worker calls it, puts nothing back.
        rig.drawn();
        rig.settle();
        let (ours, done) = (rig.shows(0), rig.fake.desktop.stage.lock().unwrap().done.len());
        assert!(rig.is_ours(0));
        let epoch = rig.engine.inner().epoch;
        dry::forced(|| {
            rig.engine.bring_back(&rig.host, epoch).unwrap();
            lock(&rig.fake.settings).seed = 12;
            rig.engine.draw(&rig.host, epoch, true).unwrap();
            rig.engine.draw(&rig.host, epoch, false).unwrap();
        });
        assert_eq!((rig.shows(0), rig.fake.desktop.stage.lock().unwrap().done.len()), (ours, done), "nothing was put back or set again");
        assert!(rig.record().before.is_some(), "the way back is kept");
    }

    #[test]
    fn two_displays_of_different_sizes_each_get_a_picture_of_their_own_size_and_one_that_leaves_is_let_go() {
        if dry_run() {
            return;
        }
        let rig = rig("two", &[(96, 60), (64, 40)]);
        rig.drawn();
        rig.settle();
        let _com = ComGuard::apartment();
        assert_eq!(imaging::dimensions(&rig.shows(0)).unwrap(), (96, 60));
        assert_eq!(imaging::dimensions(&rig.shows(1)).unwrap(), (64, 40));
        assert_eq!(rig.record().before.unwrap().displays.len(), 2);
        // One goes: the other is not touched and still shows its picture.
        let (second, sets) = (rig.shows(1), rig.sets());
        lock(&rig.fake.displays).pop();
        rig.fake.desktop.stage.lock().unwrap().monitors.pop();
        rig.tick();
        rig.settle();
        assert_eq!(rig.sets(), sets, "its picture is the one that is wanted: nothing is set again");
        assert!(rig.is_ours(0) && rig.info().displays.len() == 1);
        // It comes back with a picture that is not ours: it stays as it is.
        lock(&rig.fake.displays).push(Place { id: r"\\.\DISPLAY2".into(), bounds: PxRect::new(96, 0, 160, 40), pretend: false });
        rig.fake.desktop.stage.lock().unwrap().monitors.push(wallpaper_change::Monitor { id: TWO.into(), bounds: PxRect::new(96, 0, 160, 40) });
        rig.fake.desktop.choose(TWO, &rig.mine[1].to_string_lossy());
        rig.tick();
        rig.settle();
        assert_eq!(rig.shows(1), rig.mine[1].to_string_lossy());
        assert_eq!(rig.info().state, State::Other);
        let _ = second;
    }

    #[test]
    fn a_record_of_a_version_to_come_is_not_touched_and_nothing_is_changed_while_it_is_there() {
        if dry_run() {
            return;
        }
        let rig = rig("later", &[(64, 40)]);
        fs::create_dir_all(&rig.fake.places.record.parent().unwrap()).unwrap();
        let later = br#"{"wowos":"wallpaper","version":9,"before":{"displays":[]},"something new":1}"#;
        fs::write(&rig.fake.places.record, later).unwrap();
        rig.drawn();
        rig.settle();
        assert_eq!(rig.sets(), 0);
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        assert_eq!(fs::read(&rig.fake.places.record).unwrap(), later);
        assert_eq!(rig.info().state, State::Refused);
        // Neither does putting back read it.
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert_eq!(fs::read(&rig.fake.places.record).unwrap(), later);
        assert_eq!(rig.sets(), 0);
    }

    #[test]
    fn a_picture_of_the_person_s_own_in_our_folder_is_neither_ours_nor_tidied_away() {
        if dry_run() {
            return;
        }
        let rig = rig("own-in-ours", &[(64, 40)]);
        fs::create_dir_all(&rig.fake.places.pictures).unwrap();
        let theirs = rig.fake.places.pictures.join("holiday.png");
        plain(&theirs, 64, 40, (10, 160, 90));
        rig.fake.desktop.choose(ONE, &theirs.to_string_lossy());
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0));
        assert_eq!(rig.record().before.unwrap().displays[0].named, theirs.to_string_lossy(), "taken for theirs, and recorded");
        assert!(theirs.is_file(), "the tidying leaves what is not named as ours");
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert_eq!(rig.shows(0), theirs.to_string_lossy());
        assert!(theirs.is_file());
    }

    #[test]
    fn what_the_person_chose_since_stays_when_the_source_goes_back_to_windows_and_the_record_goes() {
        if dry_run() {
            return;
        }
        let rig = rig("stays", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let theirs = rig.dir.join("later.png");
        plain(&theirs, 64, 40, (1, 2, 3));
        rig.fake.desktop.choose(ONE, &theirs.to_string_lossy());
        let sets = rig.sets();
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert_eq!((rig.shows(0), rig.sets()), (theirs.to_string_lossy().into_owned(), sets));
        assert!(!rig.info().can_restore);
        assert!(rig.record().before.is_none());
    }

    #[test]
    fn the_button_puts_back_after_a_lost_settings_file_and_says_so_when_there_is_nothing() {
        if dry_run() {
            return;
        }
        let rig = rig("button", &[(64, 40)]);
        assert_eq!(rig.engine.restore(&rig.host), Ok(()), "nothing is known about a record yet: the worker looks");
        rig.settle();
        assert_eq!(rig.engine.restore(&rig.host), Ok(()), "a look has not been made, so the answer is the worker's");
        rig.settle();
        rig.engine.ask(&rig.host, Kind::Look, Instant::now());
        rig.settle();
        assert_eq!(rig.engine.restore(&rig.host), Err("wallpaper:no-record".to_owned()));
        rig.drawn();
        rig.settle();
        // The settings file is lost: it says windows, and nobody told the worker.
        lock(&rig.fake.settings).source = WallpaperSource::Windows;
        assert_eq!(rig.engine.restore(&rig.host), Ok(()));
        rig.settle();
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        assert!(!rig.info().can_restore);
    }

    #[test]
    fn the_button_with_the_source_at_drawn_or_folder_is_a_change_of_the_source_to_windows_and_nothing_is_touched_while_the_locks_are_closed() {
        if dry_run() {
            return;
        }
        for (name, source) in [("button-drawn", WallpaperSource::Drawn), ("button-folder", WallpaperSource::Folder)] {
            let rig = rig(name, &[(64, 40)]);
            rig.pictures();
            rig.change(|settings| settings.source = source);
            rig.settle();
            assert_eq!(rig.fake.settings().source, source);
            assert_eq!(rig.show_of().is_some(), source == WallpaperSource::Folder, "{name}: the slideshow is up for a folder");
            // Closed locks: the button says so and neither the settings nor the desktop are touched.
            lock(&rig.fake.locks).profile = true;
            let asked = AtomicUsize::new(0);
            let to_windows = || {
                asked.fetch_add(1, Ordering::SeqCst);
                rig.back_to_windows();
            };
            assert_eq!(rig.engine.restore_button(&rig.host, to_windows), Err("wallpaper:safe".to_owned()), "{name}");
            assert_eq!(asked.load(Ordering::SeqCst), 0, "{name}: the change of the source is not made");
            assert_eq!(rig.fake.settings().source, source, "{name}");
            lock(&rig.fake.locks).profile = false;
            // Open: the source goes to windows, as a change of it does, so the settings say what the desktop shows, and the picture is back.
            let to_windows = || {
                asked.fetch_add(1, Ordering::SeqCst);
                rig.back_to_windows();
            };
            assert_eq!(rig.engine.restore_button(&rig.host, to_windows), Ok(()), "{name}");
            assert_eq!(asked.load(Ordering::SeqCst), 1, "{name}: put back by a change of the source, once");
            assert_eq!(rig.fake.settings().source, WallpaperSource::Windows, "{name}: the settings match the desktop");
            assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy(), "{name}: the person's picture is back");
            assert!(rig.show_of().is_none(), "{name}: and no slideshow of ours is up");
            // With the source at windows already it is the worker's own putting back, and no change of the source is asked for.
            let _ = rig.engine.restore_button(&rig.host, || panic!("{name}: the source is at windows already"));
            rig.settle();
        }
    }

    #[test]
    fn a_slideshow_a_plain_colour_and_windows_spotlight_come_back_through_the_worker() {
        if dry_run() {
            return;
        }
        // A slideshow.
        let rig = rig("slideshow", &[(64, 40)]);
        let show = wallpaper_change::Slideshow { items: vec![rig.dir.join("slides").to_string_lossy().into_owned()], shuffle: true, every_ms: 600_000 };
        {
            let mut stage = rig.fake.desktop.stage.lock().unwrap();
            stage.kind = Some(2);
            stage.slideshow = Some(show.clone());
        }
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0) && rig.fake.desktop.stage.lock().unwrap().slideshow.is_none());
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert_eq!(rig.fake.desktop.stage.lock().unwrap().slideshow.as_ref(), Some(&show));
        // A plain colour.
        let rig = self::rig("plain", &[(64, 40)]);
        {
            let mut stage = rig.fake.desktop.stage.lock().unwrap();
            stage.kind = Some(1);
            stage.colour = (9, 99, 199);
            stage.named[0].1.clear();
        }
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0));
        rig.fake.desktop.stage.lock().unwrap().colour = (0, 0, 0);
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        let stage = rig.fake.desktop.stage.lock().unwrap();
        assert_eq!((stage.named[0].1.as_str(), stage.colour), ("", (9, 99, 199)));
        assert!(stage.done.contains(&"colour only".to_owned()));
        drop(stage);
        // Windows Spotlight: the file it showed was a copy that is gone, and Windows' own copy is what comes back.
        let rig = self::rig("spotlight", &[(64, 40)]);
        let own = rig.dir.join("TranscodedWallpaper");
        fs::copy(&rig.mine[0], &own).unwrap();
        fs::remove_file(&rig.mine[0]).unwrap();
        {
            let mut stage = rig.fake.desktop.stage.lock().unwrap();
            stage.kind = Some(3);
            stage.copies.push((ONE.to_owned(), own.clone()));
        }
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0));
        assert!(rig.info().spotlight, "while WowOS's picture is up the page can say that putting back does not bring Spotlight itself back");
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        let back = rig.shows(0);
        assert_eq!(fs::read(&back).unwrap(), fs::read(&own).unwrap(), "the picture that Windows kept");
        let info = rig.info();
        assert!(info.spotlight && !info.can_restore, "the record is gone and the page is still told to switch Spotlight on again in Windows Settings");
        // A look does not make it forget, and a picture of WowOS's put up again does: what is there before it is not Spotlight any more.
        rig.engine.ask(&rig.host, Kind::Look, Instant::now());
        rig.settle();
        assert!(rig.info().spotlight);
        rig.drawn();
        rig.settle();
        assert!(!rig.info().spotlight);
        // Nobody had Spotlight: it is never said.
        let plain_rig = self::rig("no-spotlight", &[(64, 40)]);
        plain_rig.drawn();
        plain_rig.settle();
        plain_rig.change(|settings| settings.source = WallpaperSource::Windows);
        plain_rig.settle();
        assert!(!plain_rig.info().spotlight);
    }

    #[test]
    fn safe_mode_a_profile_folder_and_pretend_displays_are_never_set_and_the_development_switch_opens_the_first_two_only() {
        let locks = |safe, profile, may| Locks { safe, profile, may };
        assert!(locks(true, false, false).closed() && locks(false, true, false).closed() && locks(true, true, false).closed());
        assert!(!locks(false, false, false).closed());
        assert!(!locks(true, true, true).closed() && !locks(true, false, true).closed() && !locks(false, true, true).closed());
        if dry_run() {
            return;
        }
        for closed in [locks(true, false, false), locks(false, true, false)] {
            let rig = rig("locked", &[(64, 40)]);
            *lock(&rig.fake.locks) = closed;
            rig.drawn();
            rig.tick();
            rig.settle();
            rig.engine.ask(&rig.host, Kind::Look, Instant::now());
            rig.settle();
            assert_eq!((rig.sets(), rig.shows(0)), (0, rig.mine[0].to_string_lossy().into_owned()));
            assert!(!rig.fake.places.record.exists() && !rig.fake.places.pictures.exists(), "nothing is drawn or kept either");
            assert_eq!(rig.info().state, State::Safe);
            assert_eq!(rig.engine.restore(&rig.host), Err("wallpaper:safe".to_owned()));
            assert_eq!(rig.fake.desktop.stage.lock().unwrap().asked, 0, "Explorer is not even asked");
            // Saving a copy is only an added file, and is allowed.
            assert_eq!(rig.engine.save(&rig.host, Some(SaveSize::Display)), Ok(()));
            rig.settle();
            assert_eq!(fs::read_dir(&rig.fake.album).unwrap().count(), 1);
        }
        // Putting back is a change like another: with the locks closed after WowOS's picture is up, a change of the source to Windows puts nothing back.
        for closed in [locks(true, false, false), locks(false, true, false)] {
            let rig = rig("locked-back", &[(64, 40)]);
            rig.drawn();
            rig.settle();
            assert!(rig.is_ours(0));
            let (shown, done) = (rig.shows(0), rig.fake.desktop.stage.lock().unwrap().done.len());
            *lock(&rig.fake.locks) = closed;
            rig.change(|settings| settings.source = WallpaperSource::Windows);
            rig.settle();
            assert_eq!((rig.shows(0), rig.fake.desktop.stage.lock().unwrap().done.len()), (shown, done), "nothing was put back");
            assert!(rig.record().before.is_some(), "and the way back is still there");
        }
        // Pretend displays: the program has them in a file for tests; Windows knows nothing of them.
        let rig = rig("pretend", &[(64, 40)]);
        lock(&rig.fake.displays)[0].pretend = true;
        rig.drawn();
        rig.settle();
        assert_eq!(rig.sets(), 0);
        assert_eq!(rig.info().displays.len(), 1, "the page still has it in its list");
        // And with the development switch the same run does set.
        let rig = self::rig("may", &[(64, 40)]);
        *lock(&rig.fake.locks) = locks(true, true, true);
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0));
    }

    #[test]
    fn a_picture_that_windows_does_not_take_is_refused_with_the_old_one_left_and_not_tried_again_at_once() {
        if dry_run() {
            return;
        }
        let rig = rig("refused", &[(64, 40)]);
        rig.fake.desktop.stage.lock().unwrap().ignore_set = true;
        rig.drawn();
        rig.settle();
        assert_eq!(rig.info().state, State::Refused);
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        // By itself nothing is tried again before the time is up.
        let asked = rig.fake.desktop.stage.lock().unwrap().asked;
        rig.tick();
        rig.settle();
        assert_eq!(rig.fake.desktop.stage.lock().unwrap().asked, asked);
        // The refusal stays what the page says, and by itself nothing more is done: another picture of the person's is not ours to take.
        rig.fake.desktop.stage.lock().unwrap().ignore_set = false;
        thread::sleep(Duration::from_millis(450));
        rig.tick();
        rig.settle();
        assert_eq!((rig.info().state, rig.sets()), (State::Refused, 1));
        // A click is a new choice, and now Windows takes it.
        rig.change(|settings| settings.seed = 2);
        rig.settle();
        assert!(rig.is_ours(0));
        assert_eq!(rig.info().state, State::Idle);
    }

    #[test]
    fn a_folder_that_cannot_be_written_stops_a_change_before_anything_is_set() {
        if dry_run() {
            return;
        }
        let rig = rig("no-room", &[(64, 40)]);
        // A file where the folder of the pictures is to be.
        fs::create_dir_all(rig.fake.places.pictures.parent().unwrap()).unwrap();
        fs::write(&rig.fake.places.pictures, b"in the way").unwrap();
        rig.drawn();
        rig.settle();
        assert_eq!((rig.sets(), rig.info().state), (0, State::Refused));
        assert!(!rig.fake.places.record.exists(), "no record without a change");
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        assert_eq!(wallpaper_change::disk_code(&std::io::Error::from_raw_os_error(112), "x"), wallpaper_change::DISK_FULL);
        assert_eq!(wallpaper_change::disk_code(&std::io::Error::from_raw_os_error(5), "x"), "x");
        assert_eq!(code_of(&windows::core::Error::from(windows::core::HRESULT(0x8007_0070_u32 as i32))), wallpaper_change::DISK_FULL);
        assert_eq!(code_of(&windows::core::Error::from(windows::core::HRESULT(0x8000_4005_u32 as i32))), "wallpaper:draw-failed");
    }

    #[test]
    fn without_a_record_but_with_our_own_picture_up_a_change_goes_on_and_there_is_nothing_to_put_back() {
        if dry_run() {
            return;
        }
        let rig = rig("lost-record", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        fs::remove_file(&rig.fake.places.record).unwrap();
        rig.change(|settings| settings.seed = 9);
        rig.settle();
        assert!(rig.is_ours(0) && rig.shows(0).ends_with(&file_name(&order_for(&rig.fake.settings(), true, (64, 40), rig.fake.today(), 0))));
        assert!(rig.record().before.is_none(), "never made of our own picture");
        assert!(!rig.info().can_restore);
    }

    #[test]
    fn the_last_eight_pictures_are_kept_newest_first_and_older_files_are_tidied_away() {
        if dry_run() {
            return;
        }
        let rig = rig("eight", &[(64, 40)]);
        rig.drawn();
        for seed in 2..=12 {
            rig.settle();
            rig.change(|settings| settings.seed = seed);
        }
        rig.settle();
        let info = rig.info();
        assert_eq!(info.last.len(), 8);
        assert_eq!(info.last[0].seed, 12);
        assert_eq!(info.last[7].seed, 5);
        let names = rig.files();
        assert!(names.len() <= 9 + 1, "eight pictures that may still be on another virtual desktop, and the twin: {names:?}");
        assert!(rig.record().recent.iter().all(|name| names.contains(name)));
    }

    #[test]
    fn a_program_that_fills_the_display_makes_the_picture_wait_but_a_click_does_not() {
        if dry_run() {
            return;
        }
        let rig = rig("busy", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        rig.fake.busy.store(true, Ordering::SeqCst);
        rig.fake.dark.store(false, Ordering::SeqCst);
        let dark = rig.shows(0);
        rig.tick();
        rig.settle();
        assert_eq!(rig.shows(0), dark, "it waits");
        rig.change(|settings| settings.seed = 4);
        rig.settle();
        assert_ne!(rig.shows(0), dark, "a click is a person who is there");
        rig.fake.busy.store(false, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(350));
        rig.fake.dark.store(true, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert!(rig.is_ours(0));
    }

    #[test]
    fn a_desktop_that_lists_no_display_is_not_another_picture_and_the_wish_is_tried_again_until_there_is_one() {
        if dry_run() {
            return;
        }
        // Explorer starts anew: it lists no display for two looks, and then one. Our picture is up and dark mode goes.
        let rig = rig("unlisted", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let (dark, sets) = (rig.shows(0), rig.sets());
        let unlisted = || rig.fake.desktop.stage.lock().unwrap().unlisted;
        rig.fake.desktop.stage.lock().unwrap().unlisted = 2;
        rig.fake.dark.store(false, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert_eq!(unlisted(), 1, "it looked once");
        assert_eq!((rig.shows(0), rig.sets()), (dark.clone(), sets));
        assert_eq!(rig.info().state, State::Idle, "no display is not a picture that the person chose in Windows");
        // Not again before its time, and the second look finds none either: the wish still stands.
        rig.tick();
        rig.settle();
        assert_eq!(unlisted(), 1, "not tried before its time");
        thread::sleep(Duration::from_millis(350));
        rig.tick();
        rig.settle();
        assert_eq!((unlisted(), rig.info().state, rig.sets()), (0, State::Idle, sets));
        // The third look finds the display, and the picture that was wanted goes up.
        thread::sleep(Duration::from_millis(350));
        rig.tick();
        rig.settle();
        assert!(rig.is_ours(0));
        assert_ne!(rig.shows(0), dark);
        assert_eq!((rig.sets(), rig.info().state), (sets + 1, State::Idle));
    }

    #[test]
    fn a_click_that_finds_no_display_is_tried_again_as_a_click_and_takes_the_picture_that_is_up_in_windows() {
        if dry_run() {
            return;
        }
        let rig = rig("unlisted-click", &[(64, 40)]);
        rig.fake.desktop.stage.lock().unwrap().unlisted = 1;
        rig.drawn();
        rig.settle();
        assert_eq!((rig.sets(), rig.info().state), (0, State::Idle));
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        assert!(!rig.fake.places.record.exists(), "nothing was done, so nothing was kept");
        // Explorer is there again. The display shows the person's own picture, which a change by itself would leave alone: the click is not lost.
        thread::sleep(Duration::from_millis(350));
        rig.tick();
        rig.settle();
        assert!(rig.is_ours(0), "{}", rig.shows(0));
        assert_eq!(rig.info().state, State::Idle);
        assert_eq!(rig.record().before.unwrap().displays[0].named, rig.mine[0].to_string_lossy(), "and what was there is recorded first");
        assert!(!rig.engine.inner().owed, "and nothing is owed any more");
    }

    #[test]
    fn putting_back_while_no_display_is_listed_changes_nothing_and_keeps_the_way_back() {
        if dry_run() {
            return;
        }
        let rig = rig("unlisted-back", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let (ours, record) = (rig.shows(0), rig.record());
        // The person switches the source back to Windows just as Explorer starts anew.
        rig.fake.desktop.stage.lock().unwrap().unlisted = 1;
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert_eq!(rig.shows(0), ours, "WowOS's picture is still up, as nothing could be known");
        assert_eq!(rig.record(), record, "the record is the way back, and it is as it was");
        let info = rig.info();
        assert_eq!((info.state, info.can_restore), (State::Refused, true), "the page says that it did not work, and the button is there");
        // The errand of the uninstaller says the same: it fails, so that the installer keeps the way back.
        rig.fake.desktop.stage.lock().unwrap().unlisted = 1;
        let _com = ComGuard::apartment();
        assert_eq!(give_back(&rig.fake.desktop, &rig.fake.places), Err("wallpaper:no-display".to_owned()));
        assert_eq!(rig.record(), record);
        // With the display there, the button puts the old picture back.
        assert_eq!(rig.engine.restore(&rig.host), Ok(()));
        rig.settle();
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        assert_eq!(rig.info().state, State::Idle);
    }

    #[test]
    fn a_click_on_the_chosen_design_draws_it_again_while_another_picture_is_up_or_the_last_change_failed() {
        if dry_run() {
            return;
        }
        // Another picture is up: the person chose one in Windows. This worker would wait a long time for a change of a setting.
        let mut slow = quick();
        slow.quiet = Duration::from_secs(30);
        let mut rig = rig("again-other", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let ours = rig.shows(0);
        let theirs = rig.dir.join("theirs.png");
        plain(&theirs, 64, 40, (250, 250, 20));
        rig.fake.desktop.choose(ONE, &theirs.to_string_lossy());
        rig.engine = Arc::new(Engine::new(slots(), slow));
        rig.engine.ask(&rig.host, Kind::Look, Instant::now());
        rig.settle();
        assert_eq!((rig.info().state, rig.shows(0)), (State::Other, theirs.to_string_lossy().into_owned()));
        let started = Instant::now();
        rig.engine.chosen_again(&rig.host);
        rig.settle();
        assert!(started.elapsed() < slow.quiet, "at once, as a click is, and not after the moment that a run of changes is waited for");
        assert_eq!(rig.shows(0), ours, "the exact picture of the card comes back over the other one");
        assert_eq!(rig.info().state, State::Idle);
        assert_eq!(rig.record().before.unwrap().displays[0].named, theirs.to_string_lossy(), "and what was there is recorded first, like any other");
        // The last change failed: the page says refused, and the click is a new try.
        let rig = self::rig("again-refused", &[(64, 40)]);
        rig.fake.desktop.stage.lock().unwrap().ignore_set = true;
        rig.drawn();
        rig.settle();
        assert_eq!(rig.info().state, State::Refused);
        rig.fake.desktop.stage.lock().unwrap().ignore_set = false;
        rig.engine.chosen_again(&rig.host);
        rig.settle();
        assert!(rig.is_ours(0));
        assert_eq!(rig.info().state, State::Idle);
    }

    #[test]
    fn in_every_other_state_a_click_on_the_chosen_design_does_nothing_at_all() {
        if dry_run() {
            return;
        }
        let rig = rig("again-nothing", &[(64, 40)]);
        // Before anything is up, and with the source at Windows: nothing is drawn for a design that nobody has chosen.
        rig.engine.chosen_again(&rig.host);
        rig.settle();
        assert_eq!((rig.sets(), rig.fake.desktop.stage.lock().unwrap().asked, rig.engine.inner().wish.is_some()), (0, 0, false));
        // Idle with our picture up: no new picture, no set, no message, and Explorer is not even asked.
        rig.drawn();
        rig.settle();
        let (shown, sets, told, files) = (rig.shows(0), rig.sets(), lock(&rig.fake.told).len(), rig.files());
        let asked = rig.fake.desktop.stage.lock().unwrap().asked;
        assert_eq!(rig.info().state, State::Idle);
        let stands_still = |why: &str| {
            rig.engine.chosen_again(&rig.host);
            rig.settle();
            let now = rig.shows(0);
            let stage = rig.fake.desktop.stage.lock().unwrap();
            assert_eq!((now, stage.done.iter().filter(|call| call.starts_with("set ")).count(), stage.asked), (shown.clone(), sets, asked), "{why}");
            drop(stage);
            assert_eq!((lock(&rig.fake.told).len(), rig.files()), (told, files.clone()), "{why}");
            assert!(rig.engine.inner().wish.is_none(), "{why}");
        };
        stands_still("idle");
        // With the locks closed (state safe) nothing is drawn either, whatever state the worker was left in.
        rig.engine.inner().facts.state = State::Refused;
        *lock(&rig.fake.locks) = Locks { safe: true, profile: false, may: false };
        assert_eq!(rig.info().state, State::Safe);
        stands_still("safe");
        *lock(&rig.fake.locks) = Locks { safe: false, profile: false, may: false };
        // A picture is on its way (state drawing): the click has been heard by it already.
        rig.engine.inner().wish = Some(Wish { kind: Kind::Choice, due: Instant::now() + Duration::from_secs(600) });
        assert_eq!(rig.info().state, State::Drawing);
        rig.engine.chosen_again(&rig.host);
        let far = |wish: &Wish| wish.due > Instant::now() + Duration::from_secs(300);
        assert!(rig.engine.inner().wish.as_ref().is_some_and(far), "the wish that was there is not moved");
        rig.engine.inner().wish = None;
        // The source is Windows: whatever the last state was, there is no design that is chosen.
        rig.engine.inner().facts.state = State::Other;
        lock(&rig.fake.settings).source = WallpaperSource::Windows;
        stands_still("windows");
    }

    #[test]
    fn the_end_of_the_program_leaves_the_picture_and_puts_nothing_back() {
        if dry_run() {
            return;
        }
        let rig = rig("quit", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let shown = rig.shows(0);
        rig.engine.stop();
        rig.engine.ask(&rig.host, Kind::PutBack, Instant::now());
        rig.change(|settings| settings.seed = 3);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(rig.shows(0), shown);
        assert!(rig.record().before.is_some());
    }

    #[test]
    fn a_hung_explorer_holds_up_nothing_else_and_its_worker_is_replaced() {
        if dry_run() {
            return;
        }
        let mut pace = quick();
        pace.given_up = Duration::from_millis(250);
        let mut rig = rig("hung", &[(64, 40)]);
        rig.engine = Arc::new(Engine::new(slots(), pace));
        rig.fake.desktop.stage.lock().unwrap().hang = Some(Duration::from_millis(900));
        rig.drawn();
        thread::sleep(Duration::from_millis(120));
        // The page, the commands and the look thread are not held up.
        let started = Instant::now();
        let info = rig.engine.info(&rig.host);
        rig.tick();
        assert!(started.elapsed() < Duration::from_millis(600), "{:?}", started.elapsed());
        assert_eq!(info.state, State::Drawing);
        let first = rig.engine.inner().epoch;
        // After the time is up the next wish starts another worker in its place.
        thread::sleep(Duration::from_millis(300));
        rig.fake.desktop.stage.lock().unwrap().hang = None;
        rig.change(|settings| settings.seed = 6);
        assert!(rig.engine.inner().epoch > first, "another worker took its place");
        rig.settle();
        thread::sleep(Duration::from_millis(1000));
        rig.settle();
        assert!(rig.is_ours(0));
        assert!(rig.record().before.is_some());
    }

    #[test]
    fn the_uninstaller_s_errand_puts_back_from_the_record_and_has_nothing_to_do_without_one() {
        if dry_run() {
            return;
        }
        let rig = rig("errand", &[(64, 40)]);
        let _com = ComGuard::apartment();
        assert_eq!(give_back(&rig.fake.desktop, &rig.fake.places), Ok(Given::Nothing));
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0));
        assert_eq!(give_back(&rig.fake.desktop, &rig.fake.places), Ok(Given::Restored));
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        assert!(rig.record().before.is_none());
        assert_eq!(give_back(&rig.fake.desktop, &rig.fake.places), Ok(Given::Nothing), "a second time there is nothing to do");
        // The copies are tidied away with the record, and a record that cannot be read is no reason to fail.
        assert!(fs::read_dir(&rig.fake.places.copies).map_or(true, |mut copies| copies.next().is_none()));
    }

    // Saving a copy ------------------------------------------------------------------------------------------------------------------

    fn album_files(rig: &Rig) -> Vec<String> {
        let entries = fs::read_dir(&rig.fake.album).into_iter().flatten().filter_map(Result::ok);
        let mut names: Vec<String> = entries.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    #[test]
    fn a_copy_is_saved_under_a_name_that_says_what_it_is_and_never_over_another_file() {
        if dry_run() {
            return;
        }
        let rig = rig("save", &[(96, 60)]);
        assert_eq!(rig.engine.save(&rig.host, Some(SaveSize::Display)), Ok(()));
        rig.settle();
        assert_eq!(album_files(&rig), ["Haze blue dark 96x60 seed 1.png"]);
        assert_eq!(rig.info().saved.as_deref(), Some("Haze blue dark 96x60 seed 1.png"));
        assert!(rig.info().saving.is_none());
        // The same again does not cover it.
        assert_eq!(rig.engine.save(&rig.host, Some(SaveSize::Display)), Ok(()));
        rig.settle();
        assert_eq!(album_files(&rig), ["Haze blue dark 96x60 seed 1 (2).png", "Haze blue dark 96x60 seed 1.png"]);
        assert_eq!(rig.info().saved.as_deref(), Some("Haze blue dark 96x60 seed 1 (2).png"));
        // Nothing is left in the folder where it was written, and nothing was set on the desktop.
        assert_eq!(fs::read_dir(&rig.fake.places.saving).unwrap().count(), 0);
        assert_eq!(rig.sets(), 0);
        // It can be shown in its folder, and the page is not told where that is.
        rig.engine.show_saved(&rig.host).unwrap();
        assert_eq!(lock(&rig.fake.shown).len(), 1);
        assert!(!serde_json::to_string(&rig.info()).unwrap().contains("Pictures"));
        assert_eq!(rig.restarted().engine.show_saved(&rig.host), Err("wallpaper:nothing-saved".to_owned()));
        // A display that stands upright gets a copy that stands upright.
        assert_eq!(SaveSize::K4.pixels((1080, 1920)), (2160, 3840));
        assert_eq!(SaveSize::K8.pixels((1920, 1200)), (7680, 4320));
        assert_eq!(SaveSize::Display.pixels((1920, 1200)), (1920, 1200));
    }

    #[test]
    fn a_copy_is_named_by_the_set_that_was_drawn_when_the_design_lacks_the_one_that_was_chosen() {
        if dry_run() {
            return;
        }
        let rig = rig("save-lacking", &[(96, 60)]);
        lock(&rig.fake.settings).palette = WallpaperPalette::Graphite;
        assert_eq!(rig.engine.save(&rig.host, Some(SaveSize::Display)), Ok(()));
        rig.settle();
        assert_eq!(album_files(&rig), ["Haze blue dark 96x60 seed 1.png"], "Haze has no graphite and is drawn in its first set");
    }

    #[test]
    fn a_copy_is_a_png_up_to_4k_and_a_jpeg_above_it_and_tells_how_far_it_is() {
        if dry_run() {
            return;
        }
        let rig = rig("save-sizes", &[(96, 60)]);
        lock(&rig.fake.settings).palette = WallpaperPalette::Rose;
        lock(&rig.fake.settings).design = WallpaperDesign::Ridges;
        lock(&rig.fake.settings).seed = 7;
        rig.fake.dark.store(false, Ordering::SeqCst);
        assert_eq!(rig.engine.save(&rig.host, Some(SaveSize::K4)), Ok(()));
        assert_eq!(rig.engine.save(&rig.host, Some(SaveSize::Display)), Err("wallpaper:busy".to_owned()), "one at a time");
        rig.settle();
        lock(&rig.fake.told).clear();
        assert_eq!(rig.engine.save(&rig.host, Some(SaveSize::K6)), Ok(()));
        rig.settle();
        let names = album_files(&rig);
        assert_eq!(names, ["Ridges rose light 3840x2160 seed 7.png", "Ridges rose light 6144x3456 seed 7.jpg"]);
        let png = fs::read(rig.fake.album.join(&names[0])).unwrap();
        let jpg = fs::read(rig.fake.album.join(&names[1])).unwrap();
        assert_eq!(&png[..4], b"\x89PNG");
        assert_eq!(&jpg[..2], &[0xff, 0xd8]);
        let _com = ComGuard::apartment();
        assert_eq!(imaging::dimensions(&rig.fake.album.join(&names[1]).to_string_lossy()).unwrap(), (6144, 3456));
        // The page was told how far it was, growing, and that it was done.
        let told = lock(&rig.fake.told);
        let progress: Vec<f64> = told.iter().filter_map(|info| info.saving.as_ref().map(|saving| saving.done)).collect();
        assert!(progress.windows(2).all(|pair| pair[1] >= pair[0]) && progress.iter().all(|done| (0.0..=1.0).contains(done)), "{progress:?}");
        assert!(progress.len() >= 3, "{progress:?}");
        assert!(told.last().is_some_and(|info| info.saving.is_none() && info.saved.is_some()));
    }

    #[test]
    fn a_copy_that_is_stopped_leaves_no_file_and_says_nothing_was_saved() {
        if dry_run() {
            return;
        }
        let rig = rig("save-stop", &[(96, 60)]);
        assert_eq!(rig.engine.save(&rig.host, Some(SaveSize::K8)), Ok(()));
        thread::sleep(Duration::from_millis(30));
        assert_eq!(rig.engine.save(&rig.host, None), Ok(()));
        rig.settle();
        assert!(album_files(&rig).is_empty());
        assert!(fs::read_dir(&rig.fake.places.saving).map_or(true, |mut left| left.next().is_none()), "no half-written file");
        assert!(rig.info().saved.is_none() && rig.info().saving.is_none());
        // Stopping when nothing is saved is no error.
        assert_eq!(rig.engine.save(&rig.host, None), Ok(()));
    }

    // Small pictures ---------------------------------------------------------------------------------------------------------------

    fn ask_design(design: &str, palette: &str, seed: u32) -> Ask {
        Ask::Design { design: design.into(), palette: palette.into(), dark: true, seed, width: 160, height: 100, hue: 0 }
    }

    #[test]
    fn small_pictures_are_drawn_one_at_a_time_and_the_newest_asked_for_comes_first() {
        let rig = rig("small", &[(64, 40)]);
        let (sender, receiver) = std::sync::mpsc::channel::<(u32, Option<Picture>)>();
        let (gate, hold) = std::sync::mpsc::channel::<()>();
        let (taken, has_taken) = std::sync::mpsc::channel::<()>();
        let hold = Mutex::new(hold);
        let first = sender.clone();
        // The first reply waits until the others are asked for, so that the thread is busy while they come. It says that it has the first ask.
        rig.engine.paint(ask_design("haze", "blue", 1), Box::new(move |found| {
            let _ = taken.send(());
            let _ = lock(&hold).recv_timeout(Duration::from_secs(10));
            let _ = first.send((1, found));
        }));
        has_taken.recv_timeout(Duration::from_secs(30)).expect("the thread took the first ask");
        for seed in 2..=5 {
            let tell = sender.clone();
            rig.engine.paint(ask_design("silk", "graphite", seed), Box::new(move |found| {
                let _ = tell.send((seed, found));
            }));
        }
        gate.send(()).unwrap();
        let order: Vec<(u32, Option<Picture>)> = (0..5).map(|_| receiver.recv_timeout(Duration::from_secs(20)).unwrap()).collect();
        assert_eq!(order.iter().map(|(seed, _)| *seed).collect::<Vec<_>>(), [1, 5, 4, 3, 2]);
        for (_, found) in &order {
            let picture = found.as_ref().expect("a picture");
            assert_eq!(&picture.bytes[..2], &[0xff, 0xd8], "a JPEG");
            assert!(picture.keep, "a design is the same each time");
        }
        rig.settle();
        let _com = ComGuard::apartment();
        let file = rig.dir.join("small.jpg");
        fs::write(&file, &order[0].1.as_ref().unwrap().bytes).unwrap();
        assert_eq!(imaging::dimensions(&file.to_string_lossy()).unwrap(), (160, 100));
        // Two pictures with the same address are the same bytes.
        let again = rig.engine.small(&ask_design("haze", "blue", 1)).unwrap();
        assert_eq!(again.bytes, order[0].1.as_ref().unwrap().bytes);
    }

    #[test]
    fn a_design_that_is_not_there_or_a_set_that_is_not_one_gets_no_picture() {
        let _com = ComGuard::apartment();
        let rig = rig("small-none", &[(64, 40)]);
        assert!(rig.engine.small(&ask_design("waves", "blue", 1)).is_none());
        assert!(rig.engine.small(&ask_design("haze", "plaid", 1)).is_none());
        // More than the queue holds: the oldest are let go with nothing.
        let (gate, hold) = std::sync::mpsc::channel::<()>();
        let (taken, has_taken) = std::sync::mpsc::channel::<()>();
        let hold = Mutex::new(hold);
        rig.engine.paint(ask_design("haze", "blue", 1), Box::new(move |_| {
            let _ = taken.send(());
            let _ = lock(&hold).recv_timeout(Duration::from_secs(10));
        }));
        has_taken.recv_timeout(Duration::from_secs(30)).expect("the thread took the first ask");
        let nones = Arc::new(AtomicUsize::new(0));
        for seed in 0..(MOST_WAITING as u32 + 30) {
            let counter = nones.clone();
            rig.engine.paint(ask_design("haze", "blue", seed + 2), Box::new(move |found| {
                if found.is_none() {
                    counter.fetch_add(1, Ordering::SeqCst);
                }
            }));
        }
        assert_eq!(nones.load(Ordering::SeqCst), 30, "the oldest thirty were let go");
        gate.send(()).unwrap();
        rig.engine.stop();
        rig.settle();
    }

    #[test]
    fn what_a_display_shows_is_given_only_while_it_shows_ours_from_the_last_look_and_never_kept() {
        if dry_run() {
            return;
        }
        let _com = ComGuard::apartment();
        let rig = rig("small-now", &[(64, 40), (64, 40)]);
        let now = |display: usize| rig.engine.small(&Ask::Now { display, width: 64, height: 40 });
        // Before anything of ours is up, a display shows the person's own picture, which is nobody's business: not given.
        rig.engine.ask(&rig.host, Kind::Look, Instant::now());
        rig.settle();
        assert!(now(0).is_none() && now(1).is_none(), "the person's own pictures are not served");
        rig.drawn();
        rig.settle();
        let picture = now(0).expect("what the display shows now, while it is ours");
        assert!(!picture.keep, "it changes");
        assert_eq!(&picture.bytes[..2], &[0xff, 0xd8], "a JPEG");
        assert!(now(2).is_none(), "no such display");
        // Somebody else's picture, and a plain colour, are not given either.
        let theirs = rig.dir.join("theirs.png");
        plain(&theirs, 64, 40, (250, 250, 20));
        rig.fake.desktop.choose(ONE, &theirs.to_string_lossy());
        rig.fake.desktop.stage.lock().unwrap().named[1].1.clear();
        rig.engine.ask(&rig.host, Kind::Look, Instant::now());
        rig.settle();
        assert!(now(0).is_none() && now(1).is_none(), "somebody else's, and no picture");
        // Pretend displays are not looked at, and so are never given.
        lock(&rig.fake.displays)[1].pretend = true;
        rig.engine.ask(&rig.host, Kind::Look, Instant::now());
        rig.settle();
        assert!(now(1).is_none());
        // After a putting back nothing of ours is up, and nothing is given.
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert!(now(0).is_none());
    }

    #[test]
    fn a_hung_look_at_explorer_holds_up_no_picture_of_a_design() {
        let rig = rig("small-hung", &[(64, 40)]);
        // Explorer does not answer for a minute: the test would wait for the answers of the thread that asked it, and give up before.
        rig.fake.desktop.stage.lock().unwrap().hang = Some(Duration::from_secs(60));
        let (sender, receiver) = std::sync::mpsc::channel();
        let now = sender.clone();
        rig.engine.paint(Ask::Now { display: 0, width: 64, height: 40 }, Box::new(move |found| {
            let _ = now.send(("what the display shows", found.is_some()));
        }));
        rig.engine.paint(ask_design("haze", "blue", 1), Box::new(move |found| {
            let _ = sender.send(("a design", found.is_some()));
        }));
        let answers: Vec<_> = (0..2).map(|_| receiver.recv_timeout(Duration::from_secs(30)).expect("both are answered while Explorer hangs")).collect();
        assert!(answers.contains(&("a design", true)) && answers.contains(&("what the display shows", false)), "{answers:?}");
    }

    #[test]
    fn the_page_is_told_the_designs_that_are_offered_and_the_displays_even_those_that_are_pretend() {
        let rig = rig("info", &[(96, 60), (64, 40)]);
        lock(&rig.fake.displays)[1].pretend = true;
        let info = rig.engine.info(&rig.host);
        let words: Vec<&str> = info.designs.iter().map(|design| design.id.as_str()).collect();
        assert_eq!(words, ["haze", "ridges", "silk", "paper", "ribbons", "night", "shallows", "sands"]);
        assert!(info.designs.iter().all(|design| !design.palettes.is_empty() && design.palettes.iter().all(|set| set.light.len() == 5 && set.dark.len() == 5)));
        assert!(info.designs[0].palettes[0].light[0].starts_with('#') && info.designs[0].palettes[0].light[0].len() == 7);
        assert_eq!(info.displays.iter().map(|display| (display.width, display.height)).collect::<Vec<_>>(), [(96, 60), (64, 40)]);
        assert_eq!((info.state, info.folder, info.can_restore, info.last.len()), (State::Idle, None, false, 0));
        rig.settle();
        // The look that it asked for has been made: the display shows somebody else's picture.
        assert!(rig.engine.inner().facts.looked.is_some());
        assert!(!rig.engine.line().contains(['/', '\\', ':']), "no path in the report");
    }

    #[test]
    fn the_report_line_has_the_state_the_count_and_the_bytes_and_no_path() {
        if dry_run() {
            return;
        }
        let rig = rig("line", &[(64, 40)]);
        assert_eq!(rig.engine.line(), "wallpapers state=idle pictures=0 bytes=0");
        rig.drawn();
        rig.settle();
        let line = rig.engine.line();
        assert!(line.starts_with("wallpapers state=idle pictures=2 bytes="), "{line}");
        assert!(!line.contains('\\') && !line.contains(':'), "no path: {line}");
    }

    #[test]
    fn what_the_record_says_is_merged_display_by_display_and_the_first_global_parts_stay_while_one_shows_ours() {
        let was = |monitor: &str, named: &str| Was { monitor: monitor.into(), named: named.into(), ..Was::default() };
        let displays = vec![was("a", "one.png"), was("b", "two.png")];
        let first = Before { made: 1, position: "center".into(), colour: Some([1, 2, 3]), kind: Some(0), slideshow: None, displays };
        let fresh = Before { made: 2, position: "fill".into(), colour: Some([9, 9, 9]), kind: Some(1), slideshow: None, displays: vec![was("b", "three.png")] };
        let mut record = Record { before: Some(first.clone()), ..Record::default() };
        merge(&mut record, fresh.clone(), true);
        let merged = record.before.unwrap();
        assert_eq!((merged.made, merged.position.as_str(), merged.colour), (1, "center", Some([1, 2, 3])), "one display still shows ours: how it was stays");
        assert_eq!(merged.displays.iter().map(|was| (was.monitor.as_str(), was.named.as_str())).collect::<Vec<_>>(), [("a", "one.png"), ("b", "three.png")]);
        let mut record = Record { before: Some(first), ..Record::default() };
        merge(&mut record, fresh, false);
        assert_eq!(record.before.as_ref().map(|before| (before.made, before.position.as_str())), Some((2, "fill")), "none shows ours: what is there now is how it is");
        let mut empty = Record::default();
        merge(&mut empty, Before { made: 5, ..Before::default() }, false);
        assert_eq!(empty.before.map(|before| before.made), Some(5));
    }

    #[test]
    fn wishes_rank_a_choice_over_what_comes_by_itself_and_the_newest_choice_replaces_the_older() {
        let now = Instant::now();
        let later = now + Duration::from_millis(400);
        let mut inner = Inner::default();
        inner.wish(Kind::Look, now);
        inner.wish(Kind::Itself, now);
        assert_eq!(inner.wish.as_ref().map(|wish| wish.kind), Some(Kind::Itself), "a pass includes the look");
        inner.wish(Kind::Look, later);
        assert!(inner.wish.as_ref().is_some_and(|wish| wish.kind == Kind::Itself && wish.due == now));
        inner.wish(Kind::Choice, later);
        inner.wish(Kind::Itself, now);
        assert!(inner.wish.as_ref().is_some_and(|wish| wish.kind == Kind::Choice && wish.due == later), "by itself never takes the place of a choice");
        let newer = later + Duration::from_millis(50);
        inner.wish(Kind::Choice, newer);
        assert_eq!(inner.wish.as_ref().map(|wish| wish.due), Some(newer), "each click waits its moment again");
        inner.wish(Kind::PutBack, now);
        assert_eq!(inner.wish.as_ref().map(|wish| wish.kind), Some(Kind::PutBack), "the last of a choice and a putting back counts");
        inner.wish(Kind::Choice, later);
        assert_eq!(inner.wish.as_ref().map(|wish| wish.kind), Some(Kind::Choice));
    }

    #[test]
    fn a_wish_that_comes_as_the_worker_goes_is_never_left_without_a_worker() {
        if dry_run() {
            return;
        }
        let rig = rig("goes", &[(64, 40)]);
        // The worker gives its place back and says that it is gone under one lock; a wish that comes in the next moment must find a place free.
        // With the place given back a moment after, some of these were left waiting for ever.
        let mut luck = 12345u32;
        for round in 0..400 {
            rig.engine.ask(&rig.host, Kind::Look, Instant::now());
            luck = luck.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            thread::sleep(Duration::from_micros(u64::from((luck >> 16) % 1500)));
            if round % 50 == 49 {
                rig.settle();
            }
        }
        rig.settle();
        assert!(rig.engine.inner().facts.looked.is_some());
    }

    /// For the lead and for whoever changes the drawing: what a copy at 8K costs in time and memory, the whole way (painter, encoder, file).
    /// Not a test of anything: it prints. Run alone, so that no other test lifts the peak:
    /// `cargo test -p wowos -- --ignored --nocapture eight_k_save`
    #[test]
    #[ignore = "measures, and writes 100 MB into the temporary folder"]
    fn eight_k_save() {
        #[repr(C)]
        struct Counters {
            size: u32,
            faults: u32,
            peak: usize,
            now: usize,
            rest: [usize; 6],
        }
        windows::core::link!("kernel32.dll" "system" fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, size: u32) -> i32);
        let working_set = || {
            let mut counters = Counters { size: size_of::<Counters>() as u32, faults: 0, peak: 0, now: 0, rest: [0; 6] };
            // SAFETY: the structure is the one the call fills, and says how large it is; the handle is the pseudo handle of this process.
            unsafe { K32GetProcessMemoryInfo(-1, &mut counters, counters.size) };
            (counters.now as f64 / 1_048_576.0, counters.peak as f64 / 1_048_576.0)
        };
        let _com = ComGuard::apartment();
        let dir = scratch("eight-k");
        let before = working_set();
        for design in [Design::Haze, Design::Ridges, Design::Silk, Design::Paper] {
            for (width, height, most) in [(3840, 2160, MOST_SAVED_PNG_PIXELS), (7680, 4320, MOST_SAVED_PNG_PIXELS)] {
                let order = Order { design, palette: Palette::Blue, dark: true, seed: 2, hue: 0, width, height };
                let target = dir.join(format!("{}-{width}.{}", design.word(), extension_of(width, height, most)));
                let started = Instant::now();
                paint_to(&order, &target, most, &|| false, &mut |_| {}).map_err(|stop| format!("{stop:?}")).unwrap();
                let (now, peak) = working_set();
                println!(
                    "{} {width}x{height}: {:.2} s, file {:.1} MB, working set {now:.1} MB now, peak {peak:.1} MB (before {:.1} MB, peak {:.1} MB)",
                    design.word(),
                    started.elapsed().as_secs_f64(),
                    fs::metadata(&target).unwrap().len() as f64 / 1_048_576.0,
                    before.0,
                    before.1
                );
                let _ = fs::remove_file(&target);
            }
        }
    }

    /// The average of each channel of a picture, as (red, green, blue).
    fn average(bytes: &[u8], name: &str, dir: &Path) -> (f64, f64, f64) {
        let file = dir.join(name);
        fs::write(&file, bytes).unwrap();
        let image = imaging::load_scaled(&file.to_string_lossy(), None, 32, 20).unwrap();
        let count = f64::from(image.width * image.height);
        let sum = |channel: usize| image.bgra.chunks_exact(4).map(|pixel| f64::from(pixel[channel])).sum::<f64>() / count;
        (sum(2), sum(1), sum(0))
    }

    #[test]
    fn small_pictures_keep_their_colours_the_blue_is_blue_and_what_a_display_shows_is_not_turned_round() {
        let _com = ComGuard::apartment();
        let rig = rig("small-colours", &[(64, 40)]);
        // What a display shows now, which is ours: a blue design stays blue, and is not turned round.
        rig.drawn();
        rig.settle();
        let now = rig.engine.small(&Ask::Now { display: 0, width: 64, height: 40 }).unwrap();
        let (r, _, b) = average(&now.bytes, "now.jpg", &rig.dir);
        assert!(b > r, "{r} {b}");
        // A design in blue is bluer than it is red, and a light one in rose the other way round.
        for design in ["haze", "ridges", "silk", "paper"] {
            for (palette, light) in [("blue", true), ("blue", false), ("rose", true), ("rose", false)] {
                let ask = Ask::Design { design: design.into(), palette: palette.into(), dark: !light, seed: 3, width: 192, height: 120, hue: 0 };
                let picture = rig.engine.small(&ask).unwrap();
                let (r, _, b) = average(&picture.bytes, &format!("{design}-{palette}-{}.jpg", if light { "light" } else { "dark" }), &rig.dir);
                if palette == "blue" {
                    assert!(b > r, "{design} {palette} light={light}: red {r}, blue {b}");
                } else if light {
                    // The dark rose of some designs goes over into violet, so only the light ones are held to it.
                    assert!(r > b, "{design} {palette} light={light}: red {r}, blue {b}");
                }
            }
        }
    }

    // What was there before is not lost ------------------------------------------------------------------------------------------------

    impl Rig {
        /// How many files hold exactly this, among the copies of what was there before and those that were kept apart.
        fn kept(&self, bytes: &[u8]) -> usize {
            let folders = [self.fake.places.copies.clone(), self.fake.places.copies.with_file_name("before (kept)")];
            let files = folders.iter().filter_map(|folder| fs::read_dir(folder).ok()).flatten().filter_map(Result::ok);
            files.filter(|entry| fs::read(entry.path()).is_ok_and(|one| one == bytes)).count()
        }

        /// The person puts up a picture of their own, outside WowOS.
        fn later(&self, display: usize) -> PathBuf {
            let theirs = self.dir.join("later.png");
            plain(&theirs, 64, 40, (1, 2, 3));
            self.fake.desktop.choose([ONE, TWO][display], &theirs.to_string_lossy());
            theirs
        }

        /// The display gets another id, as after another port, a dock or a driver.
        fn renamed(&self, display: usize, id: &str) {
            let mut stage = self.fake.desktop.stage.lock().unwrap();
            stage.monitors[display].id = id.to_owned();
            stage.named[display].0 = id.to_owned();
        }

        fn back_to_windows(&self) {
            self.change(|settings| settings.source = WallpaperSource::Windows);
            self.settle();
        }

        fn errand(&self) -> i32 {
            let _com = ComGuard::apartment();
            errand(&self.fake.desktop, &self.fake.places, &self.fake.album)
        }
    }

    #[test]
    fn an_old_picture_whose_file_is_gone_is_kept_when_a_later_one_makes_the_record_useless() {
        if dry_run() {
            return;
        }
        // By the button (which switches the source), and by a click on a design after the person's later picture.
        for button in [true, false] {
            let rig = rig(if button { "later-button" } else { "later-click" }, &[(64, 40)]);
            let old = fs::read(&rig.mine[0]).unwrap();
            rig.drawn();
            rig.settle();
            fs::remove_file(&rig.mine[0]).unwrap();
            let theirs = rig.later(0);
            if button {
                rig.back_to_windows();
                assert_eq!(rig.shows(0), theirs.to_string_lossy());
            } else {
                rig.change(|settings| settings.seed = 77);
                rig.settle();
                assert!(rig.is_ours(0));
                assert_eq!(rig.record().before.unwrap().displays[0].named, theirs.to_string_lossy());
            }
            assert_eq!(rig.kept(&old), 1, "button {button}: our copy is the only one left of it");
        }
        // With the file still in its place there is nothing to keep.
        let rig = rig("later-there", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        rig.later(0);
        rig.back_to_windows();
        assert_eq!(rig.kept(&fs::read(&rig.mine[0]).unwrap()), 0);
    }

    #[test]
    fn a_picture_that_the_person_chooses_while_ours_is_drawn_is_recorded_or_left_alone() {
        if dry_run() {
            return;
        }
        for click in [true, false] {
            let rig = rig(if click { "during-click" } else { "during-itself" }, &[(64, 40)]);
            rig.change(|settings| settings.scheme = WallpaperScheme::Theme);
            rig.drawn();
            rig.settle();
            let (dir, desktop) = (rig.dir.clone(), rig.fake.desktop.clone());
            let theirs = dir.join("later.png");
            plain(&theirs, 64, 40, (1, 2, 3));
            let name = theirs.to_string_lossy().into_owned();
            *lock(&rig.engine.cut) = Some(Arc::new(move |at: Step| {
                if at == Step::Drawn {
                    desktop.choose(ONE, &name);
                }
                false
            }));
            if click {
                rig.change(|settings| settings.seed = 78);
                rig.settle();
                assert!(rig.is_ours(0), "the person clicked: ours goes up");
                assert_eq!(rig.record().before.unwrap().displays[0].named, theirs.to_string_lossy(), "and what it covers is what will come back");
            } else {
                // Light and dark change by themselves.
                rig.fake.dark.store(false, Ordering::SeqCst);
                rig.tick();
                rig.settle();
                assert_eq!(rig.shows(0), theirs.to_string_lossy(), "nobody clicked: the person's picture stays");
                assert_eq!(rig.info().state, State::Other);
            }
        }
    }

    #[test]
    fn a_click_for_which_explorer_goes_while_the_picture_is_drawn_is_not_lost() {
        if dry_run() {
            return;
        }
        let rig = rig("gone-meanwhile", &[(64, 40)]);
        let (desktop, once) = (rig.fake.desktop.clone(), AtomicBool::new(true));
        *lock(&rig.engine.cut) = Some(Arc::new(move |at: Step| {
            if at == Step::Drawn && once.swap(false, Ordering::SeqCst) {
                desktop.stage.lock().unwrap().unlisted = 1;
            }
            false
        }));
        rig.drawn();
        rig.settle();
        assert_eq!((rig.sets(), rig.fake.places.record.exists()), (0, false));
        thread::sleep(Duration::from_millis(350));
        rig.tick();
        rig.settle();
        assert!(rig.is_ours(0));
        assert_eq!(rig.record().before.unwrap().displays[0].named, rig.mine[0].to_string_lossy());
    }

    #[test]
    fn a_click_stopped_by_the_next_one_in_the_same_second_keeps_both_old_pictures() {
        if dry_run() {
            return;
        }
        let rig = rig("same-second", &[(64, 40), (64, 40)]);
        let old: Vec<Vec<u8>> = rig.mine.iter().map(|file| fs::read(file).unwrap()).collect();
        // Both pictures are drawn once, so that the two passes below take no time.
        rig.drawn();
        rig.settle();
        rig.change(|settings| settings.seed = 79);
        rig.settle();
        rig.back_to_windows();
        let within = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_millis();
        while within() > 60 {
            thread::sleep(Duration::from_millis(5));
        }
        // The first pass is stopped after it has set one display.
        let once = AtomicBool::new(true);
        *lock(&rig.engine.cut) = Some(Arc::new(move |at: Step| at == Step::Set && once.swap(false, Ordering::SeqCst)));
        rig.drawn();
        rig.settle();
        rig.change(|settings| settings.seed = 1);
        rig.settle();
        for file in &rig.mine {
            fs::remove_file(file).unwrap();
        }
        assert!(old.iter().all(|old| rig.kept(old) > 0));
        rig.back_to_windows();
        for (display, old) in old.iter().enumerate() {
            assert_eq!(&fs::read(rig.shows(display)).unwrap(), old, "display {display} has its own old picture back, from the copy");
        }
    }

    #[test]
    fn a_display_with_another_id_since_gets_its_old_picture_back_unless_that_would_be_a_guess() {
        if dry_run() {
            return;
        }
        const NEW: [&str; 2] = [r"\\?\DISPLAY#ONE#9&aa&0&UID7#{e6f07b5f}", r"\\?\DISPLAY#TWO#9&bb&0&UID8#{e6f07b5f}"];
        // One of one, one of two, and both at their places.
        for (name, sizes, renamed) in [("id-one", 1, 1), ("id-one-of-two", 2, 1), ("id-both", 2, 2)] {
            let rig = rig(name, &[(64, 40), (64, 40)][..sizes]);
            rig.drawn();
            rig.settle();
            (0..renamed).for_each(|display| rig.renamed(display, NEW[display]));
            rig.back_to_windows();
            for display in 0..sizes {
                let id = if display < renamed { NEW[display] } else { [ONE, TWO][display] };
                assert_eq!(rig.fake.desktop.shows(id), rig.mine[display].to_string_lossy(), "{name}, display {display}");
            }
            assert!(rig.record().before.is_none() && !rig.info().can_restore);
        }
        // It lies elsewhere now, and is the only one: taken for the one that is missing.
        let rig = self::rig("id-moved", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        rig.renamed(0, NEW[0]);
        rig.fake.desktop.stage.lock().unwrap().monitors[0].bounds = PxRect::new(100, 0, 164, 40);
        rig.back_to_windows();
        assert_eq!(rig.fake.desktop.shows(NEW[0]), rig.mine[0].to_string_lossy());
        // Two that both lie elsewhere: which was which is not known. Nothing is set, nothing is lost, and the page can say so.
        let rig = self::rig("id-guess", &[(64, 40), (64, 40)]);
        rig.drawn();
        rig.settle();
        for display in 0..2 {
            rig.renamed(display, NEW[display]);
            rig.fake.desktop.stage.lock().unwrap().monitors[display].bounds = PxRect::new(500 + 64 * display as i32, 0, 564 + 64 * display as i32, 40);
        }
        let sets = rig.sets();
        rig.back_to_windows();
        assert_eq!(rig.sets(), sets);
        assert_eq!(rig.record().before.unwrap().displays.len(), 2);
        assert_eq!((rig.info().state, rig.info().can_restore), (State::Refused, true));
    }

    #[test]
    fn a_slideshow_does_not_cover_a_picture_of_the_persons_on_another_display() {
        if dry_run() {
            return;
        }
        let rig = rig("slideshow-beside", &[(64, 40), (64, 40)]);
        {
            let mut stage = rig.fake.desktop.stage.lock().unwrap();
            stage.kind = Some(2);
            stage.slideshow = Some(wallpaper_change::Slideshow { items: vec![rig.dir.to_string_lossy().into_owned()], shuffle: false, every_ms: 60_000 });
        }
        rig.drawn();
        rig.settle();
        let theirs = rig.later(1);
        rig.back_to_windows();
        assert!(!rig.fake.desktop.stage.lock().unwrap().done.contains(&"slideshow".to_owned()));
        assert_eq!((rig.shows(0), rig.shows(1)), (rig.mine[0].to_string_lossy().into_owned(), theirs.to_string_lossy().into_owned()));
    }

    #[test]
    fn no_display_at_all_and_a_damaged_record_are_failures_of_a_putting_back() {
        if dry_run() {
            return;
        }
        // Explorer is starting anew and lists no display for a moment.
        let rig = rig("no-display", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let monitors = std::mem::take(&mut rig.fake.desktop.stage.lock().unwrap().monitors);
        rig.back_to_windows();
        assert_eq!((rig.info().state, rig.record().before.is_some()), (State::Refused, true));
        assert_eq!(rig.errand(), 1);
        rig.fake.desktop.stage.lock().unwrap().monitors = monitors;
        assert_eq!(rig.errand(), 0);
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        // The record is damaged: the page is told, although it is put aside when it is read first.
        let rig = self::rig("damaged-back", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        fs::write(&rig.fake.places.record, "not a record").unwrap();
        rig.back_to_windows();
        assert_eq!(rig.info().state, State::Refused);
    }

    #[test]
    fn a_moment_in_which_explorer_names_nothing_does_not_cost_the_way_back() {
        if dry_run() {
            return;
        }
        let nothing_for = |rig: &Rig, times: u32| rig.fake.desktop.stage.lock().unwrap().lagging.push((ONE.to_owned(), String::new(), times));
        let rig = rig("empty-back", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        nothing_for(&rig, 2);
        rig.back_to_windows();
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        // A click in such a moment does not take ours, or the person's picture, for a plain colour either.
        for ours_is_up in [true, false] {
            let rig = self::rig(if ours_is_up { "empty-ours" } else { "empty-theirs" }, &[(64, 40)]);
            if ours_is_up {
                rig.drawn();
                rig.settle();
            }
            nothing_for(&rig, 2);
            rig.change(|settings| (settings.source, settings.seed) = (WallpaperSource::Drawn, 81));
            rig.settle();
            assert_eq!(rig.record().before.unwrap().displays[0].named, rig.mine[0].to_string_lossy());
        }
    }

    #[test]
    fn a_lost_record_takes_neither_the_file_that_the_desktop_names_nor_the_copy_and_the_page_is_told() {
        if dry_run() {
            return;
        }
        // The record is damaged and the button meets it; a look has met it first and put it aside; or it is gone.
        for (name, damaged, look) in [("lost-damaged", true, false), ("lost-look", true, true), ("lost-gone", false, false)] {
            let rig = rig(name, &[(64, 40)]);
            let old = fs::read(&rig.mine[0]).unwrap();
            rig.drawn();
            rig.settle();
            let shown = rig.shows(0);
            if damaged {
                fs::write(&rig.fake.places.record, "{ damaged").unwrap();
            } else {
                fs::remove_file(&rig.fake.places.record).unwrap();
            }
            if look {
                rig.engine.ask(&rig.host, Kind::Look, Instant::now());
                rig.settle();
            }
            rig.back_to_windows();
            assert!(rig.shows(0) == shown && Path::new(&shown).is_file(), "{name}: the desktop names it, so it stays");
            assert_eq!((rig.info().state, rig.kept(&old)), (State::Refused, 1), "{name}");
            // The person's file is gone as well, and the program is uninstalled: our copy is in Pictures before the folder goes.
            fs::remove_file(&rig.mine[0]).unwrap();
            assert_eq!(rig.errand(), 2, "{name}");
            assert!(fs::read(rig.fake.album.join("Wallpaper from before.png")).unwrap() == old, "{name}");
        }
    }

    // The uninstaller's errand ---------------------------------------------------------------------------------------------------------

    #[test]
    fn after_the_errand_nobodys_picture_is_left_only_in_the_folder_that_is_deleted_next() {
        if dry_run() {
            return;
        }
        // The old picture is in its place: it comes back, and there is nothing to save.
        let rig = rig("errand-there", &[(64, 40)]);
        assert_eq!(rig.errand(), 0, "nothing was ever put up");
        rig.drawn();
        rig.settle();
        assert_eq!((rig.errand(), rig.shows(0)), (0, rig.mine[0].to_string_lossy().into_owned()));
        assert!(!rig.fake.album.exists());
        // Its file is gone: it comes back from our copy, which is saved into Pictures and shown from there, lying as it lay.
        let rig = self::rig("errand-gone", &[(64, 40)]);
        let old = fs::read(&rig.mine[0]).unwrap();
        rig.fake.desktop.stage.lock().unwrap().position = Position::Fit;
        rig.drawn();
        rig.settle();
        fs::remove_file(&rig.mine[0]).unwrap();
        assert_eq!(rig.errand(), 2);
        let shown = PathBuf::from(rig.shows(0));
        assert_eq!(shown, rig.fake.album.join("Wallpaper from before.png"));
        assert!(fs::read(&shown).unwrap() == old);
        assert_eq!(rig.fake.desktop.stage.lock().unwrap().position, Position::Fit);
        // Run by hand once more, it saves nothing twice.
        rig.errand();
        assert_eq!(fs::read_dir(&rig.fake.album).unwrap().count(), 1);
    }

    #[test]
    fn the_errand_saves_what_is_owed_to_a_display_that_is_not_attached_and_what_was_kept_apart() {
        if dry_run() {
            return;
        }
        // The second display is not attached. Its old picture is in its place, and then it is not.
        for gone in [false, true] {
            let rig = rig(if gone { "errand-away-gone" } else { "errand-away" }, &[(64, 40), (64, 40)]);
            let old = fs::read(&rig.mine[1]).unwrap();
            rig.drawn();
            rig.settle();
            rig.fake.desktop.stage.lock().unwrap().monitors.truncate(1);
            if gone {
                fs::remove_file(&rig.mine[1]).unwrap();
            }
            assert_eq!(rig.errand(), if gone { 2 } else { 0 });
            assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
            assert_eq!(fs::read(rig.fake.album.join("Wallpaper from before.png")).ok(), gone.then_some(old));
            assert_eq!(rig.record().before.map(|before| before.displays.len()), Some(1), "run by hand, the display is still owed its picture");
        }
        // The record was damaged and its copies were put aside; ours is up, and nothing says what was there.
        let rig = self::rig("errand-kept", &[(64, 40)]);
        let old = fs::read(&rig.mine[0]).unwrap();
        rig.drawn();
        rig.settle();
        fs::remove_file(&rig.mine[0]).unwrap();
        fs::write(&rig.fake.places.record, "not a record").unwrap();
        rig.change(|settings| settings.seed = 80);
        rig.settle();
        assert_eq!(rig.kept(&old), 1);
        assert_eq!(rig.errand(), 2);
        assert!(fs::read(rig.fake.album.join("Wallpaper from before.png")).unwrap() == old);
        // Pictures cannot be written: what we keep stays.
        fs::remove_dir_all(&rig.fake.album).unwrap();
        fs::write(&rig.fake.album, "a file where the folder should be").unwrap();
        assert_eq!(rig.errand(), 1);
    }

    #[test]
    fn a_refusal_of_windows_leaves_the_old_picture_lying_as_it_lay() {
        if dry_run() {
            return;
        }
        let rig = rig("refused-lies", &[(64, 40)]);
        {
            let mut stage = rig.fake.desktop.stage.lock().unwrap();
            stage.position = Position::Fit;
            stage.refuse_set = true;
        }
        rig.drawn();
        rig.settle();
        assert_eq!(rig.info().state, State::Refused);
        assert_eq!((rig.shows(0), rig.fake.desktop.stage.lock().unwrap().position), (rig.mine[0].to_string_lossy().into_owned(), Position::Fit));
    }

    // The folder of the person's pictures ----------------------------------------------------------------------------------------------

    impl Rig {
        /// A folder of two pictures of the person's, which the program has been told is the one that was chosen.
        fn pictures(&self) -> PathBuf {
            let folder = self.dir.join("Holiday");
            fs::create_dir_all(&folder).unwrap();
            plain(&folder.join("a.png"), 16, 10, (10, 20, 30));
            plain(&folder.join("b.png"), 16, 10, (30, 20, 10));
            *lock(&self.fake.folder) = Some(folder.clone());
            folder
        }

        fn folder_source(&self) {
            self.change(|settings| settings.source = WallpaperSource::Folder);
        }

        fn show_of(&self) -> Option<Slideshow> {
            self.fake.desktop.stage.lock().unwrap().slideshow.clone()
        }

        fn slideshows(&self) -> usize {
            self.fake.desktop.stage.lock().unwrap().done.iter().filter(|call| *call == "slideshow").count()
        }

        /// A look at the displays, as the page asks for one.
        fn look(&self) {
            self.engine.ask(&self.host, Kind::Look, Instant::now());
            self.settle();
        }
    }

    /// Waits until `what` is so, asking again: the worker answers when it is ready, and no test waits a time that it guesses.
    fn eventually(what: &str, mut done: impl FnMut() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(30), "{what} did not come");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_folder_becomes_a_slideshow_on_every_display_after_the_record_of_what_was_there_and_the_slideshow_that_is_to_be_ours() {
        if dry_run() {
            return;
        }
        let rig = rig("folder-set", &[(64, 40), (64, 40)]);
        let folder = rig.pictures();
        // The power goes right before the slideshow is set.
        let once = AtomicBool::new(true);
        *lock(&rig.engine.cut) = Some(Arc::new(move |at: Step| at == Step::Recorded && once.swap(false, Ordering::SeqCst)));
        rig.folder_source();
        rig.settle();
        assert_eq!((rig.show_of(), rig.slideshows()), (None, 0), "nothing was set");
        let record = rig.record();
        assert_eq!(record.show.as_ref().map(|show| show.items.clone()), Some(vec![folder.to_string_lossy().into_owned()]), "the record already says which is ours");
        let before = record.before.as_ref().expect("and what was there");
        assert_eq!(before.displays.len(), 2);
        assert!(before.displays.iter().all(|was| was.copy.as_ref().is_some_and(|copy| rig.fake.places.copies.join(copy).is_file())), "with its copies");
        // The program starts again, and the person chooses the folder once more.
        *lock(&rig.engine.cut) = None;
        let again = rig.restarted();
        again.engine.folder_chosen(&again.host);
        again.settle();
        let show = Slideshow { items: vec![folder.to_string_lossy().into_owned()], shuffle: true, every_ms: 24 * 60 * 60 * 1000 };
        assert_eq!(again.show_of(), Some(show.clone()));
        assert_eq!(again.fake.desktop.stage.lock().unwrap().position, Position::Fill);
        let record = again.record();
        assert_eq!((record.show, record.before.map(|before| before.displays[0].named.clone())), (Some(show), Some(rig.mine[0].to_string_lossy().into_owned())));
        let info = again.info();
        assert_eq!((info.state, info.can_restore, info.problem, info.folder.as_deref()), (State::Idle, true, None, Some("Holiday")));
        assert!(info.displays.iter().all(|display| !display.ours), "no picture of WowOS's is up");
        assert!(!serde_json::to_string(&info).unwrap().contains(&*folder.to_string_lossy().replace('\\', "\\\\")), "the page is told a name, and no place");
        assert!(again.fake.pokes.load(Ordering::SeqCst) >= 1, "the look thread is told");
    }

    #[test]
    fn the_slideshow_follows_how_often_whether_shuffled_and_how_the_pictures_lie_and_only_those() {
        if dry_run() {
            return;
        }
        let rig = rig("folder-options", &[(64, 40)]);
        let folder = rig.pictures();
        rig.folder_source();
        rig.settle();
        assert_eq!(rig.slideshows(), 1);
        rig.change(|settings| {
            settings.every = WallpaperEvery::HalfHour;
            settings.shuffle = false;
            settings.fit = WallpaperFit::Fit;
        });
        rig.settle();
        let show = Slideshow { items: vec![folder.to_string_lossy().into_owned()], shuffle: false, every_ms: 30 * 60 * 1000 };
        assert_eq!((rig.show_of(), rig.slideshows()), (Some(show), 2));
        assert_eq!(rig.fake.desktop.stage.lock().unwrap().position, Position::Fit);
        rig.change(|settings| settings.every = WallpaperEvery::Hour);
        rig.settle();
        assert_eq!(rig.show_of().map(|show| show.every_ms), Some(60 * 60 * 1000));
        // What a drawn picture is made of is no business of the slideshow's.
        let calls = rig.slideshows();
        rig.change(|settings| {
            settings.hue = 40;
            settings.seed = 9;
            settings.design = WallpaperDesign::Silk;
            settings.change = WallpaperChange::Day;
        });
        rig.settle();
        assert_eq!((rig.slideshows(), rig.sets()), (calls, 0));
        // The same folder chosen again is set again.
        rig.engine.folder_chosen(&rig.host);
        rig.settle();
        assert_eq!(rig.slideshows(), calls + 1);
        // With the source at Windows a folder that is chosen sets nothing.
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        let after = rig.slideshows();
        rig.engine.folder_chosen(&rig.host);
        rig.settle();
        assert_eq!(rig.slideshows(), after);
    }

    #[test]
    fn leaving_the_folder_for_windows_puts_back_what_was_there_before_the_slideshow() {
        if dry_run() {
            return;
        }
        let rig = rig("folder-back", &[(64, 40), (64, 40)]);
        rig.pictures();
        rig.folder_source();
        rig.settle();
        assert!(rig.show_of().is_some());
        // Windows names the picture of the slideshow that is up just now, which is one of the person's, and not a thing to keep.
        rig.fake.desktop.choose(ONE, &rig.dir.join("Holiday").join("a.png").to_string_lossy());
        rig.back_to_windows();
        assert_eq!((rig.shows(0), rig.shows(1)), (rig.mine[0].to_string_lossy().into_owned(), rig.mine[1].to_string_lossy().into_owned()));
        let stage = rig.fake.desktop.stage.lock().unwrap();
        assert_eq!((stage.slideshow.is_none(), stage.kind), (true, Some(0)));
        drop(stage);
        let record = rig.record();
        assert_eq!((record.show, record.before), (None, None), "nothing is owed any more");
        assert!(!rig.info().can_restore);
    }

    #[test]
    fn a_slideshow_that_was_there_before_comes_back_and_so_does_the_picture_that_a_drawn_one_covered() {
        if dry_run() {
            return;
        }
        // The person had a slideshow of their own.
        let rig = rig("folder-theirs", &[(64, 40)]);
        rig.pictures();
        let theirs = Slideshow { items: vec![rig.dir.join("Theirs").to_string_lossy().into_owned()], shuffle: false, every_ms: 600_000 };
        {
            let mut stage = rig.fake.desktop.stage.lock().unwrap();
            stage.kind = Some(2);
            stage.slideshow = Some(theirs.clone());
        }
        rig.folder_source();
        rig.settle();
        assert_ne!(rig.show_of().as_ref(), Some(&theirs), "ours is up");
        assert_eq!(rig.record().before.unwrap().slideshow, Some(theirs.clone()));
        rig.back_to_windows();
        assert_eq!(rig.show_of(), Some(theirs));
        // Pictures of ours, then the folder over them, then Windows: the picture that was there at the very start is what comes back.
        let rig = self::rig("folder-over-drawn", &[(64, 40)]);
        rig.pictures();
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0));
        rig.folder_source();
        rig.settle();
        assert!(rig.show_of().is_some(), "the folder replaced our picture, with nothing put back in between");
        assert_eq!(rig.record().before.unwrap().displays[0].named, rig.mine[0].to_string_lossy(), "and the record is what it was");
        rig.back_to_windows();
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
    }

    #[test]
    fn a_picture_from_the_slideshow_that_is_up_is_never_taken_for_the_one_that_was_there_before() {
        if dry_run() {
            return;
        }
        let rig = rig("folder-not-before", &[(64, 40)]);
        let folder = rig.pictures();
        rig.folder_source();
        rig.settle();
        let slide = folder.join("a.png").to_string_lossy().into_owned();
        rig.fake.desktop.choose(ONE, &slide);
        // A look says that it is ours, and the page does not say that another picture is up.
        rig.look();
        assert_eq!(rig.info().state, State::Idle);
        // Drawn pictures come over it, and what is recorded as before is still the picture that was there before everything.
        rig.drawn();
        rig.settle();
        assert!(rig.is_ours(0));
        assert_eq!(rig.record().before.unwrap().displays[0].named, rig.mine[0].to_string_lossy());
        assert_eq!(rig.record().show, None, "a slideshow that is not up is not noted as ours");
        rig.back_to_windows();
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        // The same when the person's picture is covered by the slideshow, and a change by a picture of ours begins from the slideshow.
        let rig = self::rig("folder-not-before-2", &[(64, 40)]);
        let folder = rig.pictures();
        rig.folder_source();
        rig.settle();
        rig.fake.desktop.choose(ONE, &folder.join("b.png").to_string_lossy());
        rig.change(|settings| settings.source = WallpaperSource::Drawn);
        rig.settle();
        assert_eq!(rig.record().before.unwrap().displays[0].named, rig.mine[0].to_string_lossy());
    }

    #[test]
    fn another_slideshow_that_the_person_sets_is_theirs_and_stays() {
        if dry_run() {
            return;
        }
        let rig = rig("folder-person", &[(64, 40)]);
        rig.pictures();
        rig.folder_source();
        rig.settle();
        // In Windows' own settings, another folder.
        let theirs = Slideshow { items: vec![rig.dir.join("Elsewhere").to_string_lossy().into_owned()], shuffle: true, every_ms: 60_000 };
        rig.fake.desktop.stage.lock().unwrap().slideshow = Some(theirs.clone());
        rig.look();
        assert_eq!(rig.info().state, State::Other, "the page says that another picture is up");
        // Leaving for Windows changes nothing of theirs, and the record of what was there goes, as for a picture that they chose.
        rig.back_to_windows();
        assert_eq!(rig.show_of(), Some(theirs));
        let record = rig.record();
        assert_eq!((record.before, record.show), (None, None));
        assert!(!rig.info().can_restore);
    }

    #[test]
    fn a_folder_that_is_empty_or_gone_changes_nothing_and_the_page_is_told_why() {
        if dry_run() {
            return;
        }
        let rig = rig("folder-refused", &[(64, 40)]);
        let folder = rig.pictures();
        fs::remove_file(folder.join("a.png")).unwrap();
        fs::remove_file(folder.join("b.png")).unwrap();
        rig.folder_source();
        rig.settle();
        let info = rig.info();
        assert_eq!((info.state, info.problem), (State::Refused, Some(Problem::Empty)));
        assert_eq!((rig.show_of(), rig.sets(), rig.fake.desktop.stage.lock().unwrap().done.len()), (None, 0, 0), "nothing was touched");
        assert!(!rig.fake.places.record.exists(), "and nothing was recorded");
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        // A picture is put in, and the folder is chosen again.
        plain(&folder.join("c.png"), 16, 10, (1, 2, 3));
        rig.engine.folder_chosen(&rig.host);
        rig.settle();
        let info = rig.info();
        assert_eq!((info.state, info.problem), (State::Idle, None));
        assert!(rig.show_of().is_some());
        // The folder is taken away while its slideshow is up: nothing is changed, the slideshow runs on, and the page says why.
        fs::remove_dir_all(&folder).unwrap();
        rig.engine.folder_chosen(&rig.host);
        rig.settle();
        let info = rig.info();
        assert_eq!((info.state, info.problem), (State::Refused, Some(Problem::Gone)));
        assert!(rig.show_of().is_some());
        // A folder that was never chosen is no folder.
        *lock(&rig.fake.folder) = None;
        rig.engine.folder_chosen(&rig.host);
        rig.settle();
        assert_eq!(rig.info().problem, Some(Problem::Gone));
        assert_eq!(rig.info().folder, None);
        // And a change of anything else clears the reason.
        rig.change(|settings| settings.source = WallpaperSource::Windows);
        rig.settle();
        assert_eq!(rig.info().problem, None);
    }

    #[test]
    fn a_slideshow_that_windows_does_not_take_is_refused_not_noted_as_ours_and_leaves_the_old_picture() {
        if dry_run() {
            return;
        }
        let rig = rig("folder-not-taken", &[(64, 40)]);
        rig.pictures();
        rig.fake.desktop.stage.lock().unwrap().ignore_show = true;
        rig.folder_source();
        rig.settle();
        assert_eq!(rig.info().state, State::Refused);
        assert_eq!(rig.record().show, None, "not noted as ours: it is not up");
        assert!(rig.record().before.is_some(), "what was there is recorded all the same");
        assert_eq!(rig.shows(0), rig.mine[0].to_string_lossy());
        assert_eq!(rig.fake.desktop.stage.lock().unwrap().position, Position::Fill);
    }

    #[test]
    fn nothing_is_drawn_or_set_by_itself_for_a_folder_and_a_choice_that_found_no_display_is_tried_again() {
        if dry_run() {
            return;
        }
        let rig = rig("folder-itself", &[(64, 40)]);
        rig.pictures();
        rig.folder_source();
        rig.settle();
        let calls = rig.slideshows();
        // Dark mode, a new day, and a look: Windows runs the slideshow.
        rig.change(|settings| settings.change = WallpaperChange::Day);
        rig.fake.dark.store(false, Ordering::SeqCst);
        rig.fake.today.store(20_261_227, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert_eq!((rig.slideshows(), rig.sets(), rig.files().len()), (calls, 0, 0));
        // Explorer lists no display at the moment of the choice: it waits, and is tried again when it can be.
        let again = self::rig("folder-no-display", &[(64, 40)]);
        again.pictures();
        again.fake.desktop.stage.lock().unwrap().unlisted = 1;
        again.folder_source();
        again.settle();
        assert_eq!((again.show_of(), again.fake.places.record.exists()), (None, false), "nothing was done, nothing was recorded");
        eventually("the slideshow", || {
            again.tick();
            again.settle();
            again.show_of().is_some()
        });
        assert_eq!(again.info().state, State::Idle);
    }

    #[test]
    fn safe_mode_sets_no_slideshow_and_a_dry_run_only_says_so() {
        let rig = rig("folder-locks", &[(64, 40)]);
        rig.pictures();
        lock(&rig.fake.locks).safe = true;
        rig.folder_source();
        rig.settle();
        assert_eq!((rig.show_of(), rig.info().state), (None, State::Safe));
        assert!(!rig.fake.places.record.exists());
        lock(&rig.fake.locks).safe = false;
        if dry_run() {
            rig.engine.folder_chosen(&rig.host);
            rig.settle();
            assert_eq!((rig.show_of(), rig.fake.desktop.stage.lock().unwrap().done.len()), (None, 0), "a dry run changes nothing and records nothing");
            assert!(!rig.fake.places.record.exists());
        }
    }

    #[test]
    fn power_goes_at_every_step_of_a_change_to_a_folder_and_the_old_picture_can_still_be_put_back() {
        if dry_run() {
            return;
        }
        let mut cuts = 0;
        for nth in 0..8 {
            let rig = rig(&format!("folder-power-{nth}"), &[(64, 40)]);
            rig.pictures();
            let count = Arc::new(AtomicUsize::new(0));
            let fired = Arc::new(AtomicBool::new(false));
            let (counter, flag) = (count.clone(), fired.clone());
            *lock(&rig.engine.cut) = Some(Arc::new(move |_: Step| {
                let at = counter.fetch_add(1, Ordering::SeqCst);
                if at == nth {
                    flag.store(true, Ordering::SeqCst);
                }
                at == nth
            }));
            rig.folder_source();
            rig.settle();
            if !fired.load(Ordering::SeqCst) {
                assert!(rig.show_of().is_some());
                break;
            }
            cuts += 1;
            // The program starts again: the desktop shows the person's picture or the whole slideshow, and the old picture can be put back.
            let again = rig.restarted();
            let up = again.show_of().is_some();
            if !up {
                assert_eq!(again.shows(0), again.mine[0].to_string_lossy(), "step {nth}");
            }
            again.back_to_windows();
            assert_eq!(again.shows(0), again.mine[0].to_string_lossy(), "step {nth} (the slideshow was {})", if up { "up" } else { "not up" });
            assert!(again.show_of().is_none(), "step {nth}");
            // And the change can be done again.
            again.folder_source();
            again.settle();
            assert!(again.show_of().is_some(), "step {nth}");
            assert_eq!(again.record().before.unwrap().displays[0].named, again.mine[0].to_string_lossy(), "step {nth}");
        }
        assert!(cuts >= 3, "only {cuts} steps were cut at");
    }

    // Hue, a new picture every day, and a picture of its own for each display ----------------------------------------------------------

    #[test]
    fn a_turn_of_the_colours_is_drawn_and_is_a_picture_of_its_own() {
        if dry_run() {
            return;
        }
        let rig = rig("hue", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let plain_one = rig.shows(0);
        rig.change(|settings| settings.hue = 40);
        rig.settle();
        let turned = rig.shows(0);
        assert_ne!(plain_one, turned);
        assert!(turned.ends_with(&file_name(&order_for(&rig.fake.settings(), true, (64, 40), rig.fake.today(), 0))));
        assert_eq!(order_for(&rig.fake.settings(), true, (64, 40), 1, 0).hue, 40);
        assert_eq!(rig.record().last[0], Made { design: "haze".into(), palette: "blue".into(), seed: 1, hue: 40 }, "what is chosen again is chosen with its hue");
        // A hue that is beyond the turn is brought into it, and a whole turn is the same as none, as the painter says.
        let mut settings = WallpaperSettings { hue: 4000, ..WallpaperSettings::default() };
        assert_eq!(order_for(&settings, true, (8, 8), 1, 0).hue, 180);
        settings.hue = -4000;
        assert_eq!(order_for(&settings, true, (8, 8), 1, 0).hue, -180);
    }

    #[test]
    fn the_picture_of_a_day_is_the_same_all_day_and_another_the_next_and_comes_by_itself_after_midnight() {
        if dry_run() {
            return;
        }
        let rig = rig("daily", &[(64, 40)]);
        rig.change(|settings| settings.change = WallpaperChange::Day);
        rig.drawn();
        rig.settle();
        let first = rig.shows(0);
        assert!(rig.is_ours(0));
        // The same day: nothing is drawn or set again, however often the look thread asks.
        let sets = rig.sets();
        for _ in 0..3 {
            rig.tick();
            rig.settle();
        }
        assert_eq!(rig.sets(), sets);
        // After midnight it is another picture, drawn by itself, not noted as one that the person chose.
        rig.fake.today.store(20_261_227, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        let second = rig.shows(0);
        assert!(rig.is_ours(0));
        assert_ne!(first, second);
        assert_eq!(rig.record().last.len(), 1, "a day is not a choice");
        // The day after the next, back to the first date, is the first picture again: it is a function of the day.
        rig.fake.today.store(20_261_226, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert_eq!(rig.shows(0), first);
        assert_eq!(rig.files().iter().filter(|name| first.ends_with(name.as_str())).count(), 1, "the file that was drawn the first time is the one");
        // A person's picture that is up at midnight is left alone.
        let theirs = rig.later(0);
        rig.fake.today.store(20_261_228, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert_eq!(rig.shows(0), theirs.to_string_lossy());
        assert_eq!(rig.info().state, State::Other);
        // With the picture not new every day, a new day does nothing at all.
        let rig = self::rig("daily-never", &[(64, 40)]);
        rig.drawn();
        rig.settle();
        let sets = rig.sets();
        rig.fake.today.store(20_270_101, Ordering::SeqCst);
        rig.tick();
        rig.settle();
        assert_eq!(rig.sets(), sets);
    }

    #[test]
    fn a_picture_of_its_own_on_each_display_leaves_the_main_one_as_it_was_and_changes_the_others() {
        if dry_run() {
            return;
        }
        let rig = rig("own", &[(64, 40), (64, 40)]);
        rig.drawn();
        rig.settle();
        let one = rig.shows(0);
        assert_eq!(rig.shows(1), one, "the same picture on both, of the size of each");
        rig.change(|settings| settings.displays = WallpaperDisplays::Own);
        rig.settle();
        assert_eq!(rig.shows(0), one, "the main display keeps the picture that the cards show");
        assert_ne!(rig.shows(1), one);
        assert!(rig.is_ours(0) && rig.is_ours(1));
        // Back to the same on both: the files are the ones that were drawn the first time.
        rig.change(|settings| settings.displays = WallpaperDisplays::Same);
        rig.settle();
        assert_eq!((rig.shows(0), rig.shows(1)), (one.clone(), one));
    }

    #[test]
    fn what_a_day_a_display_and_any_make_of_the_seed_is_the_same_on_every_run_and_every_computer() {
        // Written down: the mixing is arithmetic on whole numbers, so that these are the numbers everywhere.
        assert_eq!(mix(1, 20_261_226), 1_177_554_592);
        assert_eq!(mix(1, 1), 198_604_328);
        assert_eq!(mix(1_000_000, 2), 665_249_097);
        let mut settings = WallpaperSettings { seed: 77, ..WallpaperSettings::default() };
        assert_eq!(seed_of(&settings, 20_261_226, 0), 77, "the chosen seed, when nothing mixes it");
        assert_eq!(seed_of(&settings, 20_261_226, 3), 77);
        settings.change = WallpaperChange::Day;
        assert_eq!(seed_of(&settings, 20_261_226, 0), mix(77, 20_261_226));
        assert_ne!(seed_of(&settings, 20_261_226, 0), seed_of(&settings, 20_261_227, 0));
        settings.displays = WallpaperDisplays::Own;
        assert_eq!(seed_of(&settings, 20_261_226, 0), mix(77, 20_261_226), "the main display is as it is without a picture of its own");
        assert_eq!(seed_of(&settings, 20_261_226, 2), mix(mix(77, 20_261_226), 2));
        assert_ne!(seed_of(&settings, 20_261_226, 1), seed_of(&settings, 20_261_226, 2));
    }

    #[test]
    fn any_takes_one_of_the_designs_that_may_be_shown_by_the_seed_in_the_set_that_is_chosen_and_never_any_other() {
        let shown: Vec<Design> = shown_designs().map(|info| info.design).collect();
        assert!(shown.len() >= 4, "{shown:?}");
        let mut settings = WallpaperSettings { design: WallpaperDesign::Any, ..WallpaperSettings::default() };
        let mut seen = HashSet::new();
        for seed in 1..=300 {
            settings.seed = seed;
            let (design, palette, drawn_with) = resolved(&settings, 20_261_226, 0);
            assert!(shown.contains(&design), "seed {seed}: {design:?}");
            assert_eq!(palette, palette_of(settings.palette), "seed {seed}: the colours are the person's, the painter takes the first set where there is none");
            assert_eq!(resolved(&settings, 20_261_226, 0), (design, palette, drawn_with), "the same seed, the same picture");
            seen.insert(design);
        }
        assert_eq!(seen.len(), shown.len(), "every design that may be shown comes up in 300 seeds: {seen:?}");
        settings.palette = WallpaperPalette::Rose;
        assert_eq!(resolved(&settings, 20_261_226, 0).1, Palette::Rose);
        // A new day is another design now and then; any is chosen for the day and the display as the seed is.
        settings.seed = 5;
        settings.change = WallpaperChange::Day;
        let days: HashSet<Design> = (20_261_201..20_261_231).map(|day| resolved(&settings, day, 0).0).collect();
        assert!(days.len() > 1, "{days:?}");
        // The hue still applies, and what is chosen is said as `any` in the list of pictures that were made.
        settings.hue = 30;
        assert_eq!(order_for(&settings, false, (8, 8), 20_261_226, 0).hue, 30);
        assert_eq!(design_word(&settings), "any");
    }

    #[test]
    fn a_design_that_may_not_be_shown_yet_is_drawn_as_the_first_and_the_words_of_the_settings_are_the_painters() {
        for (word, design) in [
            ("haze", WallpaperDesign::Haze),
            ("ridges", WallpaperDesign::Ridges),
            ("silk", WallpaperDesign::Silk),
            ("paper", WallpaperDesign::Paper),
            ("ribbons", WallpaperDesign::Ribbons),
            ("night", WallpaperDesign::Night),
            ("shallows", WallpaperDesign::Shallows),
            ("sands", WallpaperDesign::Sands),
        ] {
            assert_eq!(serde_json::to_value(design).unwrap(), word, "the settings' word");
            let painter = Design::from_word(word).expect("the painter has it");
            let may = shown_designs().any(|info| info.design == painter);
            assert_eq!(design_of(design), if may { painter } else { Design::Haze }, "{word}");
        }
        for (word, palette) in [
            ("blue", WallpaperPalette::Blue),
            ("green", WallpaperPalette::Green),
            ("rose", WallpaperPalette::Rose),
            ("violet", WallpaperPalette::Violet),
            ("graphite", WallpaperPalette::Graphite),
            ("sand", WallpaperPalette::Sand),
        ] {
            assert_eq!(serde_json::to_value(palette).unwrap(), word);
            assert_eq!(palette_of(palette).word(), word);
        }
        // What the page is offered is what may be drawn, in the painter's order.
        let offered: Vec<String> = designs_info().into_iter().map(|entry| entry.id).collect();
        assert_eq!(offered, ["haze", "ridges", "silk", "paper", "ribbons", "night", "shallows", "sands"]);
        assert!(offered.iter().all(|word| Design::from_word(word).is_some_and(|design| shown_designs().any(|info| info.design == design))));
    }

    #[test]
    fn a_copy_is_named_for_what_makes_it_again_the_design_that_any_took_the_hue_and_the_day() {
        if dry_run() {
            return;
        }
        let rig = rig("save-named", &[(96, 60)]);
        rig.change(|settings| {
            settings.hue = -30;
            settings.change = WallpaperChange::Day;
            settings.seed = 5;
        });
        assert_eq!(rig.engine.save(&rig.host, Some(SaveSize::Display)), Ok(()));
        rig.settle();
        assert_eq!(album_files(&rig), ["Haze blue dark 96x60 seed 5 hue -30 day 20261226.png"]);
        // A seed whose day makes `any` another design than Haze, so that the name cannot be mistaken for the one above, and one that has the blue set:
        // the name says the set that is drawn, which is a design's first where it has not the one that is chosen.
        let taken = |seed: u32| resolved(&WallpaperSettings { design: WallpaperDesign::Any, seed, change: WallpaperChange::Day, ..WallpaperSettings::default() }, 20_261_226, 0).0;
        let blue = |design: Design| shown_designs().any(|info| info.design == design && info.palettes.iter().any(|set| set.palette == Palette::Blue));
        let seed = (1..).find(|&seed| taken(seed) != Design::Haze && blue(taken(seed))).unwrap();
        rig.change(|settings| {
            settings.design = WallpaperDesign::Any;
            settings.seed = seed;
        });
        assert_eq!(rig.engine.save(&rig.host, Some(SaveSize::Display)), Ok(()));
        rig.settle();
        let word = taken(seed).word();
        let capital = format!("{}{}", word[..1].to_uppercase(), &word[1..]);
        let wanted = format!("{capital} blue dark 96x60 seed {seed} hue -30 day 20261226.png");
        assert_eq!(rig.info().saved.as_deref(), Some(wanted.as_str()));
    }
}
