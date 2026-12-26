import { weekStartOf } from '../calendar';
import { wordsOf } from '../settings/table';
import type { Accent, AppEntry, Appearance, DisplayInfo, DockApp, DockItem, DockSpecial, FrontApp, GlassStep, Material, Settings, ShellState, TextColour } from '../types';
import { mockHub, mockOutputs, mockSays, startOfRadios } from './hub';
import { wallpaperAccentOf } from './wallpaper';

/**
 * What a person who never chose anything has. Every value is the one `settings_table.json` has for it, and a test holds them equal; only the
 * dock's pins are the stand-in computer's own, because its apps are made up.
 */
export function defaultSettings(): Settings {
  return {
    appearance: { material: 'liquid', glass: 'standard', accent: 'blue', text: 'auto', appIcons: 'shape', motion: 'windows' },
    // `clock24h: null` is "do as Windows does" (`appearance.region.hour24`), which is what a person who never chose has.
    bar: {
      height: 28,
      standardMenus: true,
      clockSeconds: false,
      clockDate: true,
      clock24h: null,
      displays: 'all',
      glass: 'same',
      look: 'full',
      items: ['awake', 'language', 'battery', 'network', 'volume', 'search', 'hub'],
      batteryPercent: true,
      spacing: 14,
      clockForm: 'short',
      clockStacked: false,
      logo: 'arch',
      logoOpens: 'menu',
    },
    dock: {
      size: 48,
      magnify: true,
      magnifyScale: 1.7,
      position: 'bottom',
      autoHide: 'never',
      minimizeOnClick: true,
      showRunningDots: true,
      previews: true,
      newestFiles: true,
      display: 'main',
      pins: ['browser', 'mail', 'calendar', 'notes', 'music', 'photos', 'chat', 'code', 'store', 'settings'],
      glass: 'same',
      shelf: 'free',
      edgeGap: 6,
      roundness: 32,
      spacing: 1,
      magnifyReach: 2.6,
      mark: 'dot',
      markColor: 'auto',
      items: { files: 'start', grid: 'start', downloads: 'end', bin: 'end', today: 'off' },
      severalWindows: 'next',
      middleClick: 'none',
      showDelay: 0,
      hideDelay: 700,
    },
    search: {
      winKey: true,
      shortcut: 'Alt+Space',
      webEngine: 'bing',
      files: true,
      look: 'list',
      size: 'usual',
      place: 'high',
      rows: 10,
      windows: true,
      pages: true,
      actions: true,
      answers: true,
      web: true,
      webAddress: '',
      learn: false,
      start: 'nothing',
    },
    overview: { shortcut: 'Win+Ctrl+Up', appShortcut: 'Win+Ctrl+Down', appSwitcher: false },
    corners: { topLeft: 'none', topRight: 'none', bottomLeft: 'none', bottomRight: 'none' },
    general: { startAtLogin: false, hideTaskbar: true, inPlace: false, quickPreview: true },
    hub: { look: 'tiles', modules: ['connections', 'switches', 'display', 'sound', 'playing', 'battery'], switches: ['dark', 'awake'], today: 'apart' },
    wallpaper: {
      source: 'windows',
      design: 'haze',
      palette: 'blue',
      scheme: 'theme',
      seed: 1,
      hue: 0,
      change: 'never',
      displays: 'same',
      every: 'day',
      shuffle: true,
      fit: 'fill',
    },
    appGrid: { frame: 'screen', size: 'usual', columns: 0, rows: 0, names: true, background: 'wallpaper', darkness: 'usual', dock: true, page: 'first' },
  };
}

const names: Record<string, string> = {
  browser: 'Browser',
  mail: 'Mail',
  calendar: 'Calendar',
  notes: 'Notes',
  music: 'Music',
  photos: 'Photos',
  chat: 'Messages',
  code: 'Code Editor',
  store: 'Store',
  settings: 'Settings',
  terminal: 'Terminal',
};

/** The file manager's id as the core knows it while it has a window (`catalog::is_file_manager`). */
export const FILE_MANAGER = 'Microsoft.Windows.Explorer';

/** The apps the stand-in computer has installed, for Search and the App Grid. */
export function mockInstalled(): AppEntry[] {
  const more = [
    'Calculator', 'Camera', 'Clock', 'Maps', 'Weather', 'Paint', 'Voice Recorder', 'Sticky Notes', 'Snipping Tool', 'Media Player',
    'File Compare', 'Font Viewer', 'Disk Usage', 'Password Vault', 'Podcasts', 'Books', 'Contacts', 'Reminders', 'Translator', 'Whiteboard',
    'Screen Ruler', 'Colour Picker', 'Archive Tool', 'System Monitor', 'Remote Desktop', 'Video Editor', 'Audio Mixer', 'Sketchbook',
    'Journal', 'Budget', 'Recipes', 'Fitness', 'Stargazer', 'Chess', 'Solitaire', 'Crossword', 'Dictionary', 'Typing Tutor',
  ];
  return [
    { id: FILE_MANAGER, name: 'Files', fixed: true },
    ...Object.entries(names).map(([id, name]) => ({ id, name })),
    ...more.map((name) => ({ id: name.toLowerCase().replaceAll(' ', '-'), name })),
  ].sort((a, b) => a.name.localeCompare(b.name));
}

let nextWindowId = 1000;

export function mockApp(id: string, pinned: boolean, windowTitles: string[] = []): DockApp {
  return {
    kind: 'app',
    id,
    name: names[id] ?? id,
    icon: id,
    pinned,
    running: windowTitles.length > 0,
    attention: false,
    launching: false,
    elevated: false,
    windows: windowTitles.map((title) => ({ id: nextWindowId++, title, minimized: false, focused: false })),
  };
}

export function newWindowId(): number {
  return nextWindowId++;
}

export const desktopFront: FrontApp = {
  appId: null,
  name: 'Desktop',
  icon: null,
  windowId: null,
  windowTitle: '',
  maximized: false,
  fullscreen: false,
  elevated: false,
  windows: [],
};

/** The stand-in computer's display, which the stage draws. */
const mainDisplay = (): DisplayInfo => ({
  id: 'MOCK-1',
  primary: true,
  scale: typeof devicePixelRatio === 'number' ? devicePixelRatio : 1,
  bounds: { x: 0, y: 0, width: 1536, height: 960 },
  work: { x: 0, y: 28, width: 1536, height: 932 },
});

/** A second one, to the right of the first. It is never drawn. */
export const secondDisplay: DisplayInfo = {
  id: 'MOCK-2',
  primary: false,
  scale: 1,
  bounds: { x: 1536, y: 0, width: 2560, height: 1440 },
  work: { x: 1536, y: 28, width: 2560, height: 1412 },
};

/**
 * The displays of the stand-in computer: one, or two with `?displays=2` in the page's address, so that what is only there with
 * several can be seen (two rows in Settings, and Window > Move to Next Display, which is off with one).
 */
function mockDisplays(): DisplayInfo[] {
  const two = typeof location !== 'undefined' && new URLSearchParams(location.search).get('displays') === '2';
  return two ? [mainDisplay(), secondDisplay] : [mainDisplay()];
}

/** The folders that someone chooses for the dock of the stand-in, one after the other. */
export const MOCK_FOLDERS = ['Projects', 'Pictures', 'Invoices', 'Music'];

/** A folder that is kept in the dock. Its id begins as in the real core (`folders::id_of`), and does not say where the folder is. */
export function mockFolder(name: string): DockSpecial {
  const letters = Array.from(name, (letter) => letter.charCodeAt(0).toString(16).padStart(2, '0'));
  const id = `folder:${letters.join('').slice(0, 16).padEnd(16, '0')}`;
  return { kind: 'folder', id, name, icon: id };
}

/**
 * What the page's address says of the glass, so that a page can be seen in each kind and each strength without the settings: `?material=frosted`
 * or `liquid`, and `?glass=` one of the five steps. These are the first choice of the person of the stand-in, written into the settings at the
 * start; the table's defaults (`defaultSettings`, which a reset gives) stay liquid and standard.
 */
export function mockGlass(): { material?: Material; glass?: GlassStep } {
  const asked = typeof location === 'undefined' ? null : new URLSearchParams(location.search);
  const material = (['liquid', 'frosted'] as const).find((one) => one === asked?.get('material'));
  const glass = (['clear', 'thin', 'standard', 'dense', 'solid'] as const).find((one) => one === asked?.get('glass'));
  return { ...(material && { material }), ...(glass && { glass }) };
}

/**
 * What the page's address says of the rest of the choices of Appearance, for the same reason: `?accent=violet` (one of the words of the table; `?accent=none`
 * is another thing, a wallpaper with no colour) and `?text=light` or `dark`.
 */
export function mockLooks(): { accent?: Accent; text?: TextColour } {
  const asked = typeof location === 'undefined' ? null : new URLSearchParams(location.search);
  const accent = wordsOf('appearance.accent').find((one) => one === asked?.get('accent')) as Accent | undefined;
  const text = wordsOf('appearance.text').find((one) => one === asked?.get('text')) as TextColour | undefined;
  return { ...(accent && { accent }), ...(text && { text }) };
}

/**
 * What the page's address says Windows has set, for the cases that a browser cannot show by itself: `?transparency=off` (Windows has transparency
 * effects off, so every surface is solid and the page Appearance cannot choose a strength), `?motion=off` (Windows has animations off) and
 * `?windows=0078d4` (Windows' own accent colour, six digits, which is WowOS's blue unless it is asked for another).
 */
export function mockWindows(): Pick<Appearance, 'reduceTransparency' | 'reduceMotion' | 'windowsReduceMotion' | 'windowsAccent'> {
  const asked = typeof location === 'undefined' ? null : new URLSearchParams(location.search);
  const motion = asked?.get('motion') === 'off';
  const accent = /^[0-9a-f]{6}$/i.exec(asked?.get('windows') ?? '')?.[0];
  return {
    reduceTransparency: asked?.get('transparency') === 'off',
    reduceMotion: motion,
    windowsReduceMotion: motion,
    windowsAccent: accent ? `#${accent.toLowerCase()}` : '#2a6fe0',
  };
}

/** `?switcher=on`: the stand-in starts with the App Switcher switched on, which the real one does not (the person switches it on in Settings). */
export function mockSwitcherOn(): boolean {
  return typeof location !== 'undefined' && new URLSearchParams(location.search).get('switcher') === 'on';
}

export function initialState(): ShellState {
  const settings = defaultSettings();
  Object.assign(settings.appearance, mockGlass(), mockLooks());
  settings.overview.appSwitcher = mockSwitcherOn();
  Object.assign(settings.hub, mockHub());
  const running: Record<string, string[]> = {
    browser: ['WowOS roadmap', 'Weather'],
    notes: ['Shopping list'],
    code: ['wowos: dock.ts'],
  };
  const dock: DockItem[] = [
    { kind: 'files', id: 'files', name: 'Files', icon: 'files' },
    { kind: 'grid', id: 'grid', name: 'App Grid', icon: 'grid' },
    ...settings.dock.pins.map((id) => mockApp(id, true, running[id] ?? [])),
    mockApp('terminal', false, ['PowerShell']),
    { kind: 'separator', id: 'sep-1' },
    { kind: 'downloads', id: 'downloads', name: 'Downloads', icon: 'downloads' },
    { kind: 'bin', id: 'bin', name: 'Recycle Bin', icon: 'bin', full: true },
  ];
  const dark = typeof matchMedia === 'undefined' || matchMedia('(prefers-color-scheme: dark)').matches;
  const language = typeof navigator === 'undefined' ? 'en-US' : navigator.language;
  return {
    displays: mockDisplays(),
    front: { ...desktopFront },
    dock,
    status: {
      battery: { present: true, percent: 82, charging: false, saver: false },
      ...startOfRadios(),
      volume: { level: 0.6, muted: false },
      output: mockOutputs()[0]!,
      sound: null,
      brightness: 0.7,
      media: { title: 'Night Drive', artist: 'The Lanterns', app: 'Music', playing: true, canPrevious: true, canNext: true },
      language: 'ENG',
      awake: false,
      // Read only while the Control Hub looks (`watch_load`).
      load: null,
      // What the page's address says of the computer (`?battery=` and the like) stands over the usual values above.
      ...mockSays(),
    },
    glass: {
      bars: [{ rev: 0, image: null, scheme: 'dark', material: settings.appearance.material, step: settings.appearance.glass, solid: null }],
      dock: { rev: 0, image: null, scheme: 'dark', material: settings.appearance.material, step: settings.appearance.glass, solid: null },
    },
    appearance: {
      theme: dark ? 'dark' : 'light',
      // The blue that `appearance.accent` starts at, as in the core before Windows has been asked (it is in the table beside the word, and a test
      // holds the two equal). The stand-in works out the accent in force again at each change of the settings (`inForce` of the core).
      accent: '#2a6fe0',
      wallpaperAccent: wallpaperAccentOf(settings.wallpaper),
      ...mockWindows(),
      // The browser has no regional format of its own, so the stand-in uses its language for it.
      region: { locale: language, firstDay: weekStartOf(language), hour24: false },
    },
    settings,
    dockHidden: false,
    dockEdge: settings.dock.position,
  };
}
