// The App Switcher's page: how large the sheet is, and where the choice goes. What the choice is (`Cursor`) and which apps come in which order is the
// core's, in `crates/wowos-shell/src/switcher.rs`; this file only draws. The stand-in core needs the same move as the real one, so it is here too.

/** The icon, the room between two icons, and the room round all of them, CSS pixels. */
export const ICON = 72;
export const GAP = 12;
export const PAD = 20;
/** The tile of the chosen app reaches this far past its icon on every side. */
export const TILE_REACH = 7;
/** The name of the chosen app: the room between its icon and its line, the height of the line, and the room under it. */
export const NAME_GAP = 13;
export const NAME_HEIGHT = 18;
export const NAME_FOOT = 14;
/** The smallest an icon gets before the room between icons shrinks instead. Of a row that still does not fit, only a part is in sight at a time. */
export const SMALLEST = 28;
export const TIGHTEST = 4;
/** The sheet is at least this wide, where there is room, so that the name of an app that is alone on it can be read. */
export const LEAST_WIDTH = 240;

export interface Layout {
  icon: number;
  gap: number;
  /** How many icons are in sight: all of them, unless there are more than fit in the room at their smallest. */
  fits: number;
  /** Where the left edge of the first icon in sight is, in the sheet. */
  left: number;
  width: number;
  height: number;
}

/**
 * The sheet for `count` apps in `room` CSS pixels of width: icons of 72 pixels with 12 between them and 20 round them, or smaller icons
 * when that is wider than the room. Always one row, and never wider than the room.
 */
export function layoutSwitcher(count: number, room: number): Layout {
  const n = Math.max(1, Math.floor(count));
  const inside = room - 2 * PAD;
  let icon = ICON;
  let gap = GAP;
  const across = (many: number) => many * icon + (many - 1) * gap;
  let fits = n;
  if (across(n) > inside) {
    icon = Math.max(SMALLEST, Math.floor((inside - (n - 1) * gap) / n));
    if (across(n) > inside && n > 1) gap = Math.max(TIGHTEST, Math.floor((inside - n * icon) / (n - 1)));
    if (across(n) > inside) fits = Math.max(1, Math.floor((inside + gap) / (icon + gap)));
  }
  const width = Math.max(across(fits) + 2 * PAD, Math.min(LEAST_WIDTH, room));
  return { icon, gap, fits, left: Math.floor((width - across(fits)) / 2), width, height: PAD + icon + NAME_GAP + NAME_HEIGHT + NAME_FOOT };
}

/**
 * Which app is the first one in sight, for a row that does not fit: the row stays where it is (`before`) while the choice moves inside it, and
 * otherwise goes on by as little as brings the chosen app into sight, with the one before and the one after it. 0 when all of them fit.
 */
export function firstShown({ fits }: Layout, count: number, selected: number, before: number): number {
  const beside = fits < 3 ? 0 : 1;
  const near = Math.max(Math.min(before, selected - beside), selected + beside - fits + 1);
  return Math.max(0, Math.min(near, count - fits));
}

/** Where the left edge of an icon is, in the sheet. `at` counts from the first one in sight, here and below. */
export const iconLeft = ({ icon, gap, left }: Layout, at: number): number => left + at * (icon + gap);

/**
 * Where the left edge of the name of the app at `at` goes: its middle under the middle of the icon, held inside the sheet by the room round
 * the icons so that a long name never reaches past the glass.
 */
export function nameLeft(layout: Layout, at: number, nameWidth: number): number {
  const middle = iconLeft(layout, at) + layout.icon / 2;
  const widest = layout.width - 2 * PAD;
  const width = Math.min(nameWidth, widest);
  return Math.min(Math.max(middle - width / 2, PAD), layout.width - PAD - width);
}

/**
 * Moves the choice among `count` apps as the core does (`Cursor` in `wowos-shell`): a new press of Tab goes round at either end, and a key
 * that is held stops there.
 */
export function moveOn(count: number, at: number, back: boolean, held: boolean): number {
  const last = Math.max(0, count - 1);
  if (!back) return at >= last ? (held ? last : 0) : at + 1;
  return at <= 0 ? (held ? 0 : last) : at - 1;
}
