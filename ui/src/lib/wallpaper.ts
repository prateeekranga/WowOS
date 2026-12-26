// What the Wallpaper page of Settings works out and asks, apart from drawing: which designs and colours it offers, which card carries the ring,
// what the first row says, where Previous One goes, how big a card's picture is asked for, and the calls to the core that no setting covers.
// The sums are plain functions so that a test can try every state; the page only draws what they say. No words of the person's are in here:
// the page turns a word of this file into a text (a text of the Settings window must not be asked for by a file that other windows may load).

import { bridge } from './bridge';
import type {
  ChooseDone,
  Scheme,
  Settings,
  WallpaperDesign,
  WallpaperInfo,
  WallpaperMade,
  WallpaperPalette,
  WallpaperPaletteInfo,
  WallpaperSaveSize,
  WallpaperScheme,
} from './types';

type Wallpaper = Settings['wallpaper'];

/** A shape for a card's picture that no display is outside of in daily use: from nearly square to a wide screen. A stranger one is cut to it. */
export const SHAPE_LEAST = 1.25;
export const SHAPE_MOST = 2.4;
/** The shape of a card when the page does not know a display yet. */
export const SHAPE_USUAL = 1.6;

// What is on offer -------------------------------------------------------------------------------------------------------------------

/**
 * The designs the page draws a card for, in the core's order: only those it offers, and only words the settings table knows (a design that the
 * core offers and the table does not could not be chosen). Before the core has answered, every design of the table, so that the cards do not
 * jump when it has; `any` is no picture of its own.
 */
export function offered(info: WallpaperInfo | null, table: readonly string[]): WallpaperDesign[] {
  const words = info ? info.designs.map((design) => design.id as string).filter((word) => table.includes(word)) : table.filter((word) => word !== 'any');
  return words as WallpaperDesign[];
}

/**
 * The cards with the one for `any` behind them: a design the core leaves to chance among the ones that are shown, which is worth a card only when
 * there is more than one to choose among. It is no picture of its own, and the core never draws it (`resolved` in `src-tauri/src/wallpapers.rs`).
 */
export function withAny(designs: readonly WallpaperDesign[], table: readonly string[]): WallpaperDesign[] {
  return designs.length >= 2 && table.includes('any') ? [...designs, 'any'] : [...designs];
}

/** The sets of colours of a design: nothing before the core has answered, or for a design it does not have. */
export function setsOf(info: WallpaperInfo | null, design: string): readonly WallpaperPaletteInfo[] {
  return info?.designs.find((one) => one.id === design)?.palettes ?? [];
}

/**
 * The set a design is drawn in: the one that is stored if the design has it, else the design's first, which is what the painter does. Nothing is
 * written for that. While the core has not said what a design has, the stored one is all there is.
 */
export function paletteFor(info: WallpaperInfo | null, design: string, stored: WallpaperPalette): WallpaperPalette {
  const sets = setsOf(info, design);
  if (sets.length === 0 || sets.some((set) => set.id === stored)) return stored;
  return sets[0]!.id;
}

/** Whether a drawn picture is the dark one: always when asked, and with the theme of Windows when it follows that. */
export function isDark(scheme: WallpaperScheme, theme: Scheme): boolean {
  return scheme === 'dark' || (scheme === 'theme' && theme === 'dark');
}

/** The five colours of a set in the light or the dark version; none for a set that is not known (yet). */
export function coloursOf(info: WallpaperInfo | null, design: string, palette: string, dark: boolean): readonly string[] {
  const set = setsOf(info, design).find((one) => one.id === palette);
  return set ? (dark ? set.dark : set.light) : [];
}

// How a card looks -------------------------------------------------------------------------------------------------------------------

/** Width over height of a display's picture, within what a card can hold, to three places. */
export function shapeOf(display: { width: number; height: number } | undefined): number {
  if (!display || !(display.width > 0) || !(display.height > 0)) return SHAPE_USUAL;
  const shape = display.width / display.height;
  return Math.round(Math.min(SHAPE_MOST, Math.max(SHAPE_LEAST, shape)) * 1000) / 1000;
}

/** The widths a small picture is asked for in. A few sizes only, so that the engine keeps and finds again what it has been given. */
const WIDTHS = [160, 240, 320, 480, 640] as const;

/** The width to ask for a picture that is `css` pixels wide on a screen of `ratio` device pixels to a CSS pixel: the first that is sharp enough. */
export function pictureWidth(css: number, ratio: number): number {
  const need = css * (Number.isFinite(ratio) && ratio > 0 ? ratio : 1);
  return WIDTHS.find((width) => width >= need) ?? WIDTHS[WIDTHS.length - 1]!;
}

/** The pixels of a small picture of `shape` that is `width` wide. */
export function pixelsOf(width: number, shape: number): { width: number; height: number } {
  return { width, height: Math.max(1, Math.round(width / shape)) };
}

/** What a card or a sample is filled with until its picture is there: the colours of its set blended in a diagonal, in the colour space that blends evenly. */
export function gradientOf(colours: readonly string[]): string {
  if (colours.length === 0) return '';
  const stops = colours.map((colour, i) => `${colour} ${Math.round((i * 100) / Math.max(1, colours.length - 1))}%`).join(', ');
  return `linear-gradient(150deg, ${stops})`;
}

/** The same colours as the wedges of a disc, for the sample of a set; none for a set that is not known. */
export function pieOf(colours: readonly string[]): string {
  if (colours.length === 0) return '';
  const wedge = 360 / colours.length;
  return `conic-gradient(from -90deg, ${colours.map((colour, i) => `${colour} ${Math.round(i * wedge)}deg ${Math.round((i + 1) * wedge)}deg`).join(', ')})`;
}

// What the first row says ------------------------------------------------------------------------------------------------------------

/**
 * What the row `On your desktop now` says, as a word the page turns into a sentence. `unknown` is the moment before the core has answered, and the
 * rare one where nothing is WowOS's yet although it is to draw: the row then says nothing rather than something false.
 * `partly` and `unchecked` are the core's `refused` while the settings leave the wallpaper to Windows (`wallpaper.source` is `windows`): no picture
 * was refused then. A putting back did not work on every display, or failed, or a look at the desktop did not work, and the page cannot tell which
 * (`bring_back` and `pass` of `src-tauri/src/wallpapers.rs`). `partly`: the old picture is still kept. `unchecked`: nothing is kept; WowOS's own can
 * still be up then, when the record of what was there before is lost.
 * The words that begin with `folder`, and `starting`, are for the source `folder`, where Windows shows the pictures of the person's own folder one
 * after the other and WowOS drew nothing: `starting` is the moment the slideshow is being put on, `folder` that it is up, `folderOther` that the person
 * chose another picture since, `folderGone` and `folderEmpty` that the folder cannot be used (it is not there any more, or holds no picture Windows
 * shows), and `folderRefused` that Windows did not take the slideshow for another reason.
 */
export type Statement =
  | 'alone'
  | 'ours'
  | 'drawing'
  | 'back'
  | 'other'
  | 'refused'
  | 'partly'
  | 'unchecked'
  | 'safe'
  | 'unknown'
  | 'starting'
  | 'folder'
  | 'folderOther'
  | 'folderGone'
  | 'folderEmpty'
  | 'folderRefused';

/** What the row says while the source is the folder: only what the core says, since the page has asked for nothing that it waits on. */
function folderStatement(info: WallpaperInfo | null): Statement {
  if (info === null) return 'unknown';
  if (info.state === 'drawing') return 'starting';
  if (info.state === 'refused') return info.problem === 'gone' ? 'folderGone' : info.problem === 'empty' ? 'folderEmpty' : 'folderRefused';
  if (info.state === 'other') return 'folderOther';
  return info.folder !== null ? 'folder' : 'unknown';
}

/**
 * `waiting` is the page's own knowledge that it has just asked for a picture, and `backing` that it has just asked for the old one to be put back:
 * the core says `drawing` only when it is asked or when a job ends, so between a click and the first word from it the page would otherwise stay
 * silent for a second.
 */
export function statementOf(wallpaper: Wallpaper, info: WallpaperInfo | null, waiting: boolean, backing = false): Statement {
  if (info?.state === 'safe') return 'safe';
  if (backing) return 'back';
  if (wallpaper.source === 'folder') return folderStatement(info);
  if (waiting || info?.state === 'drawing') return 'drawing';
  if (info === null) return wallpaper.source === 'windows' ? 'alone' : 'unknown';
  if (info.state === 'refused') return wallpaper.source !== 'windows' ? 'refused' : info.canRestore ? 'partly' : 'unchecked';
  if (wallpaper.source !== 'drawn') return 'alone';
  if (info.state === 'other') return 'other';
  return info.displays.some((display) => display.ours) ? 'ours' : 'unknown';
}

/**
 * WowOS keeps an old picture, but none of its own is up on any display: the person's own picture is there, and putting back would change nothing
 * that they can see, or only take the record away. Not while a picture is on its way, and not after a putting back that did not work, which is
 * tried again with the same button (the core also leaves the displays as not WowOS's then, until it has looked again).
 */
export function ownIsUp(wallpaper: Wallpaper, info: WallpaperInfo | null, waiting: boolean): boolean {
  if (info === null || !info.canRestore || waiting || info.state === 'drawing') return false;
  if (info.state === 'refused' && wallpaper.source === 'windows') return false;
  return !info.displays.some((display) => display.ours);
}

/**
 * The card that carries the ring and the check mark: the design of the settings while WowOS draws the wallpaper and nothing has gone against it,
 * from the moment of the click (`asked`, which the page keeps until the settings have the word, or the core has refused it); never when another
 * picture was chosen in Windows, when the last change failed, or in a mode that sets nothing.
 */
export function ringOn(wallpaper: Wallpaper, info: WallpaperInfo | null, waiting: boolean, asked: string | null): string | null {
  if (info?.state === 'safe') return null;
  if (asked !== null) return asked;
  if (wallpaper.source !== 'drawn') return null;
  if (waiting || info === null || info.state === 'idle' || info.state === 'drawing') return wallpaper.design;
  return null;
}

/**
 * A number that changes when the picture on a display does, so that the small copy of it is asked for again (its address is the same and the core
 * does not let the engine keep it): which displays show WowOS's, and which picture was put up last.
 */
export function desktopMark(info: WallpaperInfo | null): number {
  if (!info) return 0;
  const up = info.last[0];
  const text = `${info.displays.map((display) => (display.ours ? 1 : 0)).join('')}|${up ? `${up.design}.${up.palette}.${up.seed}.${up.hue}` : ''}`;
  let mark = 5381;
  for (let i = 0; i < text.length; i++) mark = (Math.imul(mark, 33) + text.charCodeAt(i)) >>> 0;
  return mark;
}

// Going back through the pictures ---------------------------------------------------------------------------------------------------

export function sameMade(a: WallpaperMade, b: WallpaperMade): boolean {
  return a.design === b.design && a.palette === b.palette && a.seed === b.seed && a.hue === b.hue;
}

/** A walk back through the last pictures: the list as it stood when the walk began, and which of them is up now. */
export interface Walk {
  trail: readonly WallpaperMade[];
  at: number;
}

/**
 * Where Previous One goes. The core's list has the picture that is up first, and a picture that is gone back to is put up and so comes first
 * again: going to `last[1]` each time would only swing between two. So a walk is kept: while the picture that is up is the one the walk put up,
 * the next press goes one further back along the list as it was when the walk began; any other picture up (a new design, Another One) begins
 * a new walk. `usable` leaves out what the settings could not take (a design or set the table does not know, which would be refused whole).
 */
export function olderOne(
  last: readonly WallpaperMade[],
  walk: Walk | null,
  usable: (made: WallpaperMade) => boolean = () => true,
): { target: WallpaperMade; walk: Walk } | null {
  const up = last[0];
  if (walk && up && walk.trail[walk.at] && sameMade(up, walk.trail[walk.at]!)) {
    const target = walk.trail.slice(walk.at + 1).findIndex(usable);
    if (target < 0) return null;
    const at = walk.at + 1 + target;
    return { target: walk.trail[at]!, walk: { trail: walk.trail, at } };
  }
  const trail = last.filter((made, i) => last.findIndex((other) => sameMade(other, made)) === i);
  const target = trail.slice(1).findIndex(usable);
  if (target < 0) return null;
  return { target: trail[1 + target]!, walk: { trail, at: 1 + target } };
}

/** The settings Previous One writes: the words, the number and the hue of the picture, and the source, which makes it the wallpaper. */
export function changesFor(made: WallpaperMade): { path: string; value: unknown }[] {
  return [
    { path: 'wallpaper.design', value: made.design },
    { path: 'wallpaper.palette', value: made.palette },
    { path: 'wallpaper.seed', value: made.seed },
    { path: 'wallpaper.hue', value: made.hue },
    { path: 'wallpaper.source', value: 'drawn' },
  ];
}

// Saving a copy ---------------------------------------------------------------------------------------------------------------------

export interface SizeChoice {
  size: WallpaperSaveSize;
  width: number;
  height: number;
}

export const SAVE_SIZES: readonly WallpaperSaveSize[] = ['display', '4k', '5k', '6k', '8k'];

const SCREENS: Record<Exclude<WallpaperSaveSize, 'display'>, [number, number]> = { '4k': [3840, 2160], '5k': [5120, 2880], '6k': [6144, 3456], '8k': [7680, 4320] };

/** The sizes a copy can be saved at, with their pixels: this display's, then each screen's, turned upright for a display that stands so (as the core does). */
export function sizesFor(display: { width: number; height: number } | undefined): SizeChoice[] {
  const own = display ?? { width: 1920, height: 1080 };
  return SAVE_SIZES.map((size) => {
    if (size === 'display') return { size, width: own.width, height: own.height };
    const [width, height] = SCREENS[size];
    return own.height > own.width ? { size, width: height, height: width } : { size, width, height };
  });
}

/** `3840 × 2160`. */
export function pixelsText(choice: { width: number; height: number }): string {
  return `${choice.width} × ${choice.height}`;
}

// The calls to the core -------------------------------------------------------------------------------------------------------------

/** Why the core refused something of the page, as a word: the page turns it into a sentence. */
export type Refusal = 'busy' | 'safe' | 'nothing' | 'failed';

/** The word for a code the core refuses with (`wallpaper:busy`, `wallpaper:safe`, `wallpaper:no-record`, and any other). */
export function refusalOf(error: unknown): Refusal {
  const code = (error instanceof Error ? error.message : String(error)).trim();
  if (code === 'wallpaper:busy') return 'busy';
  if (code === 'wallpaper:safe') return 'safe';
  if (code === 'wallpaper:no-record') return 'nothing';
  return 'failed';
}

async function ask(command: string, args: Record<string, unknown> = {}): Promise<Refusal | null> {
  try {
    await bridge().invoke(command, args);
    return null;
  } catch (error) {
    return refusalOf(error);
  }
}

/** Starts writing a copy. The progress comes with `wallpaper://changed`. Null when it began, else why not. */
export const saveCopy = (size: WallpaperSaveSize): Promise<Refusal | null> => ask('save_wallpaper', { size });
/** Stops the copy that is being written; nothing is left of it. */
export const stopSaving = (): Promise<Refusal | null> => ask('save_wallpaper', { size: null });
/** Puts back the wallpaper that was there before WowOS's. Null when it was started (the answer comes with `wallpaper://changed`), else why not. */
export const putBack = (): Promise<Refusal | null> => ask('restore_wallpaper');
/** Shows the file saved last in its folder. */
export const showSaved = (): Promise<Refusal | null> => ask('show_saved_wallpaper');

/**
 * What came of the button that has the person choose a folder of their own pictures: `chosen` (the folder is kept and the wallpaper is its slideshow),
 * `cancelled` (the person closed Windows' window), `busy` (a window of the kind is open already), `failed` (the folder could not be used, or the call
 * did not work). Windows' own window is the core's (`choose_pictures` of `src-tauri/src/settings_file.rs`), and the page never learns where the folder is.
 */
export type Chosen = 'chosen' | 'cancelled' | 'busy' | 'failed';

export async function choosePictures(): Promise<Chosen> {
  try {
    const done = await bridge().invoke<ChooseDone>('choose_pictures');
    return done.did === 'chosen' ? 'chosen' : 'cancelled';
  } catch (error) {
    return (error instanceof Error ? error.message : String(error)).trim() === 'busy' ? 'busy' : 'failed';
  }
}

export const CHANGED = 'wallpaper://changed';

/** What the core says the page shows now, or nothing when it cannot answer. */
export async function askWallpaper(): Promise<WallpaperInfo | null> {
  try {
    return await bridge().invoke<WallpaperInfo>('wallpaper_info');
  } catch {
    return null;
  }
}

/**
 * Asks the core for what the page shows and goes on telling it whenever that changes (the whole of it each time). Returns the function that stops
 * listening. A core that cannot answer leaves the page as it was, without a word: the rows then wait, and the settings go on working.
 */
export function learnWallpaper(told: (info: WallpaperInfo) => void): () => void {
  const b = bridge();
  let live = true;
  // What came by the event is newer than the answer to a question asked before it, so the answer is dropped if an event got in first.
  let heard = false;
  const stop = b.listen<WallpaperInfo>(CHANGED, (info) => {
    heard = true;
    if (live) told(info);
  });
  void askWallpaper().then((info) => {
    if (live && !heard && info) told(info);
  });
  return () => {
    live = false;
    void stop.then((off) => off());
  };
}
