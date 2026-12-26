// What gives way when the two halves of the menu bar do not fit. With more symbols at the right and a title of what plays, the halves could lie over each other;
// this says what is left out, in an order that never takes what the person pressed last: first the title of what plays (the symbol stays), then the menus of
// the app, File to Help, from Help backwards. What stays always is the logo, the name of the app (which is cut with an ellipsis when it must be), the symbols
// and the clock.

/** The least space that stays free between the left half and the right half, CSS pixels. */
export const APART = 24;

/** The widest that the title of what plays is drawn, CSS pixels. */
export const TITLE_MOST = 160;

/** What is measured: all of it in CSS pixels, as it is drawn when nothing is left out. */
export interface Room {
  /** The width of the bar inside its own padding. */
  total: number;
  /** The logo and the name of the app: the left half without its menus. */
  left: number;
  /** The width of each of the app's menus, File first, with the gap that comes before it. Empty when the person switched them off. */
  menus: readonly number[];
  /** The symbols and the clock: the right half without the title of what plays. */
  right: number;
  /** The width the title of what plays takes, 0 when none is shown. */
  title: number;
}

/** What is drawn. */
export interface Fit {
  /** The title of what plays stays next to its symbol. */
  title: boolean;
  /** How many of the app's menus are drawn, counted from File. */
  menus: number;
}

/** The sum of the first `count` widths. */
const sum = (widths: readonly number[], count: number): number => widths.slice(0, count).reduce((all, width) => all + width, 0);

/**
 * What is left out so that both halves and `APART` fit in `total`. Everything is drawn when it fits; if not, the title goes first, then the menus one by one
 * from the last. If it still does not fit, nothing more gives way here: the name of the app is shorter by its ellipsis, and a bar that is narrower than its
 * symbols and its clock is not one that can be made to fit.
 */
export function fit(room: Room): Fit {
  const needs = (title: boolean, menus: number) => room.left + sum(room.menus, menus) + room.right + (title ? room.title : 0) + APART;
  let title = room.title > 0;
  let menus = room.menus.length;
  if (needs(title, menus) <= room.total) return { title, menus };
  title = false;
  while (menus > 0 && needs(title, menus) > room.total) menus--;
  return { title, menus };
}
