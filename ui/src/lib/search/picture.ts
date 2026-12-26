// Search in small, for the top of its page in Settings: where the box lies on the main display with what the person has chosen (its size, where it
// opens, how many rows and whether the preview stands beside the list), as numbers for a drawing. It is worked out with `searchBox`, the function that
// the core's window is held to, and with the sizes that the page itself draws with (`SIZES`, `TYPE`), so the picture shows what Search will do and not
// what a second set of sums would say.

import { stripOf } from '../grid/picture';
import type { DisplayInfo, Rect, SearchLook, Settings } from '../types';
import { dockTopOf, LEAST_ROWS, LIST_PAD, MOST_ROWS, PANE_WIDTH, rowsShown, SEARCH_PAD, SIZES, searchBox } from './box';

/** The display of a computer that has told us none: the stand-in's. */
const FALLBACK = { width: 1536, height: 960 };
/** How much of a row is picture, and how far its text begins from the left edge of the row, CSS pixels (`.row`, `.picture`). */
const ROW_PICTURE = 28;
const ROW_TEXT = 8 + ROW_PICTURE + 11;
/** What a row keeps free at the right of its name for the label of its kind, CSS pixels. */
const NAME_ROOM = 90;
/** The lengths of the lines that stand for names, as shares of the room they have: not all the same, as names are not. */
const NAME_LENGTHS = [0.7, 0.5, 0.85, 0.6, 0.45, 0.78, 0.55];
/** The margin round the box in a close-up, so that its shadow has room, CSS pixels. */
const CLOSE_MARGIN = 28;
/** How wide a close-up is for its height. It is always the same, so that a card does not change its height as a row of the page is moved. */
export const CLOSE_RATIO = 1.6;

/** One row of the list: where it is and how long the line is that stands for its name. */
export interface Line {
  rect: Rect;
  /** The row Enter would take, drawn in the colour of a chosen row. */
  chosen: boolean;
  picture: Rect;
  name: Rect;
  /** The label at the right of a row ("Application"): a short line. */
  kind: Rect;
}

export interface Picture {
  /** The display in CSS pixels, which is the size of the page that Search has. */
  width: number;
  height: number;
  /** The menu bar, along the top of the display. */
  bar: Rect;
  /** The box, in CSS pixels on the display: the field, the list and, beside the list, the pane. */
  box: Rect;
  field: Rect;
  /** The pane beside the list; null for the look that has none. */
  pane: Rect | null;
  /** The rows that the list shows at the most, as many as fit in the box on this display. */
  lines: Line[];
  /** The part of the display that fills a card, always as wide for its height as `CLOSE_RATIO`: the box at its widest, with room round it. */
  close: Rect;
}

/**
 * The picture of Search on `display` with these settings. `look` draws it as the other of the two looks, which is what the two cards of the choice show:
 * the same box with and without the preview beside its list.
 */
export function pictureOf(display: DisplayInfo | undefined, settings: Pick<Settings, 'bar' | 'search' | 'dock'>, look: SearchLook = settings.search.look): Picture {
  const scale = display && display.scale > 0 ? display.scale : 1;
  const bounds = display?.bounds ?? { x: 0, y: 0, width: FALLBACK.width, height: FALLBACK.height };
  const width = Math.max(1, Math.round(bounds.width / scale));
  const height = Math.max(1, Math.round(bounds.height / scale));
  const search = { ...settings.search, look };
  const barHeight = Math.max(0, settings.bar.height);
  // The bar is on the main display, which is the one that is drawn; a display that is not at the corner of the screen has it at its own top.
  const found = searchBox(bounds, scale, bounds.y + Math.round(barHeight * scale), search);
  const sized = SIZES[search.size] ?? SIZES.usual;
  const { field, row } = sized;

  const css = (physical: number, from: number) => (physical - from) / scale;
  const boxLeft = css(found.window.x, bounds.x) + SEARCH_PAD;
  const boxTop = found.top / scale;
  // The window ends where the display does, and a dock along the bottom lies in the way: the list gives way, its rows are as many as there is room for,
  // and whole (`rowsShown`, which `Search.svelte` draws `.results` with). The dock begins where the core says it does, from the top of the window.
  const room = Math.max(0, found.window.height / scale - SEARCH_PAD * 2);
  const strip = display ? stripOf(display, settings.dock).rect : null;
  const windowTop = css(found.window.y, bounds.y);
  const dockTop = settings.dock.position === 'bottom' && strip ? dockTopOf({ ...strip, y: strip.y - windowTop }) : null;
  const rows = rowsShown({ rows: Math.max(LEAST_ROWS, Math.min(MOST_ROWS, search.rows)), row, field, windowHeight: found.window.height / scale, dockTop });
  const box: Rect = { x: boxLeft, y: boxTop, width: found.width, height: Math.min(room, field + rows * row + LIST_PAD * 2) };
  const wide = look === 'preview';
  const listWidth = found.width - (wide ? PANE_WIDTH : 0);

  const lines = Array.from({ length: rows }, (_, i): Line => {
    const rect = { x: box.x + LIST_PAD, y: box.y + field + LIST_PAD + i * row, width: listWidth - LIST_PAD * 2, height: row };
    const middle = rect.y + row / 2;
    const picture = { x: rect.x + 8, y: middle - ROW_PICTURE / 2, width: ROW_PICTURE, height: ROW_PICTURE };
    const share = NAME_LENGTHS[i % NAME_LENGTHS.length]!;
    const name = { x: rect.x + ROW_TEXT, y: middle - 3.5, width: (rect.width - ROW_TEXT - NAME_ROOM) * share, height: 7 };
    const kind = { x: rect.x + rect.width - 10 - 56, y: middle - 3, width: 56, height: 6 };
    return { rect, chosen: i === 0, picture, name, kind };
  });

  const widest = sized.width + PANE_WIDTH;
  // A close-up always has the room of the wider box, so that the two cards of the look are drawn at one scale and the preview is seen to add width.
  // The box is in the middle of the display, so the middle of the narrower box is the middle of the wider one. It begins where the box does, or higher
  // where the display ends before it: the wallpaper that is drawn is that of the display.
  const closeWidth = widest + CLOSE_MARGIN * 2;
  const closeHeight = closeWidth / CLOSE_RATIO;
  const close: Rect = {
    x: box.x + found.width / 2 - closeWidth / 2,
    y: Math.max(0, Math.min(box.y - CLOSE_MARGIN, height - closeHeight)),
    width: closeWidth,
    height: closeHeight,
  };
  return {
    width,
    height,
    bar: { x: 0, y: 0, width, height: barHeight },
    box,
    field: { x: box.x, y: box.y, width: found.width, height: Math.min(field, box.height) },
    pane: wide ? { x: box.x + listWidth, y: box.y + field, width: PANE_WIDTH, height: Math.max(0, box.height - field) } : null,
    lines,
    close,
  };
}
