// The contract between the core (Rust) and the interface. Field names match the JSON the core
// sends, so a change here needs the same change in `crates/wowos-shell/src/model.rs`.

/** A rectangle. The unit depends on where it is used and is stated there. */
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type Scheme = 'dark' | 'light';
/** The two kinds of glass: blurred, or clear and bent along its edge. */
export type Material = 'frosted' | 'liquid';
/** How strong the glass is, from what lets the most through to none at all. */
export type GlassStep = 'clear' | 'thin' | 'standard' | 'dense' | 'solid';
/** How a piece of glass is: the text it carries, its kind and its strength. What is open keeps the one it was opened with. */
export interface Pane {
  scheme: Scheme;
  material: Material;
  step: GlassStep;
}

export interface DisplayInfo {
  /** Stable across restarts and display changes. */
  id: string;
  primary: boolean;
  /** Device pixels per CSS pixel: 1, 1.25, 1.5 and so on. A page's own is `devicePixelRatio`: this is for telling displays apart. */
  scale: number;
  /** Whole display, in physical pixels on the virtual screen. */
  bounds: Rect;
  /** The part not reserved by bars, same units. */
  work: Rect;
}

export interface WindowInfo {
  id: number;
  title: string;
  minimized: boolean;
  focused: boolean;
}

export interface DockApp {
  kind: 'app';
  /** App identity: an AppUserModelID or a normalised executable path. */
  id: string;
  name: string;
  /** Key for `bridge.iconUrl`. */
  icon: string;
  pinned: boolean;
  running: boolean;
  /** The app is asking for attention (its taskbar button would be flashing). */
  attention: boolean;
  /** Launch requested, no window yet. */
  launching: boolean;
  /** The app runs elevated, so it cannot be controlled from here. */
  elevated: boolean;
  windows: WindowInfo[];
}

/**
 * `folder` is one that the person keeps in the dock. There can be several, and where they are is not said. `today` is the tile of the date, which
 * the page makes (`lib/dock/items.ts`) and the core never sends.
 */
export type DockSpecialKind = 'files' | 'grid' | 'folder' | 'downloads' | 'bin' | 'today';

export interface DockSpecial {
  kind: DockSpecialKind;
  id: string;
  name: string;
  icon: string;
  /** For the bin: whether it holds anything. */
  full?: boolean;
}

export interface DockSeparator {
  kind: 'separator';
  id: string;
}

export type DockItem = DockApp | DockSpecial | DockSeparator;

export interface FrontApp {
  appId: string | null;
  name: string;
  icon: string | null;
  windowId: number | null;
  windowTitle: string;
  maximized: boolean;
  fullscreen: boolean;
  elevated: boolean;
  /** Other windows of the same app, for the app menu. */
  windows: WindowInfo[];
}

export interface BatteryStatus {
  present: boolean;
  /** 0 to 100. */
  percent: number;
  charging: boolean;
  saver: boolean;
}

export interface NetworkStatus {
  kind: 'none' | 'wifi' | 'ethernet' | 'cellular';
  name: string;
  /** Signal strength, 0 to 4. Meaningful for wifi and cellular. */
  bars: number;
  internet: boolean;
}

export interface VolumeStatus {
  /** 0 to 1. */
  level: number;
  muted: boolean;
}

/** Whether a radio is on. `blocked`: a switch on the computer, or its firmware, holds it off, and no program can change that. */
export type RadioState = 'on' | 'off' | 'blocked';

/** What sound comes out of, as far as it matters for a symbol. */
export type OutputKind = 'speakers' | 'headphones' | 'screen' | 'other';

export interface SoundOutput {
  id: string;
  /** Such as "Speakers". */
  name: string;
  /** What it is a part of, such as "USB Audio". Two outputs can have the same name. */
  device: string;
  kind: OutputKind;
  /** Sound comes out of this one. */
  current: boolean;
}

/** How loud an app is. */
export interface AppSound {
  /** Also the key of its picture for `bridge.iconUrl`. `windows` for the sounds of Windows itself, which have none. */
  id: string;
  /** Empty for the sounds of Windows itself. */
  name: string;
  /** 0 to 1, as a part of the volume of the computer. */
  level: number;
  muted: boolean;
  /** It is making a sound now. */
  playing: boolean;
}

export interface SoundDetails {
  outputs: SoundOutput[];
  apps: AppSound[];
}

/** What the system reports as playing right now, from whichever app is playing it. */
export interface MediaStatus {
  title: string;
  artist: string;
  /** Name of the app that is playing. */
  app: string;
  playing: boolean;
  canPrevious: boolean;
  canNext: boolean;
}

export interface SystemStatus {
  battery: BatteryStatus;
  network: NetworkStatus;
  /** Null when the computer has no such radio. */
  wifi: RadioState | null;
  bluetooth: RadioState | null;
  volume: VolumeStatus;
  /** What sound comes out of. Null when there is nothing. */
  output: SoundOutput | null;
  /** Every output and every app that has sound. Null unless the Control Hub shows them (`watch_sound`). */
  sound: SoundDetails | null;
  /** Screen brightness, 0 to 1, or null when the display does not allow changing it. */
  brightness: number | null;
  /** Null when nothing is playing. */
  media: MediaStatus | null;
  /** Short input language tag such as "ENG". Empty when there is only one. */
  language: string;
  /** Keep Awake is on: the display stays on, and the computer does not go to sleep by itself. */
  awake: boolean;
  /** How hard the computer works. Null unless the Control Hub shows it (`watch_load`), and while the core has not read it yet. */
  load: StatusLoad | null;
}

/** The computer's load. The core reads it once a tick while the Control Hub is open and never otherwise. */
export interface StatusLoad {
  /** Percent of the processor in use, 0 to 100. Null until two readings make a difference, and when Windows does not say. */
  processor: number | null;
  /** Percent of memory in use, 0 to 100. */
  memory: number;
  /** Memory in use and the memory the computer has, in gigabytes, to one decimal. */
  used: number;
  total: number;
}

/**
 * What a glass surface should draw behind its content. Its pane (`scheme`, `material`, `step`) is the bar's or the dock's own: their step
 * can differ from the rest (`bar.glass`, `dock.glass`), and their text follows the picture under them unless `appearance.text` says.
 */
export interface GlassStrip extends Pane {
  /** Changes whenever the image does, so the interface can swap without flicker. */
  rev: number;
  /** Blurred wallpaper for the window's whole area, or null when there is none. */
  image: string | null;
  /** When set, draw this colour and no image: a maximised window under the bar, or transparency off. */
  solid: string | null;
}

/** How this person's Windows writes dates and times (Settings, Time & language, Language & region). */
export interface Region {
  /** Regional format as a language tag such as "en-GB". Empty when the core could not read it. */
  locale: string;
  /** First day of the week: 0 = Sunday to 6 = Saturday. */
  firstDay: number;
  /** Times are written with a 24-hour clock. */
  hour24: boolean;
}

/** What is in force of how WowOS looks: Windows' own values joined with what the person chose (`Settings.appearance`). */
export interface Appearance {
  theme: Scheme;
  /** CSS colour in force. The person's choice of an accent changes it only once the accent of the wallpaper is read; until then it is Windows'. */
  accent: string;
  /** Windows says so, or the person turned transparency off with Windows' own setting. */
  reduceTransparency: boolean;
  /** Windows says so, or the person chose fewer animations (`appearance.motion`). The pages and the core read this one. */
  reduceMotion: boolean;
  /** Windows' own accent colour, CSS, whatever the person chose. */
  windowsAccent: string;
  /** What Windows says of animation alone, whatever the person chose. */
  windowsReduceMotion: boolean;
  /** The accent taken from the wallpaper, CSS, or null while there is none (not read yet, or no picture to take it from). */
  wallpaperAccent: string | null;
  /** Absent in a core that does not send it yet: the pages then use the browser's own language (see `lib/locale.ts`). */
  region?: Region;
}

/** Where "search the web" goes. `own` is the address that the person typed (`search.webAddress`). */
export type WebEngine = 'bing' | 'google' | 'duckduckgo' | 'brave' | 'ecosia' | 'startpage' | 'own';
/** The edge of the display that the dock is on. */
export type DockPosition = 'bottom' | 'left' | 'right';
export type DockAutoHide = 'never' | 'covered' | 'always';
/** Which displays have a menu bar. */
export type BarDisplays = 'all' | 'main';
/** Where the dock is: always on the main display, or on whichever it was last called to with the pointer. */
export type DockDisplay = 'main' | 'pointer';
export type Corner = 'topLeft' | 'topRight' | 'bottomLeft' | 'bottomRight';
/** What a corner of a display does when the pointer is pushed into it. `appWindows`: the windows of the app in front. */
export type CornerAction = 'none' | 'allWindows' | 'appWindows' | 'desktop' | 'apps' | 'search' | 'lock';

// What the person chose, of how WowOS looks. Not to be mistaken for `Appearance`, which is what is in force: Windows' own values
// joined with these. Every one of these is one of a few words, and the words stand in `crates/wowos-shell/src/settings_table.json`.

/** The accent colour: one of WowOS's own eight, the one Windows has, or one taken from the wallpaper. */
export type Accent = 'blue' | 'teal' | 'green' | 'amber' | 'red' | 'pink' | 'violet' | 'graphite' | 'windows' | 'wallpaper';
/** The colour of the TEXT on glass, not of the glass: `light` is light text, which sits on dark glass. */
export type TextColour = 'auto' | 'light' | 'dark';
/** How the pictures of apps are drawn: every one on a tile of one shape, or exactly as Windows gives it. */
export type AppIcons = 'shape' | 'plain';
/** Animation as Windows has it, or fewer. It can only take animation away. */
export type Motion = 'windows' | 'fewer';
/** The strength of the glass behind the menu bar or the dock: as everything else has it, or a step of its own. */
export type StripGlass = 'same' | GlassStep;
export type HubLook = 'tiles' | 'list' | 'board' | 'rings';
/** The parts the Control Hub may show; the setting holds the ones it shows, each once, in the person's order. */
export type HubModule = 'connections' | 'switches' | 'display' | 'sound' | 'playing' | 'readings' | 'battery';
/** The quick switches the Control Hub may have; the last three only open a page of Windows. */
export type HubSwitch = 'dark' | 'awake' | 'lock' | 'desktop' | 'nightLight' | 'quiet' | 'hotspot';
/** Where the desktop picture comes from: Windows' own, which WowOS leaves alone, or one that WowOS draws. */
export type WallpaperSource = 'windows' | 'drawn' | 'folder';
export type WallpaperDesign = 'haze' | 'ridges' | 'silk' | 'paper' | 'ribbons' | 'night' | 'shallows' | 'sands' | 'any';
export type WallpaperPalette = 'blue' | 'green' | 'rose' | 'violet' | 'graphite' | 'sand';
/** Whether a drawn picture is light or dark: as the theme of Windows is, or always one of them. */
export type WallpaperScheme = 'theme' | 'light' | 'dark';
/** Whether the picture changes by itself: never, or on a schedule (`wallpaper.every`). */
export type WallpaperChange = 'never' | 'day';
/** Whether every display has the same picture, or each one its own. */
export type WallpaperDisplays = 'same' | 'own';
/** How often a picture changes, when it does. */
export type WallpaperEvery = 'halfHour' | 'hour' | 'day';
/** A picture of a folder is made to fill the display, or to be seen whole. */
export type WallpaperFit = 'fill' | 'fit';

// The choices that came with 0.3.0. Each one is one of a few words, and the words stand in `settings_table.json`.

/** The menu bar runs the whole width, or is a rounded strip with space around it. */
export type BarLook = 'full' | 'rounded';
/** The items that may stand at the right of the bar; the setting holds the ones it shows, each once, in the person's order. */
export type BarItem = 'awake' | 'playing' | 'language' | 'battery' | 'network' | 'volume' | 'search' | 'hub';
/** How much of the day the clock tells. */
export type ClockForm = 'short' | 'day' | 'weekday' | 'numbers' | 'long';
/** The mark at the left end of the bar: one of WowOS's own six. */
export type BarLogo = 'arch' | 'bay' | 'lantern' | 'tide' | 'compass' | 'knot';
/** What the mark opens. `apps` is the App Grid; `allWindows` the view of all windows. */
export type LogoOpens = 'menu' | 'search' | 'apps' | 'allWindows';
/** The dock's shelf: a floating one, one at the edge, or none (the icons alone). */
export type DockShelf = 'free' | 'edge' | 'none';
/** What marks a running app. */
export type DockMark = 'dot' | 'dash' | 'windows';
export type MarkColour = 'auto' | 'accent';
/** Where one of the dock's own items stands: before the apps, after them, or not at all. */
export type ItemPlace = 'start' | 'end' | 'off';
/** What a click on an app with several windows does. */
export type SeveralWindows = 'next' | 'choose';
/** What a click with the middle button on an icon does. */
export type MiddleClick = 'none' | 'window' | 'close';
export type SearchLook = 'list' | 'preview';
export type SearchSize = 'small' | 'usual' | 'large';
export type SearchPlace = 'bar' | 'high' | 'middle';
/** What Search shows before anything is typed. */
export type SearchStart = 'nothing' | 'often';
export type HubToday = 'apart' | 'tab';
export type GridFrame = 'screen' | 'window';
export type GridSize = 'small' | 'usual' | 'large' | 'largest';
export type GridBackground = 'wallpaper' | 'plain';
export type GridDarkness = 'less' | 'usual' | 'more';
/** Which page of the App Grid is shown when it opens. */
export type GridPage = 'first' | 'last';

export interface Settings {
  appearance: {
    /** The kind of glass, for every surface. */
    material: Material;
    /** How strong it is, for every surface that has no step of its own. */
    glass: GlassStep;
    accent: Accent;
    text: TextColour;
    appIcons: AppIcons;
    motion: Motion;
  };
  bar: {
    /** CSS pixels. */
    height: number;
    standardMenus: boolean;
    clockSeconds: boolean;
    clockDate: boolean;
    /**
     * Three states: `true` and `false` are the person's own choice; absent or `null` means "do as
     * Windows does" (`appearance.region.hour24`), which is what a person who never touched it has.
     * Read it with `hour24Of` in `lib/locale.ts`.
     */
    clock24h?: boolean | null;
    displays: BarDisplays;
    glass: StripGlass;
    look: BarLook;
    /** The items at the right, in the person's order: known words, each once; may be empty. The clock is not one of them. */
    items: BarItem[];
    /** The battery's number is shown beside its picture. */
    batteryPercent: boolean;
    /** Space between the items, CSS pixels. */
    spacing: number;
    clockForm: ClockForm;
    /** The clock on two lines: the time above the date. */
    clockStacked: boolean;
    logo: BarLogo;
    logoOpens: LogoOpens;
  };
  dock: {
    /** Icon size at rest, CSS pixels. */
    size: number;
    magnify: boolean;
    /** Largest icon as a multiple of the resting size, 1 to 2.2. */
    magnifyScale: number;
    position: DockPosition;
    autoHide: DockAutoHide;
    minimizeOnClick: boolean;
    showRunningDots: boolean;
    /** The windows of an app are shown when the pointer rests on its icon. */
    previews: boolean;
    /** A click on Downloads shows its newest files. When false, it opens the folder. */
    newestFiles: boolean;
    display: DockDisplay;
    pins: string[];
    glass: StripGlass;
    shelf: DockShelf;
    /** Space between the shelf and the edge of the display, CSS pixels. With the shelf at the edge there is none. */
    edgeGap: number;
    /** How round the shelf is, in percent of its thickness, 0 to 50. */
    roundness: number;
    /** Space between the icons as a multiple of the usual one, 0 to 3 in steps of a quarter. */
    spacing: number;
    /** How many icons to each side of the pointer are lifted, 1 to 5 in steps of a tenth. */
    magnifyReach: number;
    mark: DockMark;
    markColor: MarkColour;
    /** Where the dock's own items stand. */
    items: Record<'files' | 'grid' | 'downloads' | 'bin' | 'today', ItemPlace>;
    severalWindows: SeveralWindows;
    middleClick: MiddleClick;
    /** Milliseconds the pointer must stay at the edge before a hidden dock comes out, 0 to 1500. */
    showDelay: number;
    /** Milliseconds the pointer must be away before a dock that hides goes, 100 to 5000. */
    hideDelay: number;
  };
  search: {
    winKey: boolean;
    shortcut: string;
    /** Where "search the web" goes. */
    webEngine: WebEngine;
    /** Search also looks for files and folders by name, in the places Windows indexes. */
    files: boolean;
    look: SearchLook;
    size: SearchSize;
    place: SearchPlace;
    /** Rows of results in view, 6 to 12. */
    rows: number;
    /** Which kinds of result Search offers: open windows, pages of Windows' settings, actions, sums and units, the web. */
    windows: boolean;
    pages: boolean;
    actions: boolean;
    answers: boolean;
    web: boolean;
    /**
     * The person's own engine, where `webEngine` is `own`: empty, or an address that `webAddressFits` accepts. Never taken from a settings
     * file, so it is not among what a file carries.
     */
    webAddress: string;
    /** Search remembers what is opened from it. Off until the person switches it on. */
    learn: boolean;
    start: SearchStart;
  };
  /** The view of all windows: what opens it from anywhere, and what opens it with only the windows of the app in front. Empty for none. */
  overview: { shortcut: string; appShortcut: string; appSwitcher: boolean };
  corners: Record<Corner, CornerAction>;
  general: {
    startAtLogin: boolean;
    /** A plain start hides the taskbar. */
    hideTaskbar: boolean;
    /** For a program started with `--beside`: WowOS stands in the taskbar's place from every start on. Only Keep, after the trial, switches it on. */
    inPlace: boolean;
    /** Space in File Explorer shows the selected file. */
    quickPreview: boolean;
  };
  hub: {
    look: HubLook;
    /** The parts it shows, in the person's order: known words, each once; may be empty. */
    modules: HubModule[];
    /** Its quick switches, in the person's order: known words, each once; may be empty. */
    switches: HubSwitch[];
    /** The day and the calendar are shown apart from the rest of the Hub, or as a tab of it. */
    today: HubToday;
  };
  wallpaper: {
    source: WallpaperSource;
    design: WallpaperDesign;
    palette: WallpaperPalette;
    scheme: WallpaperScheme;
    /** 1 to 1,000,000: the number that makes one drawn picture and not another. */
    seed: number;
    /** -180 to 180 in steps of 10: how far the colours of a drawn picture are turned round. */
    hue: number;
    change: WallpaperChange;
    displays: WallpaperDisplays;
    every: WallpaperEvery;
    /** A folder's pictures come in a random order, or by name. */
    shuffle: boolean;
    fit: WallpaperFit;
  };
  appGrid: {
    frame: GridFrame;
    size: GridSize;
    /** 0 for as many as fit, else 4 to 10. */
    columns: number;
    /** 0 for as many as fit, else 2 to 7. */
    rows: number;
    /** Each icon carries its name. */
    names: boolean;
    background: GridBackground;
    darkness: GridDarkness;
    /** The dock stays in view while the App Grid is open. */
    dock: boolean;
    page: GridPage;
  };
}

/** How the desktop stands as far as WowOS's own picture goes: nothing is being done, one is being drawn or set, the person's own picture
    stays though WowOS was to draw one, the last change was refused or failed, or this is Safe Mode and nothing is set. */
export type WallpaperState = 'idle' | 'drawing' | 'other' | 'refused' | 'safe';
/** What is wrong with the folder of pictures when Windows could not be given its slideshow: it is not there any more, or no picture in it is one Windows shows. */
export type WallpaperProblem = 'gone' | 'empty';
/** The size a copy of a picture is saved at: this display's, or one of the sizes of a screen of that name. */
export type WallpaperSaveSize = 'display' | '4k' | '5k' | '6k' | '8k';

/** A set of colours of a design: five for the light picture and five for the dark one, `#rrggbb`, for small discs. */
export interface WallpaperPaletteInfo {
  id: WallpaperPalette;
  light: string[];
  dark: string[];
}

/** A design that may be chosen, with its sets of colours. */
export interface WallpaperDesignInfo {
  id: WallpaperDesign;
  palettes: WallpaperPaletteInfo[];
}

/** A display, in the order that `paint://now/<number>` counts from 0 in, and whether the picture on it is WowOS's. */
export interface WallpaperDisplay {
  width: number;
  height: number;
  ours: boolean;
}

/** One of the pictures put on the desktop before, to go back to: the words and numbers that make it again. */
export interface WallpaperMade {
  design: WallpaperDesign;
  palette: WallpaperPalette;
  seed: number;
  /** -180 to 180. */
  hue: number;
}

/** A copy of a picture that is being written, `done` from 0 to 1. */
export interface WallpaperSaving {
  size: WallpaperSaveSize;
  done: number;
}

/**
 * Everything the Wallpaper page shows that the settings do not say, from `wallpaper_info` and, whole, on every `wallpaper://changed`.
 * A path is never in it: a folder is told by its name, a saved file by its name.
 */
export interface WallpaperInfo {
  designs: WallpaperDesignInfo[];
  displays: WallpaperDisplay[];
  state: WallpaperState;
  /** The name, and never the place, of the folder that the person chose pictures from. Null while none was chosen. */
  folder: string | null;
  /** Why the last change of the folder's pictures was refused, when it was because of the folder; null otherwise, and as soon as a change goes through. */
  problem: WallpaperProblem | null;
  /** There is a record of what was there before, so `restore_wallpaper` has something to put back. */
  canRestore: boolean;
  /** What was there before was Windows Spotlight. Stays true after the putting back, until WowOS puts up another picture. */
  spotlight: boolean;
  /** At most eight, the newest first. */
  last: WallpaperMade[];
  saving: WallpaperSaving | null;
  /** The name of the file that was saved last. */
  saved: string | null;
}

/** One line of `crates/wowos-shell/src/settings_table.json`, which the core and the pages are both held to. */
export interface SettingsTableEntry {
  /** The dotted path that a change names, as in `set_setting`: `dock.size`. */
  name: string;
  /** `clock` is a yes, a no, or nothing for `as Windows has it`; `pins` is the dock's list of apps; `text` is a short text of the person's own. */
  type: 'yes' | 'whole' | 'number' | 'word' | 'list' | 'chord' | 'pins' | 'clock' | 'text';
  default: unknown;
  /** The words of a `word`, and the ones a `list` is made of. */
  words?: string[];
  /** Of a `whole` or a `number`: its least and greatest value; of a `text`, `max` is its longest length in characters. */
  min?: number;
  max?: number;
  /** Of a `whole` or a `number`: it only takes values that are a multiple of this, from `min` (0 when it has none). Absent: any. */
  step?: number;
  /** Of a `whole`: 0 is allowed besides the range `min` to `max`, and means "as many as fit". */
  zero?: boolean;
  /** `false`: a reset leaves it alone. */
  reset?: boolean;
  /** `false`: a settings file neither carries it nor, loaded, changes it. */
  carry?: boolean;
  /** Of the accent only: the colour of each word that is one of WowOS's own. */
  colours?: Record<string, string>;
}

/** What `undo_settings` would put back: what made the change, and the names of the settings it would put back, in the order they were changed. */
export interface SettingsUndo {
  /** `reset`: a reset; `style`: a look tried and not kept (see `change_settings`); `file`: a settings file that was loaded. */
  what: 'reset' | 'style' | 'file';
  names: string[];
}

export interface ShellState {
  /** Every display, the main one first. */
  displays: DisplayInfo[];
  front: FrontApp;
  dock: DockItem[];
  status: SystemStatus;
  /** `bars` holds one strip for each menu bar, in the order of `displays`: see `lib/seat.ts`. */
  glass: { bars: GlassStrip[]; dock: GlassStrip };
  appearance: Appearance;
  settings: Settings;
  /** The dock has slid off the screen: it hides itself and the pointer is somewhere else, or it is on its way to another place. */
  dockHidden: boolean;
  /** The edge the dock's window is at now. It changes a moment after the setting does, when the dock has slid off the screen. */
  dockEdge: DockPosition;
}

/** Sent on the `shell://state` event: only the top-level parts that changed. */
export type StatePatch = Partial<ShellState>;

/**
 * Sent on the `icons://changed` event to every page: icon keys (as given to `bridge.iconUrl`)
 * whose pictures were left out before and can now be asked for again. Not replayed to a page that
 * was not there; such a page asks afresh.
 */
export interface IconsChanged {
  keys: string[];
}

// Menus ---------------------------------------------------------------------------------------

export interface MenuAction {
  type?: 'item';
  id: string;
  label: string;
  /** Shown right-aligned, for example "Ctrl+Q". */
  hint?: string;
  disabled?: boolean;
  checked?: boolean;
  /** With `checked`: one of a set where exactly one is checked, such as a window list. Read as a radio button, not a check box. */
  radio?: boolean;
  danger?: boolean;
  icon?: string;
}

export interface MenuSeparator {
  type: 'separator';
}

export interface MenuHeading {
  type: 'heading';
  label: string;
}

export type MenuEntry = MenuAction | MenuSeparator | MenuHeading;

export interface MenuModel {
  entries: MenuEntry[];
  /** Minimum width in CSS pixels. */
  minWidth?: number;
  /** Read by assistive tools as the menu's name. */
  label?: string;
}

/** Where a panel should appear, relative to the element that opened it. */
export interface Anchor {
  /** The opener's rectangle in its own window, CSS pixels. */
  rect: Rect;
  /** Which side of the opener the panel grows from. */
  side: 'below' | 'above' | 'left' | 'right';
  /** Which edges line up. The start is the left, and for a panel beside its opener the top. */
  align: 'start' | 'center' | 'end';
}

/** A file or a folder among the newest in Downloads. */
export interface NewestFile {
  name: string;
  folder: boolean;
  /** It would be started if it were opened, so it is shown in its folder. */
  runs: boolean;
  /** Key of the picture of its kind. */
  icon: string;
  /** Key of its own picture. Null when none can be asked for: a folder, or a file that is not on this computer. */
  picture: string | null;
}

/** What came last into a folder of the dock, the newest first. A file is named by `set` and its place in `files`. */
export interface NewestRequest {
  kind: 'newest';
  /** The name of the folder, as the dock has it. */
  name: string;
  set: number;
  /** How many there are in the folder, with those that are not in `files`. */
  all: number;
  files: NewestFile[];
}

/** The core makes the last one itself, when `open_newest` asks for it. */
export type PanelRequest =
  | { kind: 'menu'; menu: MenuModel }
  | { kind: 'hub'; page?: 'today' }
  | { kind: 'today' }
  | NewestRequest;

/**
 * Sent to the panel host on `panel://show`. The panel draws the request, measures it, and answers with `panel_ready`. Its pane (`scheme`,
 * `material`, `step`) is the one it was opened with: it keeps it whatever is changed while it is open.
 *
 * Closed, it is told `panel://leave` with its token and fades, and `panel://hide` when its window has gone. With fewer animations it hears the
 * second only.
 */
export interface PanelShow extends Pane {
  token: number;
  request: PanelRequest;
  /** Copied from the anchor, so the panel can grow from the right corner. */
  side: Anchor['side'];
  align: Anchor['align'];
  /** Height of the part of its display that a panel may use, CSS pixels. Null or absent when the core does not know. */
  room?: number | null;
  /** How high the panel can be without covering what opened it, CSS pixels. Null or absent when the core does not know. */
  clear?: number | null;
}

/** Returned by `panel_ready` once the core has placed and shown the panel window. */
export interface PanelPlacement {
  /** Blurred picture of what is behind the panel, or null to use a plain tint. */
  backdrop: string | null;
}

/** Sent to the opener on `panel://closed`. `value` is the picked menu id, or null if dismissed. */
export interface PanelClosed {
  token: number;
  value: string | null;
}

/**
 * Sent to the opener on `panel://page` when a person turns the Control Hub to its other page by a tab (`hub.today` is `tab`), after the page said so
 * with `panel_page`. The menu bar lights the button of the page that shows: its symbol for the controls, the clock for the day.
 */
export interface PanelPage {
  token: number;
  page: 'main' | 'today';
}

/**
 * Sent to Search, the App Grid and the view of all windows on `surface://show`: draw yourself, then answer `surface_ready`. Search has the
 * pane of the rest; the App Grid and the view of all windows are always dark and frosted, since they sit on a dimmed picture.
 *
 * Put away, Search and the App Grid are told `surface://leave` and fade, and all three `surface://hide` when the window has gone. With fewer
 * animations they hear the second only.
 */
export interface SurfaceShow extends Pane {
  /** Blurred picture of what is behind the surface's whole window, or null to use a plain tint. Null also for an App Grid with a plain background. */
  backdrop: string | null;
  /** What the view of all windows has to show. */
  overview?: OverviewShow;
  /** For the App Grid and for Search: the strip that the dock takes on its display, CSS pixels from the corner of the page. None when it is on another one. */
  dock?: Rect | null;
  /** For the App Grid: the id of the app that was first in view when it was put away last, or null (it is kept in memory and not told to anyone else). */
  at?: string | null;
  /** For Search: what it is used to open, the heaviest first, at most a hundred; empty while `search.learn` is off. A key is `app:<id>`, `item:<id>`,
      `setting:<uri>` or `action:<id>`. */
  used?: UsedEntry[];
}

/** One thing that Search is used to open, and how much (`surface://show`). */
export interface UsedEntry {
  what: string;
  weight: number;
}

/** One window in the view of all windows. */
export interface OverviewWindow {
  id: number;
  title: string;
  /** Its app, as the dock has it: the name, and the key of the icon. */
  name: string;
  icon: string;
  minimized: boolean;
  /** Where it is on the display, or about where a minimized one would come back to: CSS pixels from the corner of the page. */
  rect: Rect;
  /** Windows draws a picture of it. */
  picture: boolean;
}

/**
 * What the view of all windows has to show, on `surface://show` and, when that changes, on `overview://windows`. The page lays the
 * windows out and answers with `overview_places`.
 */
export interface OverviewShow {
  token: number;
  /** The name of the app when only its windows are shown. */
  app: string | null;
  /** Where the picture of the desktop is that is seen at first, if there is one. */
  desktop: Rect | null;
  /** The one in front first. */
  windows: OverviewWindow[];
}

/** One window in the previews over the dock. */
export interface PreviewWindow {
  id: number;
  title: string;
  minimized: boolean;
  /** Size of the window, CSS pixels. Both 0 when Windows has no picture of it. */
  width: number;
  height: number;
}

/** Sent to the previews on `previews://show`: draw these windows, then answer `previews_ready`. Their pane is the one they opened with. */
export interface PreviewsShow extends Pane {
  token: number;
  app: string;
  /** As the dock has them: the app's name, and the key of its icon. */
  name: string;
  icon: string;
  windows: PreviewWindow[];
  /** How many windows the app has besides these. */
  more: number;
  /** The room there is for them, CSS pixels. */
  room: { width: number; height: number };
}

/** An app on the App Switcher: its name and the key of its icon as the dock has them. */
export interface SwitcherItem {
  id: string;
  name: string;
  icon: string;
  /** One of its windows asks for attention. */
  attention: boolean;
  /** Every window of it is minimized. */
  minimized: boolean;
}

/**
 * Sent to the App Switcher on `switcher://show`: draw these apps with the choice on `selected`, then answer `switcher_ready`. Its pane is the one
 * it opened with.
 */
export interface SwitcherShow extends Pane {
  token: number;
  /** The one used last first: the app in front, then the one before it. */
  apps: SwitcherItem[];
  selected: number;
  /** The room there is for it, CSS pixels. */
  room: { width: number; height: number };
}

/** Where a page has left room for the picture of a window: CSS pixels from the corner of the page. */
export interface PreviewPlace {
  id: number;
  rect: Rect;
}

/** What a file is, for the way it is shown. `drawing`: a picture that moves or is made of lines, which the web engine draws itself. */
export type QuickKind = 'folder' | 'picture' | 'drawing' | 'video' | 'sound' | 'pdf' | 'text' | 'other';

/**
 * Sent to Quick Preview on `quick://show`: draw this file, then answer `quick_ready`. Its pane is the one it opened with.
 *
 * Put away, it is told `quick://leave` and fades, and `quick://hide` when its window has gone. With fewer animations it hears the second only.
 */
export interface QuickShow extends Pane {
  token: number;
  /** As File Explorer shows it, and how many are selected with it. */
  name: string;
  count: number;
  /** Key of the picture of its kind. */
  icon: string;
  kind: QuickKind;
  /** What Windows calls its kind. */
  typeName: string;
  /** Bytes, and seconds since 1 January 1970. */
  size: number | null;
  modified: number | null;
  /** How many things are in a folder. */
  items: number | null;
  /** What is in it is on this computer. */
  here: boolean;
  /** It asks for a password. */
  locked: boolean;
  /** What is in it is still being read, and is sent under another token. */
  reading: boolean;
  /** It can be opened from here, and the app that would open it, if that has a name. */
  opens: boolean;
  app: string | null;
  /** How large the picture in the file is, in its own pixels. */
  pixels: [number, number] | null;
  /** A picture that Windows made of it, CSS pixels. */
  picture: { url: string; width: number; height: number } | null;
  /** The address of a frame that shows the file itself, when everything about it is known, and whether that can be drawn larger than it
      says and stays sharp. */
  frame: string | null;
  grows: boolean;
  text: string | null;
  /** The text goes on after that. */
  more: boolean;
  /** The room there is for it, CSS pixels. */
  room: { width: number; height: number };
}

/** One installed app, from `list_apps`. Its id is also the key of its icon. */
export interface AppEntry {
  id: string;
  name: string;
  /** One of Windows' administrative tools: found by Search, left out of the App Grid. */
  tool?: boolean;
  /** The file manager: it has a place of its own in the dock, and can neither be put into it nor taken out. */
  fixed?: boolean;
  /** The person hid it from the App Grid (`grid_hide`). Only `app_grid` says so, and only of an app that is hidden; Search still finds it. */
  hidden?: boolean;
}

/** A place in the App Grid: the id of an app, or a folder with the ids of its apps. */
export type GridItem = string | { name: string; apps: string[] };

/** What the App Grid shows, from `app_grid`. */
export interface AppGridInfo {
  /** The installed apps, by name. */
  apps: AppEntry[];
  /** How the person has arranged them. Empty while they are by name. */
  items: GridItem[];
}

export type ShortcutState = 'on' | 'taken' | 'invalid' | 'off';

/** From `get_info`. */
export interface AppInfo {
  version: string;
  /** Touching nothing outside its own windows. */
  safe: boolean;
  /** `full`: a plain start, where WowOS takes the taskbar's place unless that is switched off. `beside`: the taskbar stays, unless the person keeps it away. */
  mode: 'safe' | 'beside' | 'full';
  /** `hidden`, `shown`, `for-now` (it is to be hidden, and the person wants to see it for now), or the reason the taskbar was left alone. */
  taskbar: 'hidden' | 'shown' | 'for-now' | 'no-taskbar' | 'not-at-bottom' | 'no-record' | 'no-guard' | 'unwatched' | 'auto-hide' | 'ghost';
  /**
   * The seconds that are left of the trial of the taskbar's absence, at the moment `get_info` was asked, or null when none runs. The page counts
   * down by itself from there and asks again when the core says `info://changed`, which it does when a trial begins, when one is turned down, and when
   * it ends. Absent in an older core.
   */
  trialLeft?: number | null;
  /** Whether the Search shortcut is ours; `taken` when another program holds it. */
  shortcut: ShortcutState;
  /** The same for the two that open the view of all windows. */
  overviewShortcut: ShortcutState;
  appShortcut: ShortcutState;
  winKey: boolean;
  /**
   * The last write of the settings file failed. The core keeps the change and tries again (after a few
   * seconds, then more slowly, and once more while WowOS closes); it is lost only if the folder still cannot
   * be written to at that last try. Absent in an older core.
   */
  saveFailed?: boolean;
  /** What the last reset, style or loaded file changed, for the page that offers to take it back; null when there is nothing to take back. Asked again on `info://changed`. */
  undo: SettingsUndo | null;
}

/**
 * What a command that has the person choose in Windows' own window came to (`save_settings_file`, `load_settings_file`, `choose_pictures`).
 * A window of the same kind that is open already is refused as `busy`, a file that cannot be written or read as `failed`; `load_settings_file`
 * also refuses `file:not-ours`, `file:newer` and `file:too-large`. No path is ever in the answer.
 */
export type ChooseDone =
  | { did: 'saved' }
  /** `came` settings were taken from the file; `left` of its values were not (not a setting, not one that travels, or refused). */
  | { did: 'loaded'; came: number; left: number }
  | { did: 'chosen' }
  | { did: 'cancelled' };

/** What Search's pane may say of the file at a row of the list (`peek_file`): what Quick Preview shows without opening it. */
export interface Peek {
  /** What Windows calls files of this kind. Empty while `here` is false. */
  typeName: string;
  size: number | null;
  /** Seconds since 1 January 1970. */
  modified: number | null;
  /** How many things a folder has. */
  items: number | null;
  /** How large a picture is, in its own pixels. */
  pixels: [number, number] | null;
  /** What is in it is on this computer; of a file on a server or in the cloud nothing was read. */
  here: boolean;
  /** The beginning of a text, and whether it goes on. */
  text: string | null;
  more: boolean;
  /** `file:<word>`, for `bridge.iconUrl`: Windows' picture of the file, valid only while Search is shown. */
  picture: string | null;
  /** The name of the app that opens it, where it is known. */
  app: string | null;
}

// Files in Search ------------------------------------------------------------------------------

/** Why there are no file rows, when the core knows: the words for each are in the string table. `off` says nothing. */
export type FilesNote = 'busy' | 'slow' | 'unavailable' | 'failed' | 'off';

/** One file or folder found by name. The page never sends a path back: it names a row of a set (`open_file`). */
export interface FileRow {
  /** Position in the set: what `open_file` takes. */
  row: number;
  /** The item's real name, with its extension. It comes from outside, so it is drawn isolated (`lib/search/files.ts`). */
  name: string;
  /** The folder it is in, as the core wants it shown (the profile folder is `~`). */
  place: string;
  /** The full path, to show as a tooltip. Never sent back. */
  path: string;
  folder: boolean;
  /** Seconds since 1 January 1970, UTC. */
  modified: number | null;
  /** Lower case, no dot; empty for folders and for names without one. */
  ext: string;
  /** Enter shows it in its folder; it is never started from Search. */
  runs: boolean;
  /** Key for the icon protocol: `ext:<ext>`, `ext:` or `folder`. */
  icon: string;
}

/** Sent to the Search window on `search://files`, once for each request that was still the newest when its search ended. */
export interface FilesAnswer {
  /** The request's own number, echoed. */
  ask: number;
  /** The text that was searched (trimmed), echoed. */
  query: string;
  /** Names this list for `open_file`; 0 when there is nothing to open. */
  set: number;
  /** Best first, at most 5. */
  hits: FileRow[];
  note: FilesNote | null;
}

/** What `open_file` answers when it worked. It rejects with `stale`, `gone`, `failed` or `off`. */
export interface OpenedFile {
  did: 'opened' | 'revealed' | 'started';
}

export type SurfaceName = 'bar' | 'dock' | 'panel' | 'previews' | 'switcher' | 'quick' | 'search' | 'grid' | 'overview' | 'settings' | 'stage';
