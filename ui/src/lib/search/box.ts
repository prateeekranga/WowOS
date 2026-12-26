// Search's box and window on a display, for what the settings ask of its size, place, rows and look. The core works the same sums out
// (`search_box` in `crates/wowos-shell/src/layout.rs`) and the tests of both languages read one table of cases (`search_box_cases.json`), so
// the window the core puts up and the box the page draws in it cannot drift apart. The stage, which has no core, uses this to place its own.

import type { Rect, SearchSize, Settings } from '../types';

/** Room around the box for its shadow, CSS pixels. */
export const SEARCH_PAD = 28;
/** How far under the menu bar the box sits where it is asked to, CSS pixels. */
const UNDER_BAR = 12;
/** How far down the display the box begins in the two places that are a share of its height. */
const HIGH = 0.19;
const MIDDLE = 0.36;
/** What the preview beside the list adds to the width of the box, CSS pixels. */
const PREVIEW = 300;
/** Room under the last row of the list, CSS pixels. */
const FOOT = 24;

/** The width of the box, the height of its field and the height of a row, CSS pixels, for each size. */
export const SIZES: Readonly<Record<SearchSize, { width: number; field: number; row: number }>> = {
  small: { width: 560, field: 48, row: 38 },
  usual: { width: 680, field: 56, row: 44 },
  large: { width: 820, field: 64, row: 50 },
};

/**
 * What is drawn at each size besides the field and the rows, CSS pixels: the text of the field and its symbol, the name in a row and the quieter text
 * beside or under it, the label at the right, a sum, the picture of a row and the symbol that stands in for one. `usual` is what Search always drew,
 * so a person who changes nothing sees nothing change.
 */
export const TYPE: Readonly<Record<SearchSize, { input: number; mark: number; title: number; aside: number; kind: number; sum: number; picture: number; symbol: number }>> = {
  small: { input: 19, mark: 19, title: 13.5, aside: 11.5, kind: 11, sum: 17, picture: 24, symbol: 22 },
  usual: { input: 22, mark: 22, title: 14.5, aside: 12.5, kind: 12, sum: 19, picture: 28, symbol: 26 },
  large: { input: 25, mark: 25, title: 16, aside: 13.5, kind: 13, sum: 22, picture: 32, symbol: 30 },
};

/** How wide the pane beside the list is, CSS pixels: what `look: preview` adds to the width of the box. */
export const PANE_WIDTH = PREVIEW;

export const LEAST_ROWS = 6;
export const MOST_ROWS = 12;

export interface SearchBox {
  /** The window: the box and the room around it for its shadow, cut to the display, in the pixels `bounds` is in. Its list is as long as there is room for. */
  window: Rect;
  /** The box that the settings ask for, CSS pixels, before a display that is too small cuts it. */
  width: number;
  height: number;
  /** How far from the top of the display the box begins, in the pixels `bounds` is in. */
  top: number;
}

/** A length in CSS pixels in the pixels of a display at `scale`, rounded as the browser lays out. */
const px = (css: number, scale: number) => Math.round(css * scale);

/**
 * Search's box and window on the display `bounds` (physical pixels on the virtual screen) that is at `scale`. `barBottom` is where the menu bar on
 * that display ends, in the same pixels; a display without a bar has none, and is as if its bar had no height.
 */
export function searchBox(
  bounds: Rect,
  scale: number,
  barBottom: number | null,
  search: Pick<Settings['search'], 'size' | 'place' | 'rows' | 'look'>,
): SearchBox {
  const { width: base, field, row } = SIZES[search.size] ?? SIZES.usual;
  const width = base + (search.look === 'preview' ? PREVIEW : 0);
  const height = field + Math.max(LEAST_ROWS, Math.min(MOST_ROWS, search.rows)) * row + FOOT;
  const share = (part: number) => bounds.y + Math.round(bounds.height * part);
  const wanted =
    search.place === 'bar' ? (barBottom ?? bounds.y) + px(UNDER_BAR, scale) : search.place === 'middle' ? share(MIDDLE) : share(HIGH);
  // The window does not begin above the display, where the one above may be: on a display without a bar the box is not as near its top.
  const top = Math.max(bounds.y, wanted - px(SEARCH_PAD, scale));
  // Not beyond the display, where the next one may be.
  const windowWidth = Math.min(px(width + SEARCH_PAD * 2, scale), bounds.width);
  const windowHeight = Math.min(px(height + SEARCH_PAD * 2, scale), bounds.y + bounds.height - top);
  return {
    window: { x: bounds.x + Math.trunc((bounds.width - windowWidth) / 2), y: top, width: windowWidth, height: windowHeight },
    width,
    height,
    top: top + px(SEARCH_PAD, scale) - bounds.y,
  };
}

// The list in the box ------------------------------------------------------------------------------------------------------------------------------

/** The padding of the list round its rows, CSS pixels (`.results` in `Search.svelte`). */
export const LIST_PAD = 6;
/** How far above the dock the box ends where the dock is in its way, CSS pixels: air for the shadow, so that the glass does not seem to rest on the shelf. */
export const DOCK_GAP = 12;

/**
 * Where the dock begins, from the top of Search's window, in CSS pixels: only a dock along the bottom of the display is in the way of a box that grows
 * downwards. `strip` is what `surface://show` says (the strip the dock keeps for itself, from the corner of the window); a dock at a side, one that keeps
 * nothing (it hides itself) and a message without one give null.
 */
export function dockTopOf(strip: Rect | null | undefined): number | null {
  if (!strip || ![strip.x, strip.y, strip.width, strip.height].every(Number.isFinite)) return null;
  return strip.height > 0 && strip.width > strip.height ? strip.y : null;
}

/** What decides how many rows of the list can be seen: what the settings ask for, the height of the window and where the dock begins (null: not known, or none). */
export interface ListRoom {
  rows: number;
  row: number;
  field: number;
  windowHeight: number | null;
  dockTop: number | null;
}

/**
 * How many rows of the list are shown, all of them whole: as many as the settings ask for, or as fit above the end of the window (which the core cuts to its
 * display) and above the dock, whichever is less; the rest is reached by scrolling. Never fewer than one, so that the list is not a line.
 */
export function rowsShown(asked: ListRoom): number {
  return Math.max(1, Math.min(asked.rows, Math.floor(roomForRows(asked) / asked.row)));
}

/** How much room there is for rows above the end of the window and above the dock, CSS pixels. */
function roomForRows({ field, windowHeight, dockTop }: ListRoom): number {
  const lowest = Math.min(windowHeight !== null && Number.isFinite(windowHeight) ? windowHeight - SEARCH_PAD : Infinity, dockTop !== null ? dockTop - DOCK_GAP : Infinity);
  return lowest - SEARCH_PAD - field - LIST_PAD * 2;
}

/** A line of words between the rows: the heading over the files or over what is opened often, or what there is to say in place of files. */
export interface ListLine {
  /** The row it stands over, counted from 0. */
  over: number;
  height: number;
}

/** How high such a line is, CSS pixels, where the quieter text of a row is `aside` large (`.heading` and `.note` in `Search.svelte`). */
export const lineHeight = (is: 'heading' | 'note', aside: number): number => (is === 'heading' ? 8 + 3 + (aside - 1) * 1.3 : 8 + 6 + aside * 1.3);

/**
 * The height that the list may be, CSS pixels: its rows, whole, and the padding round them. A line between the rows takes its own height from the room, so
 * that the last row is whole then too; where it would be the last thing to be seen, the list ends above it.
 */
export function listHeight(asked: ListRoom, line: ListLine | null = null): number {
  const rows = rowsShown(asked);
  const plain = rows * asked.row;
  if (!line || line.over >= rows) return plain + LIST_PAD * 2;
  const under = Math.floor((Math.min(asked.rows * asked.row, roomForRows(asked)) - line.height) / asked.row);
  return (under > line.over ? under * asked.row + line.height : Math.max(1, line.over) * asked.row) + LIST_PAD * 2;
}
