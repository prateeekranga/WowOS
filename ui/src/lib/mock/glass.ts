import { holdFor, type Hold } from '../glass/limit';
import type { Surface } from '../glass/steps';
import type { Appearance, Pane, Rect, Scheme, Settings } from '../types';

// The sums of the glass of the stage: which part of which copy of the wallpaper a piece of glass is cut from, at what size, held how, and written as what.
// The real core makes the same pictures (`src-tauri/src/glass.rs`, `crates/wowos-shell/src/wallpaper.rs`); the drawing itself stays in `Stage.svelte`.

/**
 * The copy that frosted glass is cut from, and that the text colour of the bar and the dock is judged on, whatever the kind of glass: a quarter of
 * the stage in CSS pixels, blurred hard. These numbers are what the stage has always used.
 */
export const SOFT = { scale: 0.25, blur: 40, saturation: 1.6 } as const;

/** The filter that makes the blurred copy from a sharp one (the radius is the one of a quarter size copy, as it always was). */
export const softFilter = (): string => `blur(${Math.round(SOFT.blur * SOFT.scale)}px) saturate(${SOFT.saturation})`;

/**
 * The copy that liquid glass is cut from: half the size of the display, in its physical pixels, hardly blurred (3.2 physical pixels, which is
 * half as much in a copy of half the size) and a little more colourful. The same numbers as `CLEAR_SHRINK`, `CLEAR_SIGMA` and
 * `CLEAR_SATURATION` of `wallpaper.rs`.
 */
export const CLEAR = { shrink: 2, sigma: 3.2, saturation: 1.18 } as const;

/** The size of the clear copy of a picture of `width` by `height` physical pixels. */
export function clearSize(width: number, height: number): { width: number; height: number } {
  return { width: Math.max(1, Math.ceil(width / CLEAR.shrink)), height: Math.max(1, Math.ceil(height / CLEAR.shrink)) };
}

/**
 * The most pixels that a picture of liquid glass has, however large the glass is (`MOST_LIQUID_PIXELS` of `wallpaper.rs`, where the reason stands:
 * the graphics process of the engine keeps a large reserve for every larger one).
 */
export const MOST_LIQUID_PIXELS = 40_000;

/** A size shrunk to at most that many pixels, in the same shape, each side at least one pixel (`within` of `wallpaper.rs`). */
function within(width: number, height: number): { width: number; height: number } {
  const pixels = width * height;
  if (pixels <= MOST_LIQUID_PIXELS) return { width, height };
  const shrink = Math.sqrt(MOST_LIQUID_PIXELS / pixels);
  return { width: Math.max(1, Math.floor(width * shrink)), height: Math.max(1, Math.floor(height * shrink)) };
}

/** The filter that makes the clear copy from a sharp one of its own size. */
export const clearFilter = (): string => `blur(${CLEAR.sigma / CLEAR.shrink}px) saturate(${CLEAR.saturation})`;

/** The saturation alone: the sharp copy under the clear one, so that its faded edges have the same colours under them. */
export const clearUnder = (): string => `saturate(${CLEAR.saturation})`;

/** How many pixels of each copy there are for a CSS pixel of the stage: the blurred copy has a fixed share of it, the clear one half the physical pixels. */
export interface Scales {
  soft: number;
  clear: number;
}

/** The scales for a wallpaper of `wallWidth` physical pixels across a stage that is `cssWidth` CSS pixels wide. */
export function scalesOf(wallWidth: number, cssWidth: number): Scales {
  return { soft: SOFT.scale, clear: cssWidth > 0 ? wallWidth / cssWidth / CLEAR.shrink : SOFT.scale };
}

/** Where the picture is cut from: the blurred copy, or the clear one. */
export type Copy = 'blurred' | 'clear';

/**
 * Which piece of glass a picture is for. The three that have a tint of their own are those of `glass_steps.json`; the App Grid and the view of all
 * windows (`grid`) are always frosted and have no limit: they are cut from the blurred copy as they always were.
 */
export type Place = Surface | 'grid';

/** What to cut and how to write it. */
export interface Cut {
  copy: Copy;
  /** The part of the copy, in its own pixels (not whole numbers when the stage is at a scale such as 1.25). */
  source: Rect;
  /** The size of the picture that is made of it, whole pixels, at least one. */
  width: number;
  height: number;
  /** What the picture is held under before it is written, or null where the glass is not held (frosted at the standard step and denser). */
  hold: Hold | null;
  /** JPEG as the stage always wrote it, unless the limit has to hold or the copy is the clear one: JPEG can put a pixel back over the limit. */
  type: 'image/jpeg' | 'image/png';
}

/**
 * The cut for the glass of `pane` on `place`, over `rect` (CSS pixels of the stage), or null for solid glass, which has no picture.
 * Liquid glass is cut from the clear copy, with at most `MOST_LIQUID_PIXELS`, and held under the limit of its strength; frosted glass from the blurred copy,
 * held only where the table has a limit (clear and thin), so that the standard step stays what it was to the pixel.
 */
export function planCut(pane: Pane, place: Place, rect: Rect, scales: Scales): Cut | null {
  if (pane.step === 'solid') return null;
  if (place === 'grid' || pane.material === 'frosted') return cutOf('blurred', rect, scales, place === 'grid' ? null : holdFor(pane, place));
  return cutOf('clear', rect, scales, holdFor(pane, place));
}

/** What the text colour of a strip is judged on, and what the App Grid and the view of all windows are cut from: the blurred copy, as it is, in JPEG. */
export function judgingCut(rect: Rect, scales: Scales): Cut {
  return cutOf('blurred', rect, scales, null);
}

function cutOf(copy: Copy, rect: Rect, scales: Scales, hold: Hold | null): Cut {
  const scale = copy === 'clear' ? scales.clear : scales.soft;
  const width = Math.max(1, Math.round(rect.width * scale));
  const height = Math.max(1, Math.round(rect.height * scale));
  return {
    copy,
    source: { x: rect.x * scale, y: rect.y * scale, width: rect.width * scale, height: rect.height * scale },
    ...(copy === 'clear' ? within(width, height) : { width, height }),
    hold,
    type: hold || copy === 'clear' ? 'image/png' : 'image/jpeg',
  };
}

/** The text colour that a picture of this average brightness (0 to 1) takes: dark glass, light text, until the picture is bright. */
export const judged = (brightness: number): Scheme => (brightness > 0.62 ? 'light' : 'dark');

/** The strip along the top that a menu bar of this height has glass in, over the whole width of the stage. */
export const barStrip = (width: number, height: number): Rect => ({ x: 0, y: 0, width, height });

/** The part of the dock's frame that its shelf is about over, and so what its text colour is judged on: the middle half of the strip at its edge. */
export function shelfZone(frame: Rect, edge: 'bottom' | 'left' | 'right'): Rect {
  const { x, y, width, height } = frame;
  return edge === 'bottom'
    ? { x: width * 0.25, y: y + height - 72, width: width * 0.5, height: 66 }
    : { x: edge === 'left' ? 6 : x + width - 72, y: y + height * 0.25, width: 66, height: height * 0.5 };
}

/**
 * What the pictures of the bar and the dock depend on besides the wallpaper and where the strips lie: the kind and the strength of the glass,
 * the text colour that was chosen, the bar's and the dock's own strengths, the theme (a solid strip follows it) and Windows' transparency. A change
 * of any of these cuts the strips again, once; of the accent or the motion, nothing.
 */
export function stripInputs(settings: Settings, appearance: Pick<Appearance, 'theme' | 'reduceTransparency'>): unknown[] {
  const { material, glass, text } = settings.appearance;
  return [material, glass, text, settings.bar.glass, settings.dock.glass, appearance.theme, appearance.reduceTransparency];
}

/** A fixed run of numbers from 0 up to but not including 1 for a seed, so that a picture that is made of chance is the same every time. */
export function seeded(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
