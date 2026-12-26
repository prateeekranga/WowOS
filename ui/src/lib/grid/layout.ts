// The App Grid's arithmetic: how many icons fit, how they split into pages, and where the arrow
// keys lead.

import type { GridFrame, GridSize, Rect } from '../types';

export interface GridShape {
  columns: number;
  rows: number;
  perPage: number;
  /** Icon size, CSS pixels. */
  icon: number;
  /** Size of one cell, CSS pixels: the icon, its name, and the space around them. */
  cellWidth: number;
  cellHeight: number;
  /** Each icon carries its name. Without, the name shows only for the icon that is pointed at or picked. */
  names: boolean;
}

/** What the person has asked of the grid (`appGrid.size`, `columns`, `rows` and `names`). */
export interface GridWishes {
  size: GridSize;
  /** 0 for as many as fit, else 4 to 10. */
  columns: number;
  /** 0 for as many as fit, else 2 to 7. */
  rows: number;
  names: boolean;
}

/** What a person who has asked for nothing gets: the grid as it was before there was a choice. */
export const USUAL_GRID: GridWishes = { size: 'usual', columns: 0, rows: 0, names: true };

/** How much larger or smaller than the icon that the display gets by itself each size is. */
const TIMES: Record<GridSize, number> = { small: 0.78, usual: 1, large: 1.25, largest: 1.5 };

/** No icon is made smaller than this, whatever number of them was asked for. */
export const SMALLEST_ICON = 40;
/** The most that the cells of a chosen number of columns or rows are stretched to fill the room. */
const STRETCH = 1.35;
/** The room an icon keeps to the sides of it and below it, with and without its name; a chosen number may squeeze them down to `LEAST_*`. */
const BESIDE = { names: 68, bare: 44 };
const BELOW = { names: 62, bare: 40 };
const LEAST_BESIDE = 24;
const LEAST_BELOW = 40;

/** The size of the icon by the size of the room and by what was asked of it across, before its height has a say. */
function iconAcross(width: number, height: number, wishes: GridWishes): number {
  // Smaller icons on small displays, so that a useful number still fit.
  const usual = width < 1100 || height < 520 ? 56 : width < 1700 ? 72 : 84;
  const icon = Math.round(usual * TIMES[wishes.size]);
  const columns = Math.floor(wishes.columns);
  return Math.max(SMALLEST_ICON, columns >= 1 ? Math.min(icon, Math.floor(width / columns) - LEAST_BESIDE) : icon);
}

/** The height that one whole row has in a room: with the space that it has by itself, or, where the person chose how many there are, squeezed. */
function rowHeight(width: number, height: number, wishes: GridWishes): number {
  if (Math.floor(wishes.rows) >= 1) return SMALLEST_ICON + LEAST_BELOW;
  return iconAcross(width, height, wishes) + (wishes.names ? BELOW.names : BELOW.bare);
}

/**
 * Fits a grid into an area of `width` by `height` CSS pixels.
 *
 * Left to itself it takes as many columns and rows as fit, at most 8 by 6 (10 by 7 with small icons). A number that the person chose stands:
 * the cells are stretched (to 1.35 times what they are) or squeezed (to the icon and 24 pixels at the sides, and 40 below it) until it fits, then
 * the icon is made smaller, down to 40 pixels, and only a display that cannot hold even that has fewer. No cell is ever cut off: where not even one
 * row has its height, its icon is made smaller as well, for as long as that helps.
 */
export function gridShape(width: number, height: number, wishes: GridWishes = USUAL_GRID): GridShape {
  const { names } = wishes;
  const beside = names ? BESIDE.names : BESIDE.bare;
  const below = names ? BELOW.names : BELOW.bare;
  const small = wishes.size === 'small';
  const chosenColumns = Math.floor(wishes.columns) >= 1 ? Math.floor(wishes.columns) : 0;
  const chosenRows = Math.floor(wishes.rows) >= 1 ? Math.floor(wishes.rows) : 0;

  // Without a chosen number there is one row at least, and it is to be whole.
  const icon = Math.max(SMALLEST_ICON, Math.min(iconAcross(width, height, wishes), Math.floor(height / (chosenRows || 1)) - LEAST_BELOW));

  let columns: number;
  let cellWidth: number;
  if (chosenColumns) {
    columns = Math.max(1, Math.min(chosenColumns, Math.floor(width / (icon + LEAST_BESIDE))));
    cellWidth = Math.floor(Math.min(width / columns, (icon + beside) * STRETCH));
  } else {
    cellWidth = icon + beside;
    columns = Math.max(3, Math.min(small ? 10 : 8, Math.floor(width / cellWidth)));
  }

  let rows: number;
  let cellHeight: number;
  if (chosenRows) {
    rows = Math.max(1, Math.min(chosenRows, Math.floor(height / (icon + LEAST_BELOW))));
    cellHeight = Math.floor(Math.min(height / rows, (icon + below) * STRETCH));
  } else {
    // The icon and its name need 40 of the 62. Two rows come that much closer together where a display is too low for them, and so does the only one.
    const roomy = icon + below;
    const closer = height >= (icon + LEAST_BELOW) * 2 ? Math.floor(height / 2) : Math.max(icon + LEAST_BELOW, Math.floor(height));
    cellHeight = height < roomy * 2 ? Math.min(roomy, closer) : roomy;
    rows = Math.max(1, Math.min(small ? 7 : 6, Math.floor(height / cellHeight)));
  }
  return { columns, rows, perPage: columns * rows, icon, cellWidth, cellHeight, names };
}

/** Splits a list into pages. There is always at least one page, even with nothing to show. */
export function paginate<T>(items: readonly T[], perPage: number): T[][] {
  const size = Math.max(1, Math.floor(perPage));
  const out: T[][] = [];
  for (let i = 0; i < items.length; i += size) out.push(items.slice(i, i + size));
  return out.length > 0 ? out : [[]];
}

export type Step = 'left' | 'right' | 'up' | 'down' | 'first' | 'last';

/**
 * Where the selection goes from `index` among `count` items laid out `columns` wide and
 * `perPage` to a page. Left and right run through the whole list, so they cross pages; up and
 * down stay on the page.
 */
export function step(index: number, count: number, columns: number, perPage: number, how: Step): number {
  if (count <= 0) return -1;
  if (index < 0) return how === 'left' || how === 'up' || how === 'last' ? count - 1 : 0;
  const pageStart = Math.floor(index / perPage) * perPage;
  const pageEnd = Math.min(count, pageStart + perPage) - 1;
  switch (how) {
    case 'left':
      return Math.max(0, index - 1);
    case 'right':
      return Math.min(count - 1, index + 1);
    case 'up':
      return index - columns >= pageStart ? index - columns : index;
    case 'down':
      // From a full row onto a short last row: land on its last icon.
      if (index + columns <= pageEnd) return index + columns;
      return Math.floor((index - pageStart) / columns) < Math.floor((pageEnd - pageStart) / columns) ? pageEnd : index;
    case 'first':
      return 0;
    case 'last':
      return count - 1;
  }
}

/** The space above the icon in its cell, CSS pixels. */
export const CELL_TOP = 12;

/** Where the cell of the item `index` is on its page, CSS pixels from the corner of the cells. */
export function cellAt(index: number, shape: GridShape): { x: number; y: number } {
  const on = index % shape.perPage;
  return { x: (on % shape.columns) * shape.cellWidth, y: Math.floor(on / shape.columns) * shape.cellHeight };
}

/** The shape of an open folder with `count` apps. It is smaller than the grid, so that it is seen to lie on it. */
export function folderShape(count: number, grid: GridShape): GridShape {
  const most = Math.max(3, Math.min(6, grid.columns - 2));
  // Wider than high, as the display is, for as long as there is room.
  const columns = Math.max(1, Math.min(most, count, Math.ceil(Math.sqrt(count * 1.8))));
  const rows = Math.max(1, Math.min(grid.rows - 1, Math.ceil(count / columns)));
  return { ...grid, columns, rows, perPage: columns * rows };
}

/** What letting go of an icon would do: it gets the place `at`, or goes into what is at the place `into`. */
export type Aim = { at: number } | { into: number };

/**
 * Where an icon that is held would go. `x` and `y` are its middle, CSS pixels from the corner of the cells of page `page`.
 *
 * All `count` items are laid out with a free place for the one that is held, which has the number `held`. Over the middle of another icon it
 * goes into that one, if `takes` says that it may. Beside an icon it goes to that side of it. Where there is no icon it goes to the end. The
 * answer stays the same once the others have made room for it, so nothing moves to and fro under a pointer that rests.
 */
export function aim(x: number, y: number, shape: GridShape, page: number, count: number, held: number, takes: (index: number) => boolean): Aim {
  const column = Math.max(0, Math.min(shape.columns - 1, Math.floor(x / shape.cellWidth)));
  const row = Math.max(0, Math.min(shape.rows - 1, Math.floor(y / shape.cellHeight)));
  const over = page * shape.perPage + row * shape.columns + column;
  if (over >= count) return { at: count - 1 };
  if (over === held) return { at: held };
  const across = x - (column + 0.5) * shape.cellWidth;
  const down = y - row * shape.cellHeight - CELL_TOP - shape.icon / 2;
  if (Math.abs(across) <= shape.icon * 0.38 && Math.abs(down) <= shape.icon * 0.5 && takes(over)) return { into: over };
  // Its number among the others, which is the place in front of it.
  const other = over > held ? over - 1 : over;
  return { at: across < 0 ? other : other + 1 };
}

/** Which way to turn the page while an icon is held at the edge of an area that is `width` wide: back, on, or not. */
export function edgeTurn(x: number, width: number, margin: number): -1 | 0 | 1 {
  return x < margin ? -1 : x > width - margin ? 1 : 0;
}

// Where the grid lies on the page --------------------------------------------------------------------------------------------------------

/** What the dock takes of the page at each side, CSS pixels (`takenBy` in `dock.ts`). */
export interface Taken {
  left: number;
  right: number;
  bottom: number;
}

/** Room at the top of a grid that fills the display, for the filter field. */
export const TOP = 108;
/** Room below the icons for the page dots. */
export const DOTS = 52;
/** Room between the dots and the edge of the display when the dock is not there, and between the icons and a dock beside them. */
export const EDGE = 14;

/** The sheet of a grid that stands in a window: the most it is, the room it leaves around it, and what lies in it above and below the icons and at their sides. */
export const SHEET_MOST = { width: 1080, height: 760 };
export const SHEET_MARGIN = 40;
/** The least of that room: on a display so low that not one row of icons would be whole, the sheet comes nearer to the edges. */
export const SHEET_LEAST_MARGIN = 8;
export const SHEET_TOP = 82;
export const SHEET_DOTS = 50;
export const SHEET_SIDE = 28;
/** From the top of the sheet to the top of its filter field. */
const SHEET_FIND = 22;
/** From the top of the display to the top of the filter field of a grid that fills it. */
const FIND = 44;

/** Where everything of the grid lies on the page: its page and the dock decide, the choices of the person fix the rest. CSS pixels from its corner. */
export interface GridLayout {
  shape: GridShape;
  /** The sheet that the grid stands on, or null where it fills the display. */
  sheet: Rect | null;
  /** The strip in which the pages slide: the pages beyond it are cut off. */
  strip: { x: number; width: number };
  /** From the top of the page to the top of the room of the icons, and from its bottom to the bottom of that room. */
  top: number;
  bottom: number;
  /** The height of that room. */
  deep: number;
  /** The middle of the icons across the page, and the top of the filter field. */
  centre: number;
  find: number;
  /** Where an icon that is held at the edge turns the page: the strip it may go in. */
  turn: { x: number; width: number };
}

/**
 * Lays the grid out on a page of `width` by `height`. `taken` is what the dock keeps for itself. A grid that fills the display lies as it always
 * did: the icons in the middle of the page, with room for the filter field above them and for the dots below. In a window, a sheet of at most 1080
 * by 760 stands in the middle of the room that the dock leaves, and all of it, the field and the dots too, lies in the sheet. It keeps 40 pixels
 * around it, and less only on a display that would then be too low for one row of icons.
 */
export function layOut(width: number, height: number, taken: Taken, frame: GridFrame, wishes: GridWishes = USUAL_GRID): GridLayout {
  if (frame === 'window') {
    const room = { width: width - taken.left - taken.right, height: height - taken.bottom };
    const wide = (margin: number) => Math.max(0, Math.min(SHEET_MOST.width, room.width - margin * 2));
    const icons = room.height - SHEET_TOP - SHEET_DOTS;
    const row = rowHeight(Math.max(0, wide(SHEET_MARGIN) - SHEET_SIDE * 2), icons - SHEET_MARGIN * 2, wishes);
    const margin = Math.max(SHEET_LEAST_MARGIN, Math.min(SHEET_MARGIN, (icons - row) / 2));
    const w = wide(margin);
    const h = Math.max(0, Math.min(SHEET_MOST.height, room.height - margin * 2));
    const sheet = { x: Math.floor(taken.left + (room.width - w) / 2), y: Math.floor((room.height - h) / 2), width: Math.floor(w), height: Math.floor(h) };
    const deep = Math.max(0, sheet.height - SHEET_TOP - SHEET_DOTS);
    const shape = gridShape(Math.max(0, sheet.width - SHEET_SIDE * 2), deep, wishes);
    return {
      shape,
      sheet,
      strip: { x: sheet.x, width: sheet.width },
      top: sheet.y + SHEET_TOP,
      bottom: height - (sheet.y + sheet.height - SHEET_DOTS),
      deep,
      centre: sheet.x + sheet.width / 2,
      find: sheet.y + SHEET_FIND,
      turn: { x: sheet.x, width: sheet.width },
    };
  }
  // A dock at a side takes as much from the other side, so that the icons stay in the middle.
  const aside = Math.max(taken.left, taken.right);
  const across = Math.min(width * 0.88, aside > 0 ? width - (aside + EDGE) * 2 : width);
  const bottom = (taken.bottom || EDGE) + DOTS;
  const deep = Math.max(0, height - TOP - bottom);
  return {
    shape: gridShape(across, deep, wishes),
    sheet: null,
    strip: { x: 0, width },
    top: TOP,
    bottom,
    deep,
    centre: width / 2,
    find: FIND,
    turn: { x: taken.left, width: width - taken.left - taken.right },
  };
}
