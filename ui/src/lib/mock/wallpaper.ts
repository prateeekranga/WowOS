import type {
  DisplayInfo,
  Scheme,
  Settings,
  WallpaperDesign,
  WallpaperDesignInfo,
  WallpaperInfo,
  WallpaperMade,
  WallpaperPalette,
  WallpaperPaletteInfo,
  WallpaperProblem,
  WallpaperSaveSize,
  WallpaperState,
} from '../types';

// What the stand-in computer does for the Wallpaper page: the designs that it offers, the pictures that were put on the desktop, saving a copy,
// and the accent that comes out of the picture. `src-tauri/src/wallpapers.rs` is the real one; this file is held to its names by a test there
// (the event) and by the one beside it (`core.wallpaper.test.ts`), and it does what the real worker does in the order the real worker does it:
// a change of the settings is waited for a moment and only the newest is drawn, the page hears nothing until the picture is on the desktop (the real
// core says `drawing` only to a page that asks, which is why the page keeps its own account of what it has asked for), what a person chooses is drawn
// also while another picture is up or the last change failed (and then the state goes back to idle), and what happens by itself is not.

/** The event that tells the Settings window the page's information has changed. Its payload is the whole `WallpaperInfo`. */
export const WALLPAPER_CHANGED = 'wallpaper://changed';

/** The sizes a copy is saved at: `display` is the size of the display that the page is on. */
export const SAVE_SIZES: WallpaperSaveSize[] = ['display', '4k', '5k', '6k', '8k'];

/** The most pictures that the page is told of, newest first. */
export const MOST_MADE = 8;

/** How long the stand-in takes to draw a picture after a change, and to write a copy in five steps. */
export const DRAW_MS = 450;
export const SAVE_STEP_MS = 160;
export const SAVE_STEPS = 5;

/**
 * How the stand-in computer is as to the wallpaper, as `?wallpaper=` in the page's address says. `other`: the person has chosen another
 * picture since, which stays until the person chooses one of WowOS's again (the source is drawn, as the settings say, though Windows shows
 * another). `refused`: the last change was refused or failed, which stays until a change goes through. `safe`: this is Safe Mode, where nothing
 * is set, whatever is chosen. `spotlight`: WowOS's picture is up, and what was there before it was Windows Spotlight (the daily picture of Windows).
 * `kept`: a putting back did not work on every display. The settings leave the wallpaper to Windows, the first display still shows WowOS's picture
 * (with `?displays=2` the second is the one that came back), what was there before is kept, and the core says `refused`.
 * `empty` and `gone`: the folder of the person's own pictures that is chosen next holds no picture Windows shows, or is not there any more, so that its
 * slideshow is refused with that problem.
 */
export type WallpaperHow = 'usual' | 'other' | 'refused' | 'safe' | 'spotlight' | 'kept' | 'empty' | 'gone';

export function mockWallpaper(): WallpaperHow {
  const asked = typeof location === 'undefined' ? null : new URLSearchParams(location.search).get('wallpaper');
  return (['other', 'refused', 'safe', 'spotlight', 'kept', 'empty', 'gone'] as const).find((one) => one === asked) ?? 'usual';
}

/**
 * Whether the stand-in offers every design the painter has drawn, as `?designs=all` says. The real core offers a design only once the person has seen
 * it and said so (`offered` in `crates/wowos-paint/src/palettes.rs`). None waits for that now; for one that does, this is how it is looked at in the
 * browser, as `WOWOS_ALL_DESIGNS=1` is in a development build of the program.
 */
export function mockShowsAll(): boolean {
  return typeof location !== 'undefined' && new URLSearchParams(location.search).get('designs') === 'all';
}

/** Whether the stand-in has a colour to take from the picture: `?accent=none` says it has none, as when the picture has no clear hue. */
export function mockHasWallpaperAccent(): boolean {
  return typeof location === 'undefined' || new URLSearchParams(location.search).get('accent') !== 'none';
}

// The designs as the painter offers them (`crates/wowos-paint/src/palettes.rs`, in its order): each design only has the sets of colours that were
// painted for it, and of each set the five colours that the settings page shows on a disc, for a light picture and for a dark one. A test reads the
// painter's file and holds this list to it.
const SETS: Record<Drawn, [WallpaperPalette, string[], string[]][]> = {
  haze: [
    ['blue', ['#c9e0f7', '#7db4f0', '#a7a6f2', '#dda8e6', '#86d8e2'], ['#0b1f47', '#1457b8', '#4a2fa6', '#96368e', '#0e7f9b']],
    ['rose', ['#fad7d0', '#f7969f', '#fab78a', '#f8d49a', '#bfa2f0'], ['#35102c', '#b0244f', '#cf5230', '#d98a35', '#552aa0']],
    ['green', ['#d3eed3', '#80d3a2', '#b4df80', '#e8e684', '#86bee6'], ['#0a2f2a', '#0d7a5a', '#3f8f34', '#98a02a', '#0d4f7a']],
    ['violet', ['#ddd0f8', '#a98df2', '#e08fe0', '#fa9db6', '#86c8f2'], ['#20104a', '#5b2bc4', '#ae2fa8', '#d8456e', '#1670b8']],
  ],
  ridges: [
    ['blue', ['#9cc3e8', '#ffddb0', '#9fb9d3', '#1e3f57', '#eef2f5'], ['#070d26', '#e08a6e', '#39457a', '#04070f', '#5a5c8c']],
    ['rose', ['#c9b9e4', '#ffc59a', '#c7a6c6', '#47294a', '#fbecea'], ['#120a26', '#f0915f', '#54305f', '#08040e', '#7f4a72']],
    ['green', ['#a9d5d8', '#fbe08e', '#9cc2b4', '#1c443b', '#f0f4ec'], ['#05141b', '#d9b263', '#28545a', '#020a0a', '#47757a']],
  ],
  silk: [
    ['blue', ['#7e9fd3', '#a9c2e6', '#cadaf1', '#e3ecf8', '#f6f8fb'], ['#060b1a', '#0e1a3b', '#1b326f', '#2f56a8', '#6f97dd']],
    ['rose', ['#d08f9f', '#e3b2b9', '#f0d0d0', '#f8e5e0', '#fdf6f1'], ['#12080f', '#2c102a', '#551c4f', '#8a3868', '#cb809c']],
    ['graphite', ['#8d949f', '#b2b8c1', '#d0d4da', '#e6e8ec', '#f7f8f9'], ['#08090b', '#15171b', '#2a2d34', '#4a4f59', '#8b929e']],
  ],
  paper: [
    ['rose', ['#f4eee6', '#f1c6b4', '#e6a29b', '#c97f8e', '#5e5182'], ['#13151f', '#272b4c', '#3a3766', '#573e7b', '#c7718a']],
    ['green', ['#f1f2e9', '#bad6b8', '#8dbea0', '#5c9c8c', '#275166'], ['#0c1413', '#173330', '#1d4a45', '#28685d', '#8aba9a']],
    ['blue', ['#f0f2f5', '#b6cfe8', '#8db1db', '#668fc7', '#374c82'], ['#0e1119', '#1b2a49', '#264070', '#375c9c', '#8fb2e4']],
  ],
  ribbons: [
    ['blue', ['#7db2f0', '#8bdacf', '#f3b5a3', '#b5a4f0', '#f0d189'], ['#2e7ce0', '#1eb2a1', '#e0664e', '#7b5bf0', '#d8a139']],
    ['green', ['#7cc9a0', '#c7dc86', '#80c8d8', '#f0ce8c', '#a3b8ee'], ['#22a06b', '#8fb93a', '#1f9db8', '#d69b35', '#5b7de8']],
  ],
  night: [
    ['blue', ['#9dbde4', '#c5d6ec', '#efe0d6', '#f8cfa8', '#5b6a86'], ['#050916', '#0b1838', '#1c3b66', '#c58c6c', '#03050b']],
    ['violet', ['#b9b4e2', '#d8ccea', '#f3dcdd', '#f9cdb4', '#6a5f83'], ['#090714', '#191237', '#3a2059', '#df8a60', '#050309']],
  ],
  shallows: [
    ['blue', ['#8fccd6', '#56aabf', '#c3e8e1', '#f2e8d7', '#fbfdfc'], ['#061726', '#0a2a44', '#15526a', '#3c3f4a', '#8da8bd']],
    ['green', ['#a3d6c4', '#62b39d', '#d0eddd', '#f1ebd8', '#fbfdfb'], ['#06191a', '#0a3033', '#16594f', '#3d4540', '#93b5a8']],
  ],
  sands: [
    ['sand', ['#b9a58f', '#e8d9c3', '#f6ecdd', '#eaebec', '#fff9ee'], ['#0b0b10', '#2d2e3d', '#5a5566', '#1b2031', '#c7906c']],
    ['rose', ['#b99aa0', '#ebd3cf', '#f8e8e2', '#ece7ec', '#fff4f0'], ['#0f0a10', '#3a2637', '#6e4a5e', '#211a2e', '#e0917a']],
  ],
};
/** The designs that draw a picture of their own: `any` is no design but a word that lets the core take one of the ones shown. */
type Drawn = Exclude<WallpaperDesign, 'any'>;
/** The painter's order (`Design::ALL`), and the designs that wait for the person to say that they are to be offered (`WAITING` of `palettes.rs`). */
const DESIGN_ORDER: readonly Drawn[] = ['haze', 'ridges', 'silk', 'paper', 'ribbons', 'night', 'shallows', 'sands'];
const WAITING: readonly Drawn[] = [];

/** The designs that the stand-in offers, as the painter does: each with the sets of colours it has, in the painter's order; all of them with `all`. */
export function mockDesigns(all = mockShowsAll()): WallpaperDesignInfo[] {
  return DESIGN_ORDER.filter((id) => all || !WAITING.includes(id)).map((id) => ({
    id,
    palettes: SETS[id].map(([palette, light, dark]): WallpaperPaletteInfo => ({ id: palette, light: [...light], dark: [...dark] })),
  }));
}

/**
 * The design that `any` is for a seed, among those that are offered: the same one for the same seed, and one that changes with it. The core takes
 * its own (a mix of the seed, `resolved` in `src-tauri/src/wallpapers.rs`); the stand-in's is only as good as it needs to be to show a picture.
 */
export function anyOf(seed: number, designs: readonly string[] = mockDesigns().map(({ id }) => id)): Drawn {
  const list = designs as readonly Drawn[];
  return list[Math.abs(Math.trunc(Number.isFinite(seed) ? seed : 0)) % list.length] ?? 'haze';
}

/** What the stage draws of a chosen picture: the design, the colours of the set for light or dark, which set that is, and the seed. */
export interface ChosenSet {
  design: Drawn;
  palette: WallpaperPalette;
  scheme: Scheme;
  colours: string[];
  seed: number;
}

/**
 * The set of colours that WowOS's own picture has now, or null while the wallpaper is Windows' own. A design that lacks the palette that was chosen is
 * drawn in its first set and nothing is written back, as the core does; a picture that follows the theme takes the scheme of it.
 */
export function chosenSet(wallpaper: Settings['wallpaper'], theme: Scheme): ChosenSet | null {
  if (wallpaper.source !== 'drawn') return null;
  const design = wallpaper.design === 'any' ? anyOf(wallpaper.seed) : wallpaper.design;
  const sets = SETS[design];
  const [palette, light, dark] = sets.find(([id]) => id === wallpaper.palette) ?? sets[0]!;
  const scheme = wallpaper.scheme === 'theme' ? theme : wallpaper.scheme;
  return { design, palette, scheme, colours: [...(scheme === 'dark' ? dark : light)], seed: wallpaper.seed };
}

/** The seed after `seed`, which Another One writes: for a seed in range the same sum as `next_seed` of `wallpapers.rs`, and another number in 1 to 1,000,000. */
export function nextSeed(seed: number): number {
  const most = 1_000_000;
  const at = Number.isFinite(seed) ? Math.min(most, Math.max(1, Math.trunc(seed))) : 1;
  const next = ((at * 48_271 + 11) % most) + 1;
  return next === at ? (at % most) + 1 : next;
}

/** The accent colour that the stand-in takes out of a drawn picture, by its set of colours; and out of its own picture when Windows' is shown. */
const ACCENTS: Record<WallpaperPalette, string> = { blue: '#3f7be0', green: '#3a9a63', rose: '#c9507f', violet: '#7d5fd0', graphite: '#6f7b8c', sand: '#b0885a' };
const OWN_ACCENT = '#c9792b';

/**
 * The accent of the wallpaper, or null when the picture has no clear hue (`?accent=none`, and Sands, whose colours are too quiet for one; the first
 * four designs always have one). A drawn picture's accent turns with its hue, as the colour of the picture does.
 */
export function wallpaperAccentOf(wallpaper: Settings['wallpaper']): string | null {
  if (!mockHasWallpaperAccent()) return null;
  if (wallpaper.source !== 'drawn') return OWN_ACCENT;
  const design = wallpaper.design === 'any' ? anyOf(wallpaper.seed) : wallpaper.design;
  return design === 'sands' ? null : ACCENTS[wallpaper.palette];
}

/** The words and numbers that make the picture of these settings, as the page gets them for the pictures that came before. `any` stays `any`, as it does in the core. */
export function madeOf(wallpaper: Settings['wallpaper']): WallpaperMade {
  return { design: wallpaper.design, palette: wallpaper.palette, seed: wallpaper.seed, hue: wallpaper.hue };
}

/** The pixels of the screens that a copy can be saved at, as the core has them (`SaveSize::pixels`). */
const SCREENS: Record<Exclude<WallpaperSaveSize, 'display'>, [number, number]> = { '4k': [3840, 2160], '5k': [5120, 2880], '6k': [6144, 3456], '8k': [7680, 4320] };
/** A copy is a PNG up to this many pixels and a JPEG above, as the core writes it. */
const MOST_PNG_PIXELS = 3840 * 2160;

/** The pixels of a copy of a size: this display's, or the screen's, turned to stand upright for a display that stands so. */
export function copyPixels(size: WallpaperSaveSize, display: { width: number; height: number }): { width: number; height: number } {
  if (size === 'display') return { width: display.width, height: display.height };
  const [width, height] = SCREENS[size];
  return display.height > display.width ? { width: height, height: width } : { width, height };
}

/** Today as the core counts it for a daily picture: year, month and day written as one number, `20261226`, by the clock of this computer. */
export function todayNumber(now = new Date()): number {
  return now.getFullYear() * 10_000 + (now.getMonth() + 1) * 100 + now.getDate();
}

/**
 * The name of the file that a copy is saved as, as the core names it: the picture (the design that `any` took, and not `any`), its colours, light or
 * dark, the pixels, the seed, and what else the picture needs to be made again: ` hue 30` when the hue is not 0, and ` day 20261226` while a new one is
 * drawn every day. No place.
 */
export function savedNameOf(wallpaper: Settings['wallpaper'], size: WallpaperSaveSize, display = { width: 1920, height: 1080 }, dark = true, today = todayNumber()): string {
  const { width, height } = copyPixels(size, display);
  const word = wallpaper.design === 'any' ? anyOf(wallpaper.seed) : wallpaper.design;
  const design = `${word.slice(0, 1).toUpperCase()}${word.slice(1)}`;
  // The set that is drawn, as the core names it: a design that lacks the chosen one is drawn in its first.
  const sets = SETS[word];
  const palette = (sets.find(([id]) => id === wallpaper.palette) ?? sets[0]!)[0];
  const hue = wallpaper.hue === 0 ? '' : ` hue ${wallpaper.hue}`;
  const day = wallpaper.change === 'day' ? ` day ${today}` : '';
  return `${design} ${palette} ${dark ? 'dark' : 'light'} ${width}x${height} seed ${wallpaper.seed}${hue}${day}.${width * height > MOST_PNG_PIXELS ? 'jpg' : 'png'}`;
}

/**
 * What the page is told at the start: a picture of WowOS's on every display when the source is drawn, unless the stand-in is told otherwise. In `other`
 * WowOS's picture was put up once (there is something to put back, and the last picture to go back to) and the person has chosen another since.
 * In `spotlight` the picture is up on every display, whatever the settings say at this moment (the page writes `drawn` once, as for `other`).
 * In `kept` it is up on the first display only, and what was there before is kept.
 */
export function startOfWallpaper(displays: DisplayInfo[], wallpaper: Settings['wallpaper'], how = mockWallpaper()): WallpaperInfo {
  const ours = how === 'spotlight' || ((how === 'usual' || how === 'empty' || how === 'gone') && wallpaper.source !== 'windows');
  const was = ours || how === 'other' || how === 'kept';
  return {
    designs: mockDesigns(),
    displays: displays.map(({ bounds }, at) => ({ width: bounds.width, height: bounds.height, ours: how === 'kept' ? at === 0 : ours })),
    state: how === 'usual' || how === 'spotlight' || how === 'empty' || how === 'gone' ? 'idle' : how === 'kept' ? 'refused' : how,
    folder: null,
    problem: null,
    canRestore: was,
    spotlight: how === 'spotlight',
    // The slideshow of a folder is no picture that WowOS drew: nothing of it is kept to go back to.
    last: was && wallpaper.source !== 'folder' ? [madeOf(wallpaper)] : [],
    saving: null,
    saved: null,
  };
}

/** What the stand-in needs of the core around it. */
export interface WallpaperWorld {
  settings(): Settings['wallpaper'];
  displays(): DisplayInfo[];
  /** The page is told that the information changed: the whole of it. */
  tell(info: WallpaperInfo): void;
  /** Writes `wallpaper.source` as the person would, which is judged and told like any other change. */
  setSource(source: Settings['wallpaper']['source']): void;
  /** The theme of Windows, which a picture that follows it takes the light or the dark of. Dark where the core around does not say. */
  theme?(): Scheme;
}

export interface MockWallpapers {
  /** What `wallpaper_info` answers: a picture that is on its way makes it `drawing`, which no event says. */
  info(): WallpaperInfo;
  /** Some `wallpaper.*` setting changed (`commands::after_change` calls `Wallpapers::asked`). */
  asked(before: Settings['wallpaper'], after: Settings['wallpaper']): void;
  /** A page wrote the source as drawn where it is that already, and nothing of the wallpaper changed: a click on the design that is chosen already. */
  chosenAgain(): void;
  /** `choose_pictures` kept a folder: the slideshow is set from it, also where the source was the folder already (`Wallpapers::folder_chosen`). */
  folderChosen(): void;
  /** `restore_wallpaper`: what was there before comes back, also when the source is windows already. Refused as the core refuses it. */
  restore(): void;
  /** `save_wallpaper`: a size writes a copy; none stops the one under way. A copy that is under way makes another one busy. */
  save(size: WallpaperSaveSize | null): void;
  /** `show_saved_wallpaper`: the stand-in has no folder to show, so it says what it would have shown. */
  showSaved(): void;
}

/** The code words that the commands answer with, as the real ones do. */
export const BUSY = 'wallpaper:busy';
export const SAFE = 'wallpaper:safe';
export const NO_RECORD = 'wallpaper:no-record';
export const NOTHING_SAVED = 'wallpaper:nothing-saved';

/** The sentence of a size that is none of the five. */
export const SIZE_REFUSED = 'size must be one of display, 4k, 5k, 6k, 8k, or none';

/** Reads the size a page asked for: one of the five, none (stop), or a refusal in words. */
export function sizeOf(value: unknown): WallpaperSaveSize | null {
  if (value === null || value === undefined) return null;
  const size = SAVE_SIZES.find((one) => one === value);
  if (!size) throw new Error(SIZE_REFUSED);
  return size;
}

/** How long putting the old picture back takes, once it is asked for. */
export const BACK_MS = 300;

/** The stand-in's worker: it draws, puts back and writes copies after a moment, as the real one does, and tells the page when each is done. */
export function startWallpapers(world: WallpaperWorld, how: WallpaperHow = mockWallpaper()): MockWallpapers {
  let info = startOfWallpaper(world.displays(), world.settings(), how);
  let drawing: ReturnType<typeof setTimeout> | undefined;
  let writing: ReturnType<typeof setInterval> | undefined;
  /** A picture is being drawn or put back. The page is not told; it is told when that is over, or when it asks. */
  let pending = false;
  /** The write of `source` that starts `other` and `refused` as the page finds them is no choice of a person: it draws nothing. */
  let starting = false;

  const set = (change: Partial<WallpaperInfo>) => {
    info = { ...info, ...change };
    world.tell(structuredClone(info));
  };
  /** Safe Mode stays what it is, whatever happens: nothing is set there. */
  const state = (next: WallpaperState) => (how === 'safe' ? 'safe' : next);
  const ours = (yes: boolean) => info.displays.map((display) => ({ ...display, ours: yes }));
  const dark = (wallpaper: Settings['wallpaper']) => (wallpaper.scheme === 'theme' ? (world.theme?.() ?? 'dark') === 'dark' : wallpaper.scheme === 'dark');

  // The page of a person who chose another picture, whose last change failed, or who has WowOS's picture up over Windows Spotlight is found with
  // WowOS drawing the wallpaper: that is what the settings say. It is written once, after the core around has been made, and draws nothing.
  // Where a putting back did not work (`kept`) the settings say the opposite, since it was their change to `windows` that began it.
  const found = how === 'kept' ? 'windows' : how === 'other' || how === 'refused' || how === 'spotlight' ? 'drawn' : null;
  if (found && world.settings().source !== found) {
    starting = true;
    setTimeout(() => world.setSource(found), 0);
  }

  /**
   * A picture is on every display, and it is the first of the ones that can be gone back to (the same one twice in a row counts once). While there is
   * a record of what was there before, another picture of WowOS's leaves it as it is, so it stays Spotlight. With none (after a putting back) the new
   * record is of what Windows shows now, which is not Spotlight, as in `draw` of `wallpapers.rs`.
   */
  function drawn(wallpaper: Settings['wallpaper']) {
    drawing = undefined;
    pending = false;
    const made = madeOf(wallpaper);
    const last = JSON.stringify(info.last[0]) === JSON.stringify(made) ? info.last : [made, ...info.last].slice(0, MOST_MADE);
    set({ state: state('idle'), displays: ours(true), canRestore: true, spotlight: info.canRestore && info.spotlight, last, problem: null });
  }

  function draw() {
    clearTimeout(drawing);
    pending = true;
    drawing = setTimeout(() => drawn(world.settings()), DRAW_MS);
  }

  /**
   * The slideshow of the person's folder is put on, as `show_folder` of the worker does: nothing is drawn, so nothing is added to the pictures to go back to,
   * and what was there before is kept, and not put back in between (a picture of WowOS's that was up is no loss). A folder that is gone or holds no
   * picture is refused with that as the problem, and nothing changes on the desktop.
   */
  function show() {
    clearTimeout(drawing);
    pending = true;
    drawing = setTimeout(() => {
      drawing = undefined;
      pending = false;
      const problem: WallpaperProblem | null = how === 'empty' || how === 'gone' ? how : null;
      if (problem) return set({ state: state('refused'), problem });
      set({ state: state('idle'), displays: ours(true), canRestore: true, spotlight: info.canRestore && info.spotlight, problem: null });
    }, DRAW_MS);
  }

  /** What was there before comes back, and what was drawn is not put on after it. The pictures that were up stay to go back to. Spotlight stays said. */
  function putBack() {
    clearTimeout(drawing);
    pending = true;
    drawing = setTimeout(() => {
      drawing = undefined;
      pending = false;
      // Spotlight itself is not back: it is switched on again in Windows Settings, which the page says until another picture of WowOS's is put up.
      set({ state: state('idle'), displays: ours(false), canRestore: false, problem: null });
    }, BACK_MS);
  }

  return {
    info: () => structuredClone(pending ? { ...info, state: state('drawing') } : info),

    asked(before, after) {
      if (starting) {
        starting = false;
        return;
      }
      // Nothing is set in Safe Mode. Everywhere else what a person chooses is drawn and put on, whatever is up now: another picture, or a failure.
      if (how === 'safe') return;
      // From a picture of WowOS's or the slideshow of a folder back to Windows' own: what was there comes back.
      if (before.source !== 'windows' && after.source === 'windows') return putBack();
      // Windows' own picture is left alone, whatever else is changed.
      if (after.source === 'windows') return;
      if (after.source === 'folder') {
        // The slideshow is set again only when the pictures or how they come were changed: no other setting of the page is its business.
        const same = before.source === 'folder' && before.every === after.every && before.shuffle === after.shuffle && before.fit === after.fit;
        if (!same) show();
        return;
      }
      draw();
    },

    folderChosen() {
      if (how === 'safe' || pending || world.settings().source !== 'folder') return;
      show();
    },

    chosenAgain() {
      // A wish for the picture of the settings only while another one is up or the last change failed; in every other state there is nothing to do.
      if (how === 'safe' || pending || world.settings().source !== 'drawn' || (info.state !== 'other' && info.state !== 'refused')) return;
      draw();
    },

    restore() {
      if (how === 'safe') throw new Error(SAFE);
      if (!info.canRestore) throw new Error(NO_RECORD);
      // A change of the source to windows puts back what was there, so that is how it is done while WowOS's picture or its slideshow is up.
      if (world.settings().source !== 'windows') world.setSource('windows');
      else putBack();
    },

    save(size) {
      if (size === null) {
        clearInterval(writing);
        writing = undefined;
        if (info.saving) set({ saving: null });
        return;
      }
      if (writing !== undefined) throw new Error(BUSY);
      let step = 0;
      set({ saving: { size, done: 0 } });
      writing = setInterval(() => {
        step += 1;
        if (step < SAVE_STEPS) return set({ saving: { size, done: step / SAVE_STEPS } });
        clearInterval(writing);
        writing = undefined;
        const first = info.displays[0] ?? { width: 1920, height: 1080 };
        set({ saving: null, saved: savedNameOf(world.settings(), size, first, dark(world.settings())) });
      }, SAVE_STEP_MS);
    },

    showSaved() {
      if (info.saved === null) throw new Error(NOTHING_SAVED);
      console.info('[mock] show in its folder', info.saved);
    },
  };
}
