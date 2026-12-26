import type { DockItem, SeveralWindows } from '../types';

// What a click on a dock icon means when it is one of several quick ones.

/** The first of the clicks that the browser counts together (`MouseEvent.detail`): what it was on, and whether that was in front already. */
export interface FirstClick {
  /** Null when the press and the release were not on the same icon, so that nothing was opened. */
  id: string | null;
  inFront: boolean;
}

/** Whether an app is in front where the person can see it: one of its windows has the keyboard and is not minimised. */
export function inFront(item: DockItem | null): boolean {
  return item?.kind === 'app' && item.windows.some((w) => w.focused && !w.minimized);
}

/**
 * The first click of a run, for the icon that was clicked (null when the press and the release were not on one icon). Where a click on an app with
 * several windows shows all of them to choose from (`dock.severalWindows` = `choose`), the later clicks of the run never count: the first one has
 * opened the view, and a second would close it again at once.
 */
export function firstClickOf(item: DockItem | null, several: SeveralWindows): FirstClick {
  const chooses = several === 'choose' && item?.kind === 'app' && item.windows.length >= 2;
  return { id: item?.id ?? null, inFront: !chooses && inFront(item) };
}

/**
 * Whether the click number `detail` of a run of quick clicks, on the icon `id`, is a click of its own.
 *
 * Icons are double-clicked out of habit. The first click has done what was meant (brought the app forward, started it, opened the
 * App Grid), and the second would undo it (minimise the app, close the grid) or do it twice. So the later clicks of a run count
 * only when the app was in front already at the first: that is how its windows are stepped through quickly, and how
 * one that the first click minimised comes back.
 *
 * @param first the first click of the run, or null when that was not a click at all (it was the end of a drag)
 */
export function countsAsClick(detail: number, id: string, first: FirstClick | null): boolean {
  return detail <= 1 || first === null || (first.id === id && first.inFront);
}
