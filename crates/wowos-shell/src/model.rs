//! The state the core shares with the interface.
//!
//! Field names and shapes match `ui/src/lib/types.ts`; a change here needs the same change there.

use serde::{Deserialize, Serialize};

use crate::journal::Journal;
use crate::load::Load;

/// A rectangle whose unit is stated where it is used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DisplayInfo {
    pub id: String,
    pub primary: bool,
    /// Device pixels per CSS pixel.
    pub scale: f64,
    /// Whole display, physical pixels on the virtual screen.
    pub bounds: Rect,
    /// The part not reserved by bars, same units.
    pub work: Rect,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct WindowInfo {
    pub id: i64,
    pub title: String,
    pub minimized: bool,
    pub focused: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DockApp {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub pinned: bool,
    pub running: bool,
    pub attention: bool,
    pub launching: bool,
    pub elevated: bool,
    pub windows: Vec<WindowInfo>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DockSpecial {
    pub id: String,
    pub name: String,
    pub icon: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum DockItem {
    App(DockApp),
    Files(DockSpecial),
    Grid(DockSpecial),
    /// A folder that the person keeps there.
    Folder(DockSpecial),
    Downloads(DockSpecial),
    Bin(DockSpecial),
    Separator { id: String },
}

impl DockItem {
    pub fn id(&self) -> &str {
        match self {
            DockItem::App(app) => &app.id,
            DockItem::Files(own) | DockItem::Grid(own) | DockItem::Folder(own) | DockItem::Downloads(own) | DockItem::Bin(own) => &own.id,
            DockItem::Separator { id } => id,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontApp {
    pub app_id: Option<String>,
    pub name: String,
    pub icon: Option<String>,
    pub window_id: Option<i64>,
    pub window_title: String,
    pub maximized: bool,
    pub fullscreen: bool,
    pub elevated: bool,
    pub windows: Vec<WindowInfo>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct BatteryStatus {
    pub present: bool,
    pub percent: u8,
    pub charging: bool,
    pub saver: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NetworkKind {
    #[default]
    None,
    Wifi,
    Ethernet,
    Cellular,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct NetworkStatus {
    pub kind: NetworkKind,
    pub name: String,
    /// 0 to 4.
    pub bars: u8,
    pub internet: bool,
    /// How many networks the computer is on: a VPN is one more. For the program itself; no page shows it.
    #[serde(skip)]
    pub networks: u32,
}

impl NetworkStatus {
    /// Whether the computer is on a network that it was not on `before`: the network came back, it is
    /// another one, it leads to the internet now, or one more was joined, as a VPN is. A server that did
    /// not answer may answer now. Losing one is not, nor is a change of the signal.
    pub fn came_after(&self, before: &NetworkStatus) -> bool {
        self.kind != NetworkKind::None
            && (self.kind != before.kind || self.name != before.name || (self.internet && !before.internet) || self.networks > before.networks)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct VolumeStatus {
    /// 0 to 1.
    pub level: f32,
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStatus {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
    pub can_previous: bool,
    pub can_next: bool,
}

/// Whether a radio of the computer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RadioState {
    On,
    Off,
    /// The computer itself holds it off, with a switch or a key on it. No program can change that.
    Blocked,
}

/// What an output of sound is, for the symbol beside its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputKind {
    Speakers,
    Headphones,
    /// A display or a television, at the end of its cable.
    Screen,
    #[default]
    Other,
}

/// Something that sound can come out of.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SoundOutput {
    /// How Windows tells it from the others. A page gives it back to choose it.
    pub id: String,
    /// What it is, in Windows' words: "Headphones".
    pub name: String,
    /// What it belongs to: "Realtek Audio". Empty when Windows does not say.
    pub device: String,
    pub kind: OutputKind,
    /// It is the one that is used.
    pub current: bool,
}

/// An app that has sound, and how loud it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AppSound {
    /// The app as the dock has it, which is the key of its picture too, or [`crate::sound::WINDOWS_OWN`].
    pub id: String,
    /// Empty for the sounds that Windows itself makes: the page has the words for them.
    pub name: String,
    /// 0 to 1, of the volume of the computer.
    pub level: f32,
    pub muted: bool,
    /// It is playing something now, muted or not.
    pub playing: bool,
}

/// Where sound can come out and which apps have some.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SoundDetails {
    pub outputs: Vec<SoundOutput>,
    pub apps: Vec<AppSound>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SystemStatus {
    pub battery: BatteryStatus,
    pub network: NetworkStatus,
    /// Whether the radios are on. None for one that the computer does not have.
    pub wifi: Option<RadioState>,
    pub bluetooth: Option<RadioState>,
    pub volume: VolumeStatus,
    /// What sound comes out of. None when there is nothing for it.
    pub output: Option<SoundOutput>,
    /// Only while a page asks for it.
    pub sound: Option<SoundDetails>,
    pub brightness: Option<f32>,
    pub media: Option<MediaStatus>,
    pub language: String,
    /// The display is kept on and the computer from going to sleep.
    pub awake: bool,
    /// How busy the processor and the memory are. None unless the Control Hub shows them (`Command::WatchLoad`).
    pub load: Option<Load>,
}

/// The glass behind the bar or the dock. `scheme`, `material` and `step` are the pane that its picture was cut for and that its tint goes
/// with ([`GlassStrip::pane`]); they travel together, so that a picture never stands with the tint of another.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct GlassStrip {
    pub rev: u32,
    pub image: Option<String>,
    pub scheme: Scheme,
    pub material: Material,
    pub step: GlassStep,
    pub solid: Option<String>,
}

impl GlassStrip {
    /// A strip with `image`, which is none for one that is drawn flat, cut for `pane`.
    pub fn new(rev: u32, image: Option<String>, pane: Pane) -> GlassStrip {
        GlassStrip { rev, image, scheme: pane.scheme, material: pane.material, step: pane.step, solid: None }
    }

    pub fn pane(&self) -> Pane {
        Pane { scheme: self.scheme, material: self.material, step: self.step }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Glass {
    /// Behind each menu bar: the one of the main display first, then as `ShellState::displays` has them.
    pub bars: Vec<GlassStrip>,
    pub dock: GlassStrip,
}

/// How this person's Windows writes dates and times (Settings, Time & language, Language & region).
/// This is the regional format, which is not the display language the web engine goes by.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Region {
    /// The regional format as a language tag such as "en-GB". Empty when it cannot be read; the
    /// interface then uses its own language.
    pub locale: String,
    /// First day of the week: 0 is Sunday, 6 is Saturday. Monday when Windows gives none.
    pub first_day: u8,
    /// Times are written with a 24-hour clock.
    pub hour24: bool,
}

impl Default for Region {
    fn default() -> Self {
        Self { locale: String::new(), first_day: 1, hour24: false }
    }
}

/// What is in force for the look of the surfaces: `accent`, `reduce_transparency` and `reduce_motion` are what the pages draw by, and are
/// worked out from what Windows says and what the person chose ([`Appearance::in_force`]). What Windows says stays beside them, so that
/// a page can show what `As in Windows` comes to just now. `theme` is the theme of Windows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Appearance {
    pub theme: Scheme,
    pub accent: String,
    pub reduce_transparency: bool,
    pub reduce_motion: bool,
    pub region: Region,
    /// The accent colour that Windows has.
    pub windows_accent: String,
    /// Whether Windows asks for fewer animations.
    pub windows_reduce_motion: bool,
    /// The colour of the wallpaper that the accent may be taken from; none for a picture without a clear hue, and until it is read.
    pub wallpaper_accent: Option<String>,
}

/// The accent before the first look has read Windows': the blue that `appearance.accent` starts at (the table has it beside the word), so that
/// what is in force before Windows has been asked is the colour a person who has changed nothing is to see.
const START_ACCENT: &str = "#2a6fe0";

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: Scheme::Dark,
            accent: START_ACCENT.into(),
            reduce_transparency: false,
            reduce_motion: false,
            region: Region::default(),
            windows_accent: START_ACCENT.into(),
            windows_reduce_motion: false,
            wallpaper_accent: None,
        }
    }
}

impl Appearance {
    /// What is in force, from `self`, which is what Windows says (as `appearance::read` gives it), and from what the person chose. The
    /// motion is fewer when either asks for it: the setting can only take animation away. The accent is the colour the person chose (the
    /// table has each of the eight beside its word), Windows' own, or the wallpaper's, which counts where the picture has a clear hue and
    /// is Windows' where it has none. What Windows says and what the wallpaper has stay beside it, whichever is in force.
    pub fn in_force(&self, chosen: &AppearanceSettings, wallpaper_accent: Option<String>) -> Appearance {
        let own = |word: Accent| {
            let word = serde_json::to_value(word).ok()?;
            crate::settings::table().get("appearance.accent")?.colours.get(word.as_str()?).cloned()
        };
        let accent = match chosen.accent {
            Accent::Windows => None,
            Accent::Wallpaper => wallpaper_accent.clone(),
            word => own(word),
        };
        Appearance {
            accent: accent.unwrap_or_else(|| self.accent.clone()),
            reduce_motion: self.reduce_motion || chosen.motion == Motion::Fewer,
            windows_accent: self.accent.clone(),
            windows_reduce_motion: self.reduce_motion,
            wallpaper_accent,
            ..self.clone()
        }
    }
}

/// Whether the last write of the settings file failed. The interface shows an alert while it is
/// true, and it goes away with the next write that works.
///
/// It travels as part of the program's `Info` as `info.saveFailed`. `Info` has no `rename_all`,
/// so a plain `save_failed` field would reach the interface under that name and the alert would
/// never show; the explicit rename here is what makes the name right. Put this in `Info` with
/// `#[serde(flatten)]`, or give its own field the same `#[serde(rename = "saveFailed")]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct SaveStatus {
    #[serde(rename = "saveFailed")]
    pub save_failed: bool,
}

// Settings ------------------------------------------------------------------------------------
//
// Every struct has defaults and tolerates missing fields, so a settings file written by an older
// version still loads. Every setting that is one of a few words is an enum, so that a word that is not one is refused when a
// change asks for it and left out when a file holds it. The words, ranges and defaults are written once more, in
// `settings_table.json`, and tests hold the two equal.

/// The two kinds of glass: clear and bent along its edge, which is the usual one since the person chose it as the standard look, or
/// blurred, as it was before. A settings file from before the choice existed comes up as liquid too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Material {
    #[default]
    Liquid,
    Frosted,
}

/// How strong the glass is, from what lets the most through to none at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GlassStep {
    Clear,
    Thin,
    #[default]
    Standard,
    Dense,
    Solid,
}

/// The strength of the glass of the menu bar or of the dock: as everything else has it, or a step of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StripGlass {
    #[default]
    Same,
    Clear,
    Thin,
    Standard,
    Dense,
    Solid,
}

impl StripGlass {
    /// The step this strip is cut at, when `same` means the step `rest` that every other surface has.
    pub fn step(self, rest: GlassStep) -> GlassStep {
        match self {
            StripGlass::Same => rest,
            StripGlass::Clear => GlassStep::Clear,
            StripGlass::Thin => GlassStep::Thin,
            StripGlass::Standard => GlassStep::Standard,
            StripGlass::Dense => GlassStep::Dense,
            StripGlass::Solid => GlassStep::Solid,
        }
    }
}

/// How a piece of glass is: the text it carries (`Scheme::Dark` is light text on dark glass), its kind and its strength. What opens keeps
/// the pane it was opened with and has every later cut of its picture made for that one, so that a picture and the tint that goes with it
/// always travel together. It is written flat into every message that carries it: `scheme`, `material` and `step` side by side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Pane {
    pub scheme: Scheme,
    pub material: Material,
    pub step: GlassStep,
}

/// What the glass of each kind of surface is to be, from the settings and from what Windows says: the bars, the dock, and everything
/// else that opens. Worked out in one place, so that no surface reads the theme of Windows by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Panes {
    /// The theme of Windows.
    pub theme: Scheme,
    /// The text colour the person chose, as the scheme that goes with it; none for `auto`, which follows the theme and, for the two
    /// strips, the picture under them.
    pub text: Option<Scheme>,
    pub material: Material,
    pub bar: GlassStep,
    pub dock: GlassStep,
    pub rest: GlassStep,
}

impl Panes {
    /// `transparent` says whether Windows has its transparency effects on: with them off every surface is solid, as it always was.
    pub fn of(settings: &Settings, theme: Scheme, transparent: bool) -> Panes {
        let chosen = &settings.appearance;
        let step = |own: StripGlass| if transparent { own.step(chosen.glass) } else { GlassStep::Solid };
        Panes {
            theme,
            text: chosen.text.scheme(),
            material: chosen.material,
            bar: step(settings.bar.glass),
            dock: step(settings.dock.glass),
            rest: if transparent { chosen.glass } else { GlassStep::Solid },
        }
    }

    /// The pane of everything that opens apart from the bar and the dock: a panel, a menu, the previews, Quick Preview, Search.
    pub fn rest(&self) -> Pane {
        Pane { scheme: self.text.unwrap_or(self.theme), material: self.material, step: self.rest }
    }

    /// The pane of a menu bar, whose text is the one the picture under it says (`judged`) unless the person chose.
    pub fn bar(&self, judged: Scheme) -> Pane {
        Pane { scheme: self.text.unwrap_or(judged), material: self.material, step: self.bar }
    }

    /// The pane of the dock, as the bar's is.
    pub fn dock(&self, judged: Scheme) -> Pane {
        Pane { scheme: self.text.unwrap_or(judged), material: self.material, step: self.dock }
    }

    /// Whether nothing is cut from the wallpaper: all three kinds of surface are solid.
    pub fn all_solid(&self) -> bool {
        [self.bar, self.dock, self.rest].iter().all(|step| *step == GlassStep::Solid)
    }
}

/// The colour of the text on glass, not of the glass: `light` is light text, which sits on dark glass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextColour {
    #[default]
    Auto,
    Light,
    Dark,
}

impl TextColour {
    /// The scheme of the glass that this text goes on: light text on dark glass. None for `auto`.
    pub fn scheme(self) -> Option<Scheme> {
        match self {
            TextColour::Auto => None,
            TextColour::Light => Some(Scheme::Dark),
            TextColour::Dark => Some(Scheme::Light),
        }
    }
}

/// The accent colour: one of WowOS's own eight, the one Windows has, or one taken from the wallpaper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Blue,
    Teal,
    Green,
    Amber,
    Red,
    Pink,
    Violet,
    Graphite,
    Windows,
    Wallpaper,
}

/// Animation: as Windows has it, or fewer. It can only take animation away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    #[default]
    Windows,
    Fewer,
}

/// How the pictures of apps are drawn: every one on a tile of one shape and size (`tiles.rs`), or exactly as Windows gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppIcons {
    #[default]
    Shape,
    Plain,
}

/// How WowOS's own surfaces look, apart from the places that have a choice of their own (`bar.glass`, `dock.glass`). Not to be
/// mistaken for [`Appearance`], which is what is in force: this is what the person chose.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppearanceSettings {
    pub material: Material,
    pub glass: GlassStep,
    pub accent: Accent,
    pub text: TextColour,
    pub app_icons: AppIcons,
    pub motion: Motion,
}

/// The words of `hub.modules` and `hub.switches`: what sanitizing leaves in them, in the order they are usually shown in.
pub const HUB_MODULES: [&str; 7] = ["connections", "switches", "display", "sound", "playing", "readings", "battery"];
pub const HUB_SWITCHES: [&str; 7] = ["dark", "awake", "lock", "desktop", "nightLight", "quiet", "hotspot"];

/// How the Control Hub is laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HubLook {
    #[default]
    Tiles,
    List,
    Board,
    Rings,
}

/// Where Today is shown: as a panel of its own, or as a tab of the Control Hub.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HubToday {
    #[default]
    Apart,
    Tab,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HubSettings {
    pub look: HubLook,
    /// Which parts the hub shows, in the person's order. Words of [`HUB_MODULES`], each once; may be empty.
    pub modules: Vec<String>,
    /// Which quick switches it has, in the person's order. Words of [`HUB_SWITCHES`], each once; may be empty.
    pub switches: Vec<String>,
    pub today: HubToday,
}

impl Default for HubSettings {
    fn default() -> Self {
        let own = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
        Self {
            look: HubLook::Tiles,
            modules: own(&["connections", "switches", "display", "sound", "playing", "battery"]),
            switches: own(&["dark", "awake"]),
            today: HubToday::Apart,
        }
    }
}

/// Where the desktop picture comes from: Windows' own, which WowOS leaves alone, or one that WowOS draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperSource {
    #[default]
    Windows,
    Drawn,
    /// Pictures of a folder that the person chose. Which folder is not a setting: it is kept on this computer and no page is told where.
    Folder,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperDesign {
    #[default]
    Haze,
    Ridges,
    Silk,
    Paper,
    Ribbons,
    Night,
    Shallows,
    Sands,
    /// One of those that are offered, taken afresh each time.
    Any,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperPalette {
    #[default]
    Blue,
    Green,
    Rose,
    Violet,
    Graphite,
    Sand,
}

/// Whether a drawn picture is light or dark: as the theme of Windows is, or always one of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperScheme {
    #[default]
    Theme,
    Light,
    Dark,
}

/// Whether the picture is changed by itself: never, or a new one at the time the person's `every` says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperChange {
    #[default]
    Never,
    Day,
}

/// With several displays: the same picture on all of them, or one of its own on each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperDisplays {
    #[default]
    Same,
    Own,
}

/// How often a folder's pictures change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WallpaperEvery {
    HalfHour,
    Hour,
    #[default]
    Day,
}

/// How a picture of a folder is laid on a display of another shape: it fills the display and is cut, or it is shown whole.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperFit {
    #[default]
    Fill,
    Fit,
}

/// The lowest and highest seed of a drawn picture, which is the number that makes one picture and not another.
pub const SEEDS: std::ops::RangeInclusive<u32> = 1..=1_000_000;

/// The turn of the colours of a drawn picture, in degrees, in steps of [`HUE_STEP`].
pub const HUES: std::ops::RangeInclusive<i32> = -180..=180;
pub const HUE_STEP: i32 = 10;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WallpaperSettings {
    pub source: WallpaperSource,
    pub design: WallpaperDesign,
    pub palette: WallpaperPalette,
    pub scheme: WallpaperScheme,
    pub seed: u32,
    /// Degrees by which the colours of a drawn picture are turned.
    pub hue: i32,
    /// For a folder of pictures and for drawn ones alike: a new picture by itself, and how often.
    pub change: WallpaperChange,
    pub displays: WallpaperDisplays,
    pub every: WallpaperEvery,
    pub shuffle: bool,
    pub fit: WallpaperFit,
}

impl Default for WallpaperSettings {
    fn default() -> Self {
        Self {
            source: WallpaperSource::Windows,
            design: WallpaperDesign::Haze,
            palette: WallpaperPalette::Blue,
            scheme: WallpaperScheme::Theme,
            seed: *SEEDS.start(),
            hue: 0,
            change: WallpaperChange::Never,
            displays: WallpaperDisplays::Same,
            every: WallpaperEvery::Day,
            shuffle: true,
            fit: WallpaperFit::Fill,
        }
    }
}

/// Which displays have a menu bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarDisplays {
    #[default]
    All,
    Main,
}

/// The words of `bar.items`: what sanitizing leaves in it, in the order they are usually shown in. The clock is not among them: it always stays.
pub const BAR_ITEMS: [&str; 8] = ["awake", "playing", "language", "battery", "network", "volume", "search", "hub"];

/// The shape of the menu bar: one strip, or two pieces inside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarLook {
    #[default]
    Full,
    Rounded,
}

/// How much the clock says of the date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClockForm {
    #[default]
    Short,
    Day,
    Weekday,
    Numbers,
    Long,
}

/// The mark at the left end of the bar. `arch` is the one it always had.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarLogo {
    #[default]
    Arch,
    Bay,
    Lantern,
    Tide,
    Compass,
    Knot,
}

/// What a click on the mark opens. A click with the right button always opens the menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LogoOpens {
    #[default]
    Menu,
    Search,
    Apps,
    AllWindows,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BarSettings {
    /// CSS pixels.
    pub height: u32,
    /// Matters only while there is more than one display.
    pub displays: BarDisplays,
    pub standard_menus: bool,
    pub clock_seconds: bool,
    pub clock_date: bool,
    /// The clock's 24-hour face: `None` follows the regional format of Windows (`appearance.region.hour24`),
    /// which is what a computer that has never been told otherwise does. `Some(false)` and `Some(true)` are the
    /// person's own choice, and a settings file written before there were three states keeps its `false` as
    /// that choice. Written as `null` while it follows Windows.
    pub clock_24h: Option<bool>,
    /// The strength of the glass behind the bar.
    pub glass: StripGlass,
    pub look: BarLook,
    /// Which items stand at the right, in the person's order. Words of [`BAR_ITEMS`], each once; may be empty. The clock is not one of them.
    pub items: Vec<String>,
    pub battery_percent: bool,
    /// Space between the items, CSS pixels.
    pub spacing: u32,
    pub clock_form: ClockForm,
    /// The clock on two lines: the time above the date.
    pub clock_stacked: bool,
    pub logo: BarLogo,
    pub logo_opens: LogoOpens,
}

impl Default for BarSettings {
    fn default() -> Self {
        Self {
            height: 28,
            displays: BarDisplays::All,
            standard_menus: true,
            clock_seconds: false,
            clock_date: true,
            clock_24h: None,
            glass: StripGlass::Same,
            look: BarLook::Full,
            items: BAR_ITEMS.iter().filter(|word| **word != "playing").map(|word| (*word).to_owned()).collect(),
            battery_percent: true,
            spacing: 14,
            clock_form: ClockForm::Short,
            clock_stacked: false,
            logo: BarLogo::Arch,
            logo_opens: LogoOpens::Menu,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockPosition {
    #[default]
    Bottom,
    Left,
    Right,
}

impl DockPosition {
    /// At the side of the display, with the icons one below the other.
    pub fn is_upright(self) -> bool {
        self != DockPosition::Bottom
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockAutoHide {
    #[default]
    Never,
    Covered,
    Always,
}

/// Which display has the dock: the main one, or the one where the pointer was last pushed against the
/// bottom edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockDisplay {
    #[default]
    Main,
    Pointer,
}

/// What stands behind the icons of the dock: a shelf that floats, one that reaches the edge of the display, or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockShelf {
    #[default]
    Free,
    Edge,
    #[serde(rename = "none")]
    Bare,
}

/// The mark under an icon whose app is running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockMark {
    #[default]
    Dot,
    Dash,
    /// One dot for each window.
    Windows,
}

/// The colour of that mark: the one that suits the glass, or the accent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MarkColour {
    #[default]
    Auto,
    Accent,
}

/// Where one of the dock's own items stands: among the apps at the start, after them at the end, or not at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemPlace {
    #[default]
    Start,
    End,
    Off,
}

/// Where each of the dock's own items stands. Any folders that the person keeps stand at the end, before Downloads, and have no place to choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DockItemsSettings {
    pub files: ItemPlace,
    pub grid: ItemPlace,
    pub downloads: ItemPlace,
    pub bin: ItemPlace,
    /// The tile with the date.
    pub today: ItemPlace,
}

impl Default for DockItemsSettings {
    fn default() -> Self {
        Self { files: ItemPlace::Start, grid: ItemPlace::Start, downloads: ItemPlace::End, bin: ItemPlace::End, today: ItemPlace::Off }
    }
}

/// What a click on the icon of an app with several windows does: bring the next one forward, or let the person choose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SeveralWindows {
    #[default]
    Next,
    Choose,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MiddleClick {
    #[default]
    None,
    /// Opens a new window of the app.
    Window,
    Close,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DockSettings {
    /// Icon size at rest, CSS pixels.
    pub size: u32,
    /// Matters only while there is more than one display.
    pub display: DockDisplay,
    pub magnify: bool,
    pub magnify_scale: f64,
    pub position: DockPosition,
    pub auto_hide: DockAutoHide,
    pub minimize_on_click: bool,
    pub show_running_dots: bool,
    /// The windows of an app are shown when the pointer rests on its icon.
    pub previews: bool,
    /// A click on Downloads shows its newest files at the icon, and does not open the folder.
    pub newest_files: bool,
    /// App ids, in dock order.
    pub pins: Vec<String>,
    /// The strength of the glass behind the dock.
    pub glass: StripGlass,
    pub shelf: DockShelf,
    /// The space between the shelf and the edge of the display, CSS pixels; with the shelf at the edge there is none.
    pub edge_gap: u32,
    /// How round the shelf is, in percent of its thickness.
    pub roundness: u32,
    /// The space between the icons, as a multiple of the usual one.
    pub spacing: f64,
    /// How many icons to each side of the pointer are lifted, in icons.
    pub magnify_reach: f64,
    pub mark: DockMark,
    #[serde(rename = "markColor")]
    pub mark_colour: MarkColour,
    pub items: DockItemsSettings,
    pub several_windows: SeveralWindows,
    pub middle_click: MiddleClick,
    /// Milliseconds the pointer must stay at the edge before a hidden dock comes out.
    pub show_delay: u32,
    /// Milliseconds the pointer must be away before a dock that hides goes.
    pub hide_delay: u32,
}

impl Default for DockSettings {
    fn default() -> Self {
        Self {
            size: 48,
            display: DockDisplay::Main,
            magnify: true,
            magnify_scale: 1.7,
            position: DockPosition::Bottom,
            auto_hide: DockAutoHide::Never,
            minimize_on_click: true,
            show_running_dots: true,
            previews: true,
            newest_files: true,
            pins: Vec::new(),
            glass: StripGlass::Same,
            shelf: DockShelf::Free,
            edge_gap: 6,
            roundness: 32,
            spacing: 1.0,
            magnify_reach: 2.6,
            mark: DockMark::Dot,
            mark_colour: MarkColour::Auto,
            items: DockItemsSettings::default(),
            several_windows: SeveralWindows::Next,
            middle_click: MiddleClick::None,
            show_delay: 0,
            hide_delay: 700,
        }
    }
}

/// The list of results, or the list with a preview of the one chosen beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchLook {
    #[default]
    List,
    Preview,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchSize {
    Small,
    #[default]
    Usual,
    Large,
}

/// Where Search opens: under the bar, high on the display, or in the middle of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchPlace {
    Bar,
    #[default]
    High,
    Middle,
}

/// Whether Search offers what it has been used for often before it is asked anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchStart {
    #[default]
    Nothing,
    Often,
}

/// The longest address of a web search that a setting may hold, in characters.
pub const MOST_WEB_ADDRESS: usize = 500;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchSettings {
    pub win_key: bool,
    pub shortcut: String,
    /// Where "search the web" goes.
    pub web_engine: WebEngine,
    /// Search looks for files and folders by name in the places Windows indexes. Off keeps file
    /// names out of Search altogether.
    pub files: bool,
    pub look: SearchLook,
    pub size: SearchSize,
    pub place: SearchPlace,
    /// Rows of results in view.
    pub rows: u32,
    /// Which kinds of result Search offers: the open windows, pages of Windows' own settings, actions, sums and units, the web.
    pub windows: bool,
    pub pages: bool,
    pub actions: bool,
    pub answers: bool,
    pub web: bool,
    /// The address of the person's own engine, where `webEngine` is `own`: empty, or one that `web_address::fits`. Never taken from a file.
    pub web_address: String,
    /// Search remembers what is opened from it, to put it higher next time. Off until the person switches it on.
    pub learn: bool,
    pub start: SearchStart,
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            win_key: true,
            shortcut: "Alt+Space".into(),
            web_engine: WebEngine::default(),
            files: true,
            look: SearchLook::List,
            size: SearchSize::Usual,
            place: SearchPlace::High,
            rows: 10,
            windows: true,
            pages: true,
            actions: true,
            answers: true,
            web: true,
            web_address: String::new(),
            learn: false,
            start: SearchStart::Nothing,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WebEngine {
    #[default]
    Bing,
    Google,
    DuckDuckGo,
    Brave,
    Ecosia,
    Startpage,
    /// The one whose address `web_address` holds. Without a good address Bing is used, and the page says so.
    Own,
}

/// How big the App Grid's icons are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GridSize {
    Small,
    #[default]
    Usual,
    Large,
    Largest,
}

/// The App Grid over the whole display, or as a window in the middle of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GridFrame {
    #[default]
    Screen,
    Window,
}

/// What lies behind the apps: the blurred wallpaper, or a plain colour, for which no picture is cut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GridBackground {
    #[default]
    Wallpaper,
    Plain,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GridDarkness {
    Less,
    #[default]
    Usual,
    More,
}

/// Which page the App Grid opens at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GridPage {
    #[default]
    First,
    Last,
}

/// How the App Grid looks. Not to be mistaken for [`Settings::grid`], which is the arrangement of its apps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppGridSettings {
    pub frame: GridFrame,
    pub size: GridSize,
    /// 0 for as many as fit, else 4 to 10.
    pub columns: u32,
    /// 0 for as many as fit, else 2 to 7.
    pub rows: u32,
    /// Whether each icon carries its name.
    pub names: bool,
    pub background: GridBackground,
    pub darkness: GridDarkness,
    /// Whether the dock stays in view while the App Grid is open.
    pub dock: bool,
    pub page: GridPage,
}

impl Default for AppGridSettings {
    fn default() -> Self {
        Self {
            frame: GridFrame::Screen,
            size: GridSize::Usual,
            columns: 0,
            rows: 0,
            names: true,
            background: GridBackground::Wallpaper,
            darkness: GridDarkness::Usual,
            dock: true,
            page: GridPage::First,
        }
    }
}

/// The view of all open windows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OverviewSettings {
    /// Opens it, from anywhere. Empty for none.
    pub shortcut: String,
    /// Opens it with only the windows of the app in front.
    pub app_shortcut: String,
    /// Alt+Tab opens WowOS's own App Switcher, which shows apps, and not Windows' list of windows. Off to begin with: a key that is
    /// used a hundred times a day is not changed for somebody who has not asked.
    pub app_switcher: bool,
}

impl Default for OverviewSettings {
    fn default() -> Self {
        Self { shortcut: "Win+Ctrl+Up".into(), app_shortcut: "Win+Ctrl+Down".into(), app_switcher: false }
    }
}

/// What a corner of a display does when the pointer is pushed into it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CornerAction {
    #[default]
    None,
    AllWindows,
    /// The windows of the app in front.
    AppWindows,
    Desktop,
    Apps,
    Search,
    Lock,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CornerSettings {
    pub top_left: CornerAction,
    pub top_right: CornerAction,
    pub bottom_left: CornerAction,
    pub bottom_right: CornerAction,
}

impl CornerSettings {
    /// Whether any corner does something.
    pub fn any(&self) -> bool {
        *self != CornerSettings::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GeneralSettings {
    pub start_at_login: bool,
    /// Whether a plain start hides the taskbar. On until the person switches it off in Settings. The logo menu only shows the taskbar for now
    /// (`desk::Desk::for_now`) and changes nothing by that; its line that hides the taskbar switches this on where it was off.
    pub hide_taskbar: bool,
    /// For a program started with `--beside`: WowOS stands in the taskbar's place from every such start on. It is written only when the person
    /// has pressed Keep after the trial (`desk::Trial`), never by a page.
    pub in_place: bool,
    /// Space in File Explorer shows what is in the selected file.
    pub quick_preview: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self { start_at_login: false, hide_taskbar: true, in_place: false, quick_preview: true }
    }
}

/// A place in the App Grid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum GridItem {
    /// An app, by its id.
    App(String),
    Folder { name: String, apps: Vec<String> },
}

/// A folder that the person keeps in the dock.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptFolder {
    pub path: String,
    /// What Windows shows for it, which is not always the last part of the path.
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: AppearanceSettings,
    pub bar: BarSettings,
    pub dock: DockSettings,
    pub search: SearchSettings,
    pub overview: OverviewSettings,
    pub corners: CornerSettings,
    pub general: GeneralSettings,
    pub hub: HubSettings,
    pub wallpaper: WallpaperSettings,
    #[serde(rename = "appGrid")]
    pub app_grid: AppGridSettings,
    /// How the person has arranged the App Grid: its apps and folders in their order, or nothing while the apps are by name. An app that
    /// is not installed at the moment keeps its place. This can be long and only the App Grid wants it, so it is not among what every
    /// page is told of the settings, and has a place of its own in the file.
    #[serde(skip)]
    pub grid: Vec<GridItem>,
    /// The folders that the person keeps in the dock, in their order. The pages are told of each with the dock, by its name, and never where
    /// it is; so these too have a place of their own in the file.
    #[serde(skip)]
    pub folders: Vec<KeptFolder>,
    /// The apps that the person has hidden from the App Grid, by id. Search still finds them. Changed by `grid_hide`, which no setting can do,
    /// and with a place of its own in the file for the same reason as `grid`.
    #[serde(skip)]
    pub grid_hidden: Vec<String>,
    /// What the last reset changed, so that it can be taken back, also after a restart. Not among what the pages are told of the
    /// settings (`get_info` says what can be taken back); it has a place of its own in the file.
    #[serde(skip)]
    pub undo: Option<Journal>,
}

/// Everything of [`Settings`] that is not among what the pages are told of it and that has a place of its own in the file, beside
/// `settings`. A change of any setting must leave these as they were, and a file must read and write them; one list does both.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Beside {
    pub grid: Vec<GridItem>,
    pub folders: Vec<KeptFolder>,
    pub grid_hidden: Vec<String>,
    pub undo: Option<Journal>,
}

impl Settings {
    /// A copy of what stands beside the settings.
    ///
    /// Every field of `Settings` is named here and in [`Settings::set_beside`] and [`Settings::take_beside`], and none is left to `..`. A
    /// field with `#[serde(skip)]` that is added to the struct does not compile until it has been put here, so that it cannot be forgotten
    /// and lost with the next change of any setting; a field that is one of the settings goes in with `_`.
    pub fn beside(&self) -> Beside {
        let Settings {
            appearance: _,
            bar: _,
            dock: _,
            search: _,
            overview: _,
            corners: _,
            general: _,
            hub: _,
            wallpaper: _,
            app_grid: _,
            grid,
            folders,
            grid_hidden,
            undo,
        } = self;
        Beside { grid: grid.clone(), folders: folders.clone(), grid_hidden: grid_hidden.clone(), undo: undo.clone() }
    }

    /// Puts back what stands beside the settings.
    pub fn set_beside(&mut self, beside: Beside) {
        let Settings {
            appearance: _,
            bar: _,
            dock: _,
            search: _,
            overview: _,
            corners: _,
            general: _,
            hub: _,
            wallpaper: _,
            app_grid: _,
            grid,
            folders,
            grid_hidden,
            undo,
        } = self;
        (*grid, *folders, *grid_hidden, *undo) = (beside.grid, beside.folders, beside.grid_hidden, beside.undo);
    }

    /// Takes what stands beside the settings out, leaving none of it.
    pub fn take_beside(&mut self) -> Beside {
        let Settings {
            appearance: _,
            bar: _,
            dock: _,
            search: _,
            overview: _,
            corners: _,
            general: _,
            hub: _,
            wallpaper: _,
            app_grid: _,
            grid,
            folders,
            grid_hidden,
            undo,
        } = self;
        Beside {
            grid: std::mem::take(grid),
            folders: std::mem::take(folders),
            grid_hidden: std::mem::take(grid_hidden),
            undo: undo.take(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ShellState {
    /// The main one first.
    pub displays: Vec<DisplayInfo>,
    pub front: FrontApp,
    pub dock: Vec<DockItem>,
    /// The dock has slid out of view, as one set to hide itself does.
    #[serde(rename = "dockHidden")]
    pub dock_hidden: bool,
    /// The edge of the display that the dock's window is at now. It changes a moment after the setting does, when the
    /// dock has slid out of view.
    #[serde(rename = "dockEdge")]
    pub dock_edge: DockPosition,
    pub status: SystemStatus,
    pub glass: Glass,
    pub appearance: Appearance,
    pub settings: Settings,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_items_carry_their_kind() {
        let app = DockItem::App(DockApp { id: "a".into(), name: "A".into(), icon: "a".into(), ..Default::default() });
        let v = serde_json::to_value(&app).unwrap();
        assert_eq!(v["kind"], "app");
        assert_eq!(v["id"], "a");
        assert_eq!(v["windows"], serde_json::json!([]));

        let sep = serde_json::to_value(DockItem::Separator { id: "s".into() }).unwrap();
        assert_eq!(sep, serde_json::json!({ "kind": "separator", "id": "s" }));

        let bin = DockItem::Bin(DockSpecial { id: "bin".into(), name: "Bin".into(), icon: "bin".into(), full: Some(true) });
        assert_eq!(serde_json::to_value(&bin).unwrap()["full"], true);
    }

    #[test]
    fn a_network_came_when_the_computer_is_on_one_it_was_not_on_and_not_when_it_lost_one() {
        let on = |kind, name: &str, internet, networks| NetworkStatus { kind, name: name.into(), bars: 3, internet, networks };
        let none = NetworkStatus::default();
        let home = on(NetworkKind::Wifi, "Home", true, 1);
        assert!(home.came_after(&none), "the first one, or back after a gap");
        assert!(on(NetworkKind::Ethernet, "Home", true, 1).came_after(&home), "a cable was plugged in");
        assert!(on(NetworkKind::Wifi, "Office", true, 1).came_after(&home));
        assert!(home.came_after(&on(NetworkKind::Wifi, "Home", false, 1)), "it leads somewhere now");
        assert!(on(NetworkKind::Wifi, "Home", true, 2).came_after(&home), "a VPN was joined");
        // The same, weaker; the internet gone; the VPN left; no network at all.
        assert!(!home.came_after(&home));
        assert!(!NetworkStatus { bars: 1, ..home.clone() }.came_after(&home));
        assert!(!on(NetworkKind::Wifi, "Home", false, 1).came_after(&home));
        assert!(!home.came_after(&on(NetworkKind::Wifi, "Home", true, 2)));
        assert!(!none.came_after(&home) && !none.came_after(&none));
        // The count is the program's own business and no page is sent it.
        assert!(serde_json::to_value(&home).unwrap().get("networks").is_none());
    }

    #[test]
    fn field_names_match_the_interface() {
        let v = serde_json::to_value(ShellState::default()).unwrap();
        assert!(v["front"].get("appId").is_some());
        assert!(v["front"].get("windowTitle").is_some());
        assert!(v["settings"]["bar"].get("standardMenus").is_some());
        // Three states: the key is always there, and `null` is "follow Windows".
        assert_eq!(v["settings"]["bar"]["clock24h"], serde_json::Value::Null);
        assert_eq!(v["settings"]["search"]["files"], true);
        assert!(v["settings"]["dock"].get("magnifyScale").is_some());
        assert!(v["settings"]["dock"].get("minimizeOnClick").is_some());
        assert!(v["settings"]["search"].get("winKey").is_some());
        assert_eq!(v["settings"]["search"]["webEngine"], "bing");
        assert_eq!(serde_json::to_value(WebEngine::DuckDuckGo).unwrap(), "duckduckgo");
        assert_eq!(v["settings"]["overview"], serde_json::json!({ "shortcut": "Win+Ctrl+Up", "appShortcut": "Win+Ctrl+Down", "appSwitcher": false }));
        assert_eq!(v["settings"]["corners"], serde_json::json!({ "topLeft": "none", "topRight": "none", "bottomLeft": "none", "bottomRight": "none" }));
        use CornerAction::*;
        let actions = serde_json::to_value([AllWindows, AppWindows, Desktop, Apps, Search, Lock]).unwrap();
        assert_eq!(actions, serde_json::json!(["allWindows", "appWindows", "desktop", "apps", "search", "lock"]));
        assert_eq!(v["settings"]["general"], serde_json::json!({ "startAtLogin": false, "hideTaskbar": true, "inPlace": false, "quickPreview": true }));
        assert!(v["appearance"].get("reduceTransparency").is_some());
        assert_eq!(v["appearance"]["region"], serde_json::json!({ "locale": "", "firstDay": 1, "hour24": false }));
        assert_eq!(v["glass"]["dock"]["scheme"], "dark");
        // The pane that a picture was cut for travels with it, flat, and so does what Windows says beside what is in force.
        assert_eq!(
            v["glass"]["dock"],
            serde_json::json!({ "rev": 0, "image": null, "scheme": "dark", "material": "liquid", "step": "standard", "solid": null })
        );
        assert_eq!(v["appearance"]["windowsAccent"], v["appearance"]["accent"]);
        assert_eq!(v["appearance"]["windowsReduceMotion"], false);
        assert_eq!(v["appearance"]["wallpaperAccent"], serde_json::Value::Null);
        // The readings of the processor are there and null until the hub asks for them.
        assert_eq!(v["status"]["load"], serde_json::Value::Null);
        assert_eq!(v["glass"]["bars"], serde_json::json!([]));
        assert_eq!(v["displays"], serde_json::json!([]));
        assert_eq!(v["status"]["network"]["kind"], "none");
        assert_eq!(v["settings"]["dock"]["autoHide"], "never");
    }

    #[test]
    fn the_settings_of_the_first_round_reach_the_interface_under_the_agreed_names_with_the_usual_values() {
        let v = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(
            v["appearance"],
            serde_json::json!({ "material": "liquid", "glass": "standard", "accent": "blue", "text": "auto", "appIcons": "shape", "motion": "windows" })
        );
        assert_eq!(v["bar"]["glass"], "same");
        assert_eq!(v["dock"]["glass"], "same");
        assert_eq!(
            v["hub"],
            serde_json::json!({
                "look": "tiles",
                "modules": ["connections", "switches", "display", "sound", "playing", "battery"],
                "switches": ["dark", "awake"],
                "today": "apart"
            })
        );
        assert_eq!(
            v["wallpaper"],
            serde_json::json!({
                "source": "windows", "design": "haze", "palette": "blue", "scheme": "theme", "seed": 1,
                "hue": 0, "change": "never", "displays": "same", "every": "day", "shuffle": true, "fit": "fill"
            })
        );
        // What stands beside the settings in the file is not among them.
        for beside in ["grid", "folders", "undo", "gridHidden", "grid_hidden"] {
            assert!(v.get(beside).is_none(), "{beside}");
        }
        // The words that are more than one, as the interface writes them.
        let words = |value: serde_json::Value| value.as_str().unwrap().to_owned();
        assert_eq!(words(serde_json::to_value(Accent::Graphite).unwrap()), "graphite");
        assert_eq!(words(serde_json::to_value(WallpaperScheme::Theme).unwrap()), "theme");
        assert_eq!(words(serde_json::to_value(TextColour::Dark).unwrap()), "dark");
        assert_eq!(words(serde_json::to_value(Motion::Fewer).unwrap()), "fewer");
        assert_eq!(words(serde_json::to_value(AppIcons::Plain).unwrap()), "plain");
        assert_eq!(words(serde_json::to_value(Material::Liquid).unwrap()), "liquid");
    }

    #[test]
    fn a_pane_is_written_flat_with_the_scheme_the_material_and_the_step_side_by_side() {
        let pane = Pane { scheme: Scheme::Light, material: Material::Frosted, step: GlassStep::Dense };
        assert_eq!(serde_json::to_value(pane).unwrap(), serde_json::json!({ "scheme": "light", "material": "frosted", "step": "dense" }));
        // Without anything said, the first look of the program: light text on liquid glass of the usual strength.
        assert_eq!(Pane::default(), Pane { scheme: Scheme::Dark, material: Material::Liquid, step: GlassStep::Standard });
        // A message that carries a pane puts it into its own fields, which is how every message that carried `scheme` has it now.
        #[derive(Serialize)]
        struct Message {
            id: u32,
            #[serde(flatten)]
            pane: Pane,
        }
        assert_eq!(
            serde_json::to_value(Message { id: 7, pane }).unwrap(),
            serde_json::json!({ "id": 7, "scheme": "light", "material": "frosted", "step": "dense" })
        );
        let strip = GlassStrip { scheme: Scheme::Light, material: Material::Frosted, step: GlassStep::Dense, ..GlassStrip::default() };
        assert_eq!(strip.pane(), pane);
    }

    #[test]
    fn text_names_the_text_and_not_the_glass_so_light_text_is_the_dark_scheme() {
        assert_eq!(TextColour::Auto.scheme(), None);
        assert_eq!(TextColour::Light.scheme(), Some(Scheme::Dark));
        assert_eq!(TextColour::Dark.scheme(), Some(Scheme::Light));
    }

    #[test]
    fn the_pane_of_what_opens_follows_windows_unless_the_person_chose_the_text() {
        let mut settings = Settings::default();
        let rest = |settings: &Settings, theme, transparent| Panes::of(settings, theme, transparent).rest();
        assert_eq!(rest(&settings, Scheme::Light, true), Pane { scheme: Scheme::Light, material: Material::Liquid, step: GlassStep::Standard });
        assert_eq!(rest(&settings, Scheme::Dark, true).scheme, Scheme::Dark);
        settings.appearance.text = TextColour::Light;
        assert_eq!(rest(&settings, Scheme::Light, true).scheme, Scheme::Dark, "light text sits on dark glass, whatever Windows has");
        settings.appearance.text = TextColour::Dark;
        assert_eq!(rest(&settings, Scheme::Dark, true).scheme, Scheme::Light);
        settings.appearance.material = Material::Frosted;
        settings.appearance.glass = GlassStep::Dense;
        assert_eq!(rest(&settings, Scheme::Dark, true), Pane { scheme: Scheme::Light, material: Material::Frosted, step: GlassStep::Dense });
    }

    #[test]
    fn the_pane_of_a_strip_has_a_step_of_its_own_and_a_text_that_the_picture_under_it_judges() {
        let mut settings = Settings::default();
        settings.appearance.glass = GlassStep::Thin;
        settings.bar.glass = StripGlass::Dense;
        let panes = Panes::of(&settings, Scheme::Dark, true);
        assert_eq!(panes.bar(Scheme::Light), Pane { scheme: Scheme::Light, material: Material::Liquid, step: GlassStep::Dense });
        // `same` is the step of everything else.
        assert_eq!(panes.dock(Scheme::Dark), Pane { scheme: Scheme::Dark, material: Material::Liquid, step: GlassStep::Thin });
        assert_eq!(panes.rest().step, GlassStep::Thin);
        // A text the person chose is the text of the strips too, whatever the picture says.
        settings.appearance.text = TextColour::Dark;
        let chosen = Panes::of(&settings, Scheme::Dark, true);
        assert_eq!((chosen.bar(Scheme::Dark).scheme, chosen.dock(Scheme::Dark).scheme), (Scheme::Light, Scheme::Light));
    }

    #[test]
    fn with_windows_transparency_off_every_surface_is_solid_whatever_the_settings_say() {
        let mut settings = Settings::default();
        settings.appearance.glass = GlassStep::Clear;
        settings.bar.glass = StripGlass::Thin;
        settings.dock.glass = StripGlass::Clear;
        let panes = Panes::of(&settings, Scheme::Dark, false);
        assert!(panes.all_solid());
        assert_eq!((panes.bar(Scheme::Dark).step, panes.dock(Scheme::Dark).step, panes.rest().step), (GlassStep::Solid, GlassStep::Solid, GlassStep::Solid));
        assert!(!Panes::of(&settings, Scheme::Dark, true).all_solid());
    }

    #[test]
    fn the_wallpaper_is_read_while_any_one_of_the_three_kinds_of_surface_is_not_solid() {
        let mut settings = Settings::default();
        settings.appearance.glass = GlassStep::Solid;
        assert!(Panes::of(&settings, Scheme::Dark, true).all_solid());
        settings.bar.glass = StripGlass::Standard;
        let panes = Panes::of(&settings, Scheme::Dark, true);
        assert!(!panes.all_solid());
        assert_eq!((panes.bar, panes.dock, panes.rest), (GlassStep::Standard, GlassStep::Solid, GlassStep::Solid));
    }

    #[test]
    fn the_accent_before_windows_has_been_asked_is_the_blue_of_the_table() {
        let blue = crate::settings::table().get("appearance.accent").and_then(|entry| entry.colours.get("blue")).cloned();
        let start = Appearance::default();
        assert_eq!(blue.as_deref(), Some("#2a6fe0"), "the contract says this blue");
        assert_eq!((Some(start.accent.clone()), start.windows_accent), (blue.clone(), blue.unwrap_or_default()));
    }

    #[test]
    fn what_is_in_force_is_fewer_motion_when_windows_or_the_person_says_so() {
        let windows = Appearance { accent: "#112233".into(), ..Appearance::default() };
        let mut chosen = AppearanceSettings::default();
        let calm = windows.in_force(&chosen, None);
        assert!(!calm.reduce_motion && !calm.windows_reduce_motion);
        chosen.motion = Motion::Fewer;
        let asked = windows.in_force(&chosen, Some("#445566".into()));
        assert!(asked.reduce_motion, "the setting takes animation away");
        assert!(!asked.windows_reduce_motion, "and what Windows says is not changed by it");
        assert_eq!(asked.wallpaper_accent.as_deref(), Some("#445566"));
        // Windows asking is enough, whatever the setting is.
        let tired = Appearance { reduce_motion: true, ..windows };
        chosen.motion = Motion::Windows;
        let both = tired.in_force(&chosen, None);
        assert!(both.reduce_motion && both.windows_reduce_motion);
        // The rest is what Windows says.
        assert_eq!((both.theme, both.reduce_transparency), (tired.theme, tired.reduce_transparency));
    }

    #[test]
    fn the_accent_in_force_is_the_colour_chosen_windows_own_or_the_wallpapers_with_windows_where_it_has_none() {
        let windows = Appearance { accent: "#112233".into(), ..Appearance::default() };
        let table = crate::settings::table().get("appearance.accent").expect("the accent is in the table");
        let in_force = |accent: Accent, wallpaper: Option<&str>| {
            windows.in_force(&AppearanceSettings { accent, ..AppearanceSettings::default() }, wallpaper.map(str::to_owned))
        };
        // Each of the eight is the colour that stands beside its word in the table, and nothing that Windows or the wallpaper say moves it.
        let words = [
            (Accent::Blue, "blue"),
            (Accent::Teal, "teal"),
            (Accent::Green, "green"),
            (Accent::Amber, "amber"),
            (Accent::Red, "red"),
            (Accent::Pink, "pink"),
            (Accent::Violet, "violet"),
            (Accent::Graphite, "graphite"),
        ];
        for (accent, word) in words {
            assert_eq!(in_force(accent, Some("#abcdef")).accent, table.colours[word], "{word}");
            assert_eq!(in_force(accent, None).accent, table.colours[word], "{word}");
        }
        assert_eq!(table.colours.len(), words.len(), "all eight are covered");
        // Windows' own is what Windows says. The wallpaper's is its colour, and where it has none Windows' counts.
        assert_eq!(in_force(Accent::Windows, Some("#abcdef")).accent, "#112233");
        assert_eq!(in_force(Accent::Wallpaper, Some("#abcdef")).accent, "#abcdef");
        assert_eq!(in_force(Accent::Wallpaper, None).accent, "#112233");
        // What Windows says and what the wallpaper has are there whichever is in force: the pages show them as two discs.
        for accent in [Accent::Blue, Accent::Windows, Accent::Wallpaper] {
            let shown = in_force(accent, Some("#abcdef"));
            assert_eq!((shown.windows_accent.as_str(), shown.wallpaper_accent.as_deref()), ("#112233", Some("#abcdef")));
        }
        // A person who has changed nothing sees the blue of the table, whatever colour Windows has.
        assert_eq!(windows.in_force(&AppearanceSettings::default(), None).accent, "#2a6fe0");
    }

    #[test]
    fn a_strip_has_the_step_of_everything_else_unless_it_has_one_of_its_own() {
        use GlassStep::*;
        assert_eq!(StripGlass::Same.step(Dense), Dense);
        assert_eq!(StripGlass::Same.step(Solid), Solid);
        for (own, step) in [
            (StripGlass::Clear, Clear),
            (StripGlass::Thin, Thin),
            (StripGlass::Standard, Standard),
            (StripGlass::Dense, Dense),
            (StripGlass::Solid, Solid),
        ] {
            assert_eq!(own.step(Thin), step);
            assert_eq!(serde_json::to_value(own).unwrap(), serde_json::to_value(step).unwrap(), "the words of a strip are the words of a step");
        }
        assert_eq!(GlassStep::default(), Standard);
    }

    #[test]
    fn a_file_from_before_the_first_round_has_the_usual_looks() {
        let old: Settings = serde_json::from_str(r#"{ "dock": { "size": 64, "pins": ["a"] }, "bar": { "height": 30 } }"#).unwrap();
        assert_eq!((old.appearance.clone(), old.hub.clone(), old.wallpaper.clone()), Default::default());
        assert_eq!((old.bar.glass, old.dock.glass), (StripGlass::Same, StripGlass::Same));
        assert_eq!(old.dock.pins, ["a"]);
        // A word that is not one is not taken for another, in any of them.
        for bad in [
            r#"{ "appearance": { "material": "matte" } }"#,
            r#"{ "appearance": { "accent": "Blue" } }"#,
            r#"{ "bar": { "glass": "frosted" } }"#,
            r#"{ "hub": { "look": "grid" } }"#,
            r#"{ "wallpaper": { "design": "silk2" } }"#,
            r#"{ "wallpaper": { "seed": -1 } }"#,
        ] {
            assert!(serde_json::from_str::<Settings>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn which_displays_have_the_bar_and_the_dock_is_written_in_words() {
        let v = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!((v["bar"]["displays"].as_str(), v["dock"]["display"].as_str()), (Some("all"), Some("main")));
        // A file from before there was a choice, and one with the other of each.
        let old: Settings = serde_json::from_str(r#"{ "bar": { "height": 30 }, "dock": {} }"#).unwrap();
        assert_eq!((old.bar.displays, old.dock.display), (BarDisplays::All, DockDisplay::Main));
        let new: Settings = serde_json::from_str(r#"{ "bar": { "displays": "main" }, "dock": { "display": "pointer" } }"#).unwrap();
        assert_eq!((new.bar.displays, new.dock.display), (BarDisplays::Main, DockDisplay::Pointer));
        assert!(serde_json::from_str::<Settings>(r#"{ "dock": { "display": "all" } }"#).is_err());
    }

    #[test]
    fn the_regional_format_reaches_the_interface_under_the_agreed_names() {
        let appearance = Appearance { region: Region { locale: "en-GB".into(), first_day: 1, hour24: true }, ..Appearance::default() };
        let v = serde_json::to_value(&appearance).unwrap();
        assert_eq!(v["region"], serde_json::json!({ "locale": "en-GB", "firstDay": 1, "hour24": true }));
        // The whole state, the way the interface receives it: `appearance.region.firstDay`.
        let state = ShellState { appearance, ..Default::default() };
        let v = serde_json::to_value(&state).unwrap();
        assert_eq!(v["appearance"]["region"]["locale"], "en-GB");
        assert_eq!(v["appearance"]["region"]["firstDay"], 1);
        assert_eq!(v["appearance"]["region"]["hour24"], true);
        // Nothing else of the appearance moved.
        assert_eq!(v["appearance"]["theme"], "dark");
        assert!(v["appearance"].get("reduceMotion").is_some());
    }

    #[test]
    fn a_region_that_changes_is_a_different_appearance() {
        // The state patch goes out only when the appearance differs, so each field of the region must count.
        let base = Appearance::default();
        for changed in [
            Region { locale: "de-DE".into(), ..Region::default() },
            Region { first_day: 0, ..Region::default() },
            Region { hour24: true, ..Region::default() },
        ] {
            assert_ne!(base, Appearance { region: changed, ..Appearance::default() });
        }
        assert_eq!(base, Appearance::default());
    }

    #[test]
    fn a_failed_save_reaches_the_interface_as_info_save_failed() {
        assert_eq!(serde_json::to_value(SaveStatus { save_failed: true }).unwrap(), serde_json::json!({ "saveFailed": true }));
        assert_eq!(serde_json::to_value(SaveStatus::default()).unwrap(), serde_json::json!({ "saveFailed": false }));
        // Flattened into a struct with no `rename_all`, as `Info` in the program is.
        #[derive(Serialize)]
        struct Info {
            version: &'static str,
            #[serde(flatten)]
            save: SaveStatus,
        }
        let v = serde_json::to_value(Info { version: "1", save: SaveStatus { save_failed: true } }).unwrap();
        assert_eq!(v, serde_json::json!({ "version": "1", "saveFailed": true }));
        // And what goes wrong without the rename, so nobody removes it: the plain field keeps its Rust name.
        #[derive(Serialize)]
        struct Plain {
            save_failed: bool,
        }
        assert!(serde_json::to_value(Plain { save_failed: true }).unwrap().get("saveFailed").is_none());
    }

    #[test]
    fn old_settings_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{ "dock": { "size": 64 }, "unknown": 1 }"#).unwrap();
        assert_eq!(s.dock.size, 64);
        assert!(s.dock.magnify);
        assert_eq!(s.bar.height, 28);
    }

    #[test]
    fn the_clock_has_three_states_and_an_old_false_stays_a_choice() {
        let clock = |text: &str| serde_json::from_str::<Settings>(text).unwrap().bar.clock_24h;
        assert_eq!(clock(r#"{ "bar": {} }"#), None, "absent follows Windows");
        assert_eq!(clock(r#"{}"#), None);
        assert_eq!(clock(r#"{ "bar": { "clock24h": null } }"#), None);
        assert_eq!(clock(r#"{ "bar": { "clock24h": true } }"#), Some(true));
        assert_eq!(clock(r#"{ "bar": { "clock24h": false } }"#), Some(false), "a file with false is an explicit choice");
        assert!(serde_json::from_str::<Settings>(r#"{ "bar": { "clock24h": "yes" } }"#).is_err());
        // And out again, in the same three forms.
        for (state, written) in [(None, serde_json::Value::Null), (Some(true), true.into()), (Some(false), false.into())] {
            let mut settings = Settings::default();
            settings.bar.clock_24h = state;
            assert_eq!(serde_json::to_value(&settings).unwrap()["bar"]["clock24h"], written);
        }
    }

    #[test]
    fn finding_files_is_on_unless_the_file_says_otherwise() {
        let files = |text: &str| serde_json::from_str::<Settings>(text).unwrap().search.files;
        assert!(Settings::default().search.files);
        assert!(files(r#"{}"#));
        assert!(files(r#"{ "search": { "shortcut": "Alt+Space" } }"#), "a file from before the setting existed");
        assert!(files(r#"{ "search": { "files": true } }"#));
        assert!(!files(r#"{ "search": { "files": false } }"#));
    }
}
