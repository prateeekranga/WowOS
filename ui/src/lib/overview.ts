import type { Rect } from './types';

// How the view of all windows is laid out: every window as a picture, smaller than it is, none over another, and about where it is on
// the display: what is high up comes into an upper row, and in a row the windows are in their order from left to right. Below each
// picture is a line with the window's title. Windows draws the pictures itself, over whatever the page has there
// (`src-tauri/src/overview.rs`), so nothing else may be in those places. Lengths are CSS pixels, from the corner of the page.

/** Space between two pictures in a row. */
export const GAP = 32;
/** The line with the title below a picture, with the space above it. */
export const LABEL = 36;
/** Space between two rows, from the titles of one to the pictures of the next. */
export const ROW_GAP = 20;
/** The least room a window has in its row, so that something of its title can be read. */
export const LEAST = 120;
/** The largest a window is drawn: a little smaller than it is, so that it is seen to be a picture of it. */
export const MOST = 0.85;
/** A small window is drawn less small than a large one, up to so many times. */
const LIFT = 1.8;
/** The size of a window without a picture. The icon of its app is shown instead. */
const NO_PICTURE = { width: 320, height: 200 };

/** Where the windows go. */
export interface Spread {
  /** Where the picture of each goes, in the order in which they were given. */
  places: Rect[];
  /** Which of them each row has, from left to right. */
  rows: number[][];
}

interface Size {
  width: number;
  height: number;
}

/** Puts things of these lengths into at most `count` rows, in their order, with the longest row as short as it can be. */
function inRows(lengths: readonly number[], count: number): number[][] {
  const fill = (limit: number) => {
    const rows: number[][] = [];
    let length = 0;
    lengths.forEach((one, i) => {
      const row = rows.at(-1);
      if (row && length + GAP + one <= limit) {
        row.push(i);
        length += GAP + one;
      } else {
        rows.push([i]);
        length = one;
      }
    });
    return rows;
  };
  let [low, high] = [Math.max(0, ...lengths) - 1, lengths.reduce((sum, one) => sum + one + GAP, 0)];
  let rows = fill(high);
  while (high - low > 1) {
    const middle = (low + high) / 2;
    const tried = fill(middle);
    if (tried.length > count) low = middle;
    else [rows, high] = [tried, middle];
  }
  return rows;
}

/**
 * Lays the windows out.
 *
 * @param windows where each is on the display, the one in front first. One that is 0 by 0 has no picture.
 * @param area the part of the page they may use
 * @param ratio device pixels per CSS pixel: everything is put on whole device pixels, as the pictures are
 */
export function spread(windows: readonly Rect[], area: Rect, ratio = 1): Spread {
  if (windows.length === 0) return { places: [], rows: [] };
  const sizes = windows.map(({ width, height }): Size => (width > 0 && height > 0 ? { width, height } : NO_PICTURE));
  const lifts = sizes.map(({ width, height }) => Math.min(LIFT, Math.max(width / area.width, height / area.height, 0.01) ** -0.35)).map((lift) => Math.max(1, lift));
  const middles = windows.map(({ x, y, width, height }) => ({ x: x + width / 2, y: y + height / 2 }));
  /** A window as it is drawn at this measure: the more windows there are, the smaller. */
  const drawn = (i: number, measure: number): Size => {
    const scale = Math.min(MOST, measure * lifts[i]!);
    return { width: sizes[i]!.width * scale, height: sizes[i]!.height * scale };
  };
  const cell = (i: number, measure: number) => Math.max(LEAST, drawn(i, measure).width);
  const lengthOf = (row: readonly number[], measure: number) => row.reduce((sum, i) => sum + cell(i, measure), GAP * (row.length - 1));
  const depthOf = (row: readonly number[], measure: number) => Math.max(...row.map((i) => drawn(i, measure).height)) + LABEL;
  const totalOf = (rows: readonly number[][], measure: number) => rows.reduce((sum, row) => sum + depthOf(row, measure), ROW_GAP * (rows.length - 1));
  const fits = (rows: readonly number[][], measure: number) => rows.every((row) => lengthOf(row, measure) <= area.width) && totalOf(rows, measure) <= area.height;

  // From the top to the bottom, and those that are equally high up as they were given: the one in front first.
  const down = windows.map((_, i) => i).sort((a, b) => middles[a]!.y - middles[b]!.y || a - b);
  let best = { rows: [down], measure: 0 };
  for (let count = 1; count <= windows.length; count++) {
    const wide = inRows(down.map((i) => sizes[i]!.width * lifts[i]!), count).map((row) => row.map((at) => down[at]!).sort((a, b) => middles[a]!.x - middles[b]!.x || a - b));
    let [low, high] = [0, MOST];
    if (fits(wide, high)) low = high;
    for (let i = 0; i < 24 && low < high; i++) {
      const middle = (low + high) / 2;
      if (fits(wide, middle)) low = middle;
      else high = middle;
    }
    // One more row only where that makes the pictures clearly larger.
    if (low > best.measure * 1.03) best = { rows: wide, measure: low };
  }

  const whole = (css: number) => Math.round(css * ratio) / ratio;
  const places: Rect[] = [];
  let top = area.y + Math.max(0, (area.height - totalOf(best.rows, best.measure)) / 2);
  for (const row of best.rows) {
    const deep = depthOf(row, best.measure) - LABEL;
    // They stand on one line, and so do their titles.
    const line = whole(top + deep);
    let left = area.x + (area.width - lengthOf(row, best.measure)) / 2;
    for (const i of row) {
      const size = drawn(i, best.measure);
      const [width, height] = [Math.max(1, whole(size.width)), Math.max(1, whole(size.height))];
      const across = cell(i, best.measure);
      places[i] = { x: whole(left + (across - width) / 2), y: whole(line - height), width, height };
      left += across + GAP;
    }
    top += deep + LABEL + ROW_GAP;
  }
  return { places, rows: best.rows };
}

/**
 * Which window stays chosen when others are shown than before: the same one, or the next one to it when it has gone. 0 is none.
 *
 * @param before the windows that were shown, in the order in which they are stepped through
 */
export function besideGone(before: readonly number[], now: readonly number[], chosen: number): number {
  if (now.includes(chosen)) return chosen;
  const at = before.indexOf(chosen);
  if (at < 0) return 0;
  const [earlier, later] = [before.slice(0, at).reverse(), before.slice(at + 1)];
  return [...later, ...earlier].find((id) => now.includes(id)) ?? 0;
}

export type Step = 'left' | 'right' | 'up' | 'down' | 'first' | 'last';

/** Which window the keyboard is on after a key. `from` is -1 while it is on none; the first key goes to the window in front. */
export function stepTo({ places, rows }: Spread, from: number, how: Step): number {
  const inOrder = rows.flat();
  if (inOrder.length === 0) return -1;
  if (how === 'first') return inOrder[0]!;
  if (how === 'last') return inOrder.at(-1)!;
  const at = inOrder.indexOf(from);
  if (at < 0) return 0;
  if (how === 'left' || how === 'right') return inOrder[Math.max(0, Math.min(inOrder.length - 1, at + (how === 'left' ? -1 : 1)))]!;
  const row = rows[rows.findIndex((one) => one.includes(from)) + (how === 'up' ? -1 : 1)];
  if (!row) return from;
  const middle = (i: number) => places[i]!.x + places[i]!.width / 2;
  return row.reduce((best, i) => (Math.abs(middle(i) - middle(from)) < Math.abs(middle(best) - middle(from)) ? i : best), row[0]!);
}
