// Dragging icons in the dock: where an icon would land, and what that does to the pinned apps and the kept folders.
// Pure functions, so the rules can be tested without a browser.
//
// The dock's contents are assembled by the core (`crates/wowos-shell/src/dock_model.rs`), left to
// right: Files, the App Grid, the pinned apps in the person's order, the other running apps in the
// order they appeared, a separator, the folders that the person keeps there, Downloads and the Recycle
// Bin. The apps after the App Grid can be moved, and the kept folders among themselves: the fixed items
// keep their places, and the running apps that are not pinned have no order of their own to change. So
// there are two *movable ranges*: the run of apps, in which only the pinned part is an order the person
// can edit, and the run of folders that follows the separator.
//
// The page does not draw that list as it is: WowOS's own items stand before the apps, after them or not at all (`items.ts`). So what is drawn
// and dragged is the *shown* list, in which every item says where it stands (`place`), and the rules of dragging go by that and not by where the
// App Grid's icon is. What is kept (the pinned apps and their order, the folders) is the core's, and the functions that speak of that keep
// reading the core's list.

import type { ShownPlace } from './items';

/** What this module needs to know about an item of the core's list. */
export interface CoreItem {
  id: string;
  kind: string;
  pinned?: boolean;
}

/** An item of the list that the dock shows, with the place it stands in. */
export interface DragItem extends CoreItem {
  place: ShownPlace;
}

/** Where a slot sits along the dock, in the same units as `layoutDock`. */
export interface Span {
  start: number;
  length: number;
}

/** The pointer must travel this far (CSS pixels) from where it was pressed before a press becomes a drag. */
export const DRAG_START = 5;

/**
 * How far a press must travel to become a drag. A finger or a pen moves more than a mouse does during an
 * ordinary tap, so those need twice the distance or every tap would lift an icon.
 */
export function dragThreshold(pointerType: string): number {
  return pointerType === 'mouse' ? DRAG_START : DRAG_START * 2;
}

/** The apps among which the person's order is: slot `first` up to, not including, slot `end` of the shown list. Null when there are none. */
export function movableRange(items: readonly DragItem[]): { first: number; end: number } | null {
  const first = items.findIndex((i) => i.place === 'apps');
  if (first < 0) return null;
  let end = first;
  while (end < items.length && items[end]!.place === 'apps') end++;
  return { first, end };
}

/** The apps that follow the App Grid in the core's list: the run of apps that can be moved, as `movableRange` finds it in the shown one. */
function appsAfterTheGrid(items: readonly CoreItem[]): { first: number; end: number } | null {
  const grid = items.findIndex((i) => i.kind === 'grid');
  if (grid < 0) return null;
  const first = grid + 1;
  let end = first;
  while (end < items.length && items[end]!.kind === 'app') end++;
  return end > first ? { first, end } : null;
}

/** The folders that the person keeps in the dock, as `movableRange`. */
export function folderRange(items: readonly CoreItem[]): { first: number; end: number } | null {
  const first = items.findIndex((i) => i.kind === 'folder');
  if (first < 0) return null;
  let end = first;
  while (end < items.length && items[end]!.kind === 'folder') end++;
  return { first, end };
}

/** The range in which the item in slot `index` can be moved, or null when it cannot be. */
function rangeOf(items: readonly DragItem[], index: number): { first: number; end: number } | null {
  return [movableRange(items), folderRange(items)].find((range) => range && index >= range.first && index < range.end) ?? null;
}

/** Whether this is the app in the Files place: it is always there, before the App Grid, and can neither be moved nor taken out. Of the core's list. */
export function isFixed(items: readonly CoreItem[], id: string): boolean {
  const at = items.findIndex((item) => item.kind === 'app' && item.id === id);
  return at >= 0 && at < items.findIndex((item) => item.kind === 'grid');
}

/** Whether the item in slot `index` can be picked up. */
export function canDrag(items: readonly DragItem[], index: number): boolean {
  return rangeOf(items, index) !== null;
}

export interface DropPlan {
  /**
   * What letting go would do: `move` puts the app among the pinned ones (pinning it if need be) or the
   * folder among the kept ones, `remove` takes it out of the dock, `stay` changes nothing.
   */
  action: 'move' | 'remove' | 'stay';
  /** For `move`: the pinned app or the folder it lands in front of, or null for the end of them. */
  before: string | null;
  /** Item indices in the order the dock shows them while this plan stands. */
  order: number[];
  /** Whether letting go now changes what is kept in the dock. */
  changes: boolean;
}

/**
 * Works out where the dragged app or folder would land.
 *
 * @param slots every slot as the dock lays it out at rest (no magnification), one per item
 * @param gap space between neighbouring slots
 * @param from index of the dragged item
 * @param x pointer position along the dock, in the same units as `slots`
 * @param out the pointer has gone far enough above the shelf to mean "take it away"
 *
 * Returns null when the item is not one that can be moved.
 */
export function planDrop(
  items: readonly DragItem[],
  slots: readonly Span[],
  gap: number,
  from: number,
  x: number,
  out: boolean,
): DropPlan | null {
  const range = rangeOf(items, from);
  if (!range) return null;

  // Every folder is there because the person keeps it there, as a pinned app is.
  const isKept = (i: number) => items[i]!.kind === 'folder' || items[i]!.pinned === true;
  const pinned: number[] = [];
  const loose: number[] = [];
  for (let i = range.first; i < range.end; i++) (isKept(i) ? pinned : loose).push(i);

  const centre = (i: number) => slots[i]!.start + slots[i]!.length / 2;
  const head = Array.from({ length: range.first }, (_, i) => i);
  const tail = Array.from({ length: items.length - range.end }, (_, i) => range.end + i);
  const arranged = (middle: number[]): number[] => [...head, ...middle, ...tail];
  const idOf = (i: number | undefined) => (i === undefined ? null : items[i]!.id);

  if (isKept(from)) {
    const others = pinned.filter((i) => i !== from);
    if (out) {
      // The others close up around the gap. The icon is given no place of its own: a running app goes where
      // the core lists it (the order in which the apps first appeared, which the page cannot know) and one that
      // is not running goes away. So the page must not draw it arriving anywhere (see `drawDrag`); here it sits
      // at the edge of the pinned apps only so that `order` still lists every item once.
      return { action: 'remove', before: null, order: arranged([...others, from, ...loose]), changes: true };
    }
    // The icon lands in the slot nearest the pointer, among the pinned apps only, or among the folders.
    const k = others.filter((i) => centre(i) < x).length;
    const order = arranged([...others.slice(0, k), from, ...others.slice(k), ...loose]);
    return { action: 'move', before: idOf(others[k]), order, changes: pinned.indexOf(from) !== k };
  }

  // A running app that is not pinned: dropped among the pinned ones it is pinned there; dropped
  // anywhere else it stays as it is. Carried clear of the dock it is only being put back, whatever
  // it is over: lifting an icon away is how a drag is given up, and it must not write the pins.
  if (out) {
    return { action: 'stay', before: null, order: arranged([...pinned, ...loose]), changes: false };
  }
  const zoneEnd =
    pinned.length > 0
      ? slots[pinned[pinned.length - 1]!]!.start + slots[pinned[pinned.length - 1]!]!.length + gap / 2
      : slots[range.first]!.start - gap / 2;
  if (x >= zoneEnd) {
    return { action: 'stay', before: null, order: arranged([...pinned, ...loose]), changes: false };
  }
  const k = pinned.filter((i) => centre(i) < x).length;
  const rest = loose.filter((i) => i !== from);
  return {
    action: 'move',
    before: idOf(pinned[k]),
    order: arranged([...pinned.slice(0, k), from, ...pinned.slice(k), ...rest]),
    changes: true,
  };
}

/**
 * Where an app goes that is brought to the dock from elsewhere and is not pinned yet, with the pointer at `x` along the dock: among the pinned
 * apps, in front of `before` or behind them all (null). `at` is the middle of the gap it goes into. With no pinned app it is behind WowOS's
 * own items at the start, or in front of everything when there are none. Null when the dock is not laid out yet.
 *
 * @param slots every slot at rest, one per item, in the units of `x`
 * @param gap space between neighbouring slots
 */
export function landing(items: readonly DragItem[], slots: readonly Span[], gap: number, x: number): { before: string | null; at: number } | null {
  if (items.length === 0 || slots.length < items.length) return null;
  const pins = items.flatMap((item, i) => (item.place === 'apps' && item.kind === 'app' && item.pinned ? [i] : []));
  const next = pins.find((i) => slots[i]!.start + slots[i]!.length / 2 >= x);
  if (next !== undefined) return { before: items[next]!.id, at: slots[next]!.start - gap / 2 };
  const after = pins.at(-1) ?? items.findLastIndex((item) => item.place === 'start');
  if (after < 0) return { before: null, at: slots[0]!.start - gap / 2 };
  const last = slots[after]!;
  return { before: null, at: last.start + last.length + gap / 2 };
}

/** How much of an icon at each of its ends counts to the place beside it, when a folder is dragged there that could stay between two of them. */
const BESIDE = 0.25;

/**
 * Where a folder can be put that is dragged to the dock from another program, with the pointer at `x` along the dock: among the kept folders, which
 * stand between the separator (or what comes after it) and Downloads, in front of the kept folder `before` or behind them all (null). `next` is the
 * slot that follows the place. Null everywhere else, also over the middle of a folder: what is let go there goes into that folder.
 *
 * @param slots every slot as it is seen now, one per item, in the units of `x`
 * @param gap space between neighbouring slots
 */
export function folderPlace(items: readonly DragItem[], slots: readonly Span[], gap: number, x: number): { before: string | null; next: number } | null {
  if (slots.length < items.length) return null;
  // The folders stand after the dock's own items at the end that come before them (Files, the App Grid, Today), in front of Downloads. Where
  // there is no folder yet, the place is in front of Downloads; where Downloads is not there either, in front of the Recycle Bin.
  const first = items.findIndex((item) => item.kind === 'folder');
  const at = first >= 0 ? first : items.findIndex((item) => item.place === 'end' && (item.kind === 'downloads' || item.kind === 'bin'));
  if (at < 1) return null;
  const line = at - 1;
  for (let next = at; next < items.length; next++) {
    const [left, right] = [slots[next - 1]!, slots[next]!];
    // All of the separator counts to the first place: it is narrow, and nothing can be put into it.
    const from = next - 1 === line && items[line]!.kind === 'separator' ? left.start - gap / 2 : left.start + left.length * (1 - BESIDE);
    const folder = items[next]!.kind === 'folder';
    if (x >= from && x < right.start + right.length * BESIDE) return { before: folder ? items[next]!.id : null, next };
    if (!folder) break;
  }
  return null;
}

/**
 * How far above the top of the shelf the pointer must go to mean "remove it". `room` is the space
 * the window has above the shelf: the threshold must lie inside the window, or the dock could not
 * tell the pointer had gone there. (Above: away from the edge the dock is on, see `side.ts`.)
 */
export function removeDistance(tile: number, room: number): number {
  return Math.max(10, Math.min(Math.round(tile * 0.4), room - 12));
}

/**
 * Whether the pointer, `up` from the edge, is far enough above the shelf to remove the app. Once it is, it takes a few
 * pixels back down to change its mind, so the answer does not flicker at the threshold.
 */
export function isOut(up: number, shelfTop: number, distance: number, wasOut: boolean): boolean {
  const line = shelfTop + distance;
  return wasOut ? up > line - 8 : up > line;
}

/**
 * The pinned apps the person can reorder, in the order the dock shows them. The app in the Files place
 * is not among them: it comes before the App Grid, and its pin is not an order anyone can edit.
 */
export function pinnedIds(items: readonly CoreItem[]): string[] {
  const range = appsAfterTheGrid(items);
  if (!range) return [];
  const ids: string[] = [];
  for (let i = range.first; i < range.end; i++) if (items[i]!.pinned) ids.push(items[i]!.id);
  return ids;
}

/** The folders that the person keeps in the dock, in the order the dock shows them. */
export function folderIds(items: readonly CoreItem[]): string[] {
  return items.filter((item) => item.kind === 'folder').map((item) => item.id);
}

/** The most folders that the dock keeps: the same as `folders::MOST` in the core, which turns down another. */
export const MOST_FOLDERS = 20;

/** The order that `id` has a place in and that the person can change: the pinned apps, or the kept folders. Empty when it has none. */
export function orderWith(items: readonly CoreItem[], id: string): string[] {
  return [pinnedIds(items), folderIds(items)].find((ids) => ids.includes(id)) ?? [];
}

/**
 * For "Move Left" and "Move Right", which are the way to reorder without dragging: what to send as
 * `before` to `move_dock_app` or `move_dock_folder` to move the pinned app or the kept folder `id` one
 * place that way. It is the id of the one it must land in front of, or null for last.
 *
 * Undefined when it cannot move that way: it is already at that end, or it is not one of those that can
 * be reordered (a running app that is not pinned has no place of its own to change).
 */
export function neighbourBefore(items: readonly CoreItem[], id: string, direction: 'left' | 'right'): string | null | undefined {
  const order = orderWith(items, id);
  const at = order.indexOf(id);
  if (at < 0) return undefined;
  if (direction === 'left') return at > 0 ? order[at - 1] : undefined;
  if (at >= order.length - 1) return undefined;
  // In front of the one after the next, or last when the next one is the last.
  return order[at + 2] ?? null;
}

/**
 * The item a click belongs to. A click is the press and the release of one icon: if the pointer went down
 * on something else (an icon that cannot be dragged, the shelf between the icons) and came up over this
 * icon, the browser still reports a click, but nobody meant to open this one.
 *
 * @param pressedId what the press was on, or null if it was on nothing
 * @param releaseIndex the slot under the pointer when it came up, or -1
 */
export function clickTarget<T extends DragItem>(items: readonly T[], pressedId: string | null, releaseIndex: number): T | null {
  const item = items[releaseIndex];
  if (!item || item.kind === 'separator' || pressedId === null || item.id !== pressedId) return null;
  return item;
}

/**
 * The pins after putting `id` just before `before`, or last when `before` is null or is not
 * pinned. Pins it if it was not. This is the same arithmetic as `move_pin` in
 * `src-tauri/src/commands.rs`, which the stand-in core uses.
 */
export function movePin(pins: readonly string[], id: string, before: string | null): string[] {
  // Asked to go before itself: it stays where it is.
  if (before === id) return pins.includes(id) ? [...pins] : [...pins, id];
  const rest = pins.filter((p) => p !== id);
  const at = before === null ? -1 : rest.indexOf(before);
  if (at < 0) rest.push(id);
  else rest.splice(at, 0, id);
  return rest;
}
