// The index of the Settings window: where each row is, what it is called and what else a person might call it. A row and the field that
// finds rows say the same words because both read them here. Every row has a place, also those that are no setting of ours (the theme of
// Windows, Quit, the folder of logs): a name of letters, digits and dots, as `open_settings` lets one through.
//
// One file per page below `places/` holds the places of that page; an area adds its rows there and nowhere else. A place gives the page,
// the title, a note, other words, and `when` (is the row there now?); see `place.ts`. It gives no word or range of a setting: those come from
// the table (`table.ts`), and the parts read them from there.
//
//   'dock.size': { title: 'settings.dockSize', also: 'settings.dockSize.also' }
//
// Every setting of the table has a place, or is in `noRow` below with the reason: a test asks for one of the two.

import '../strings/settings';
import type { StringKey } from '../strings';
import type { AppInfo, ShellState } from '../types';
import type { Place } from './place';
import { places as about } from './places/about';
import { places as appearance } from './places/appearance';
import { places as bar } from './places/bar';
import { places as corners } from './places/corners';
import { places as dock } from './places/dock';
import { places as general } from './places/general';
import { places as grid } from './places/grid';
import { places as hub } from './places/hub';
import { places as search } from './places/search';
import { places as shortcuts } from './places/shortcuts';
import { places as wallpaper } from './places/wallpaper';
import { PAGES, type PageId } from './pages';
import { entryOf } from './table';

/** The rows that the pages draw. */
const rows: Readonly<Record<string, Place>> = {
  ...general,
  ...appearance,
  ...wallpaper,
  ...bar,
  ...dock,
  ...search,
  ...grid,
  ...hub,
  ...corners,
  ...shortcuts,
  ...about,
};

/** Whether a page has a setting that a reset of the page puts back. */
const resettable = (page: PageId) => Object.entries(rows).some(([name, place]) => place.page === page && entryOf(name) !== undefined && entryOf(name)!.reset !== false);

/**
 * Reset This Page (and Undo beside it) at the foot of each page that has something to put back: `dock.reset`. The foot belongs to the window and is the
 * same on every page (`Foot.svelte`), so its places are made here and are in no page's file. A person who types "reset" or "restore defaults" gets the
 * pages to choose from.
 */
const resets: Readonly<Record<string, Place>> = Object.fromEntries(
  PAGES.filter((page) => resettable(page.id)).map((page) => [`${page.id}.reset`, { page: page.id, title: 'settings.reset', also: 'settings.reset.also' }]),
);

const all: Readonly<Record<string, Place>> = { ...rows, ...resets };

/** Settings that have no row on purpose, and why. A setting is on this list or has a place: a test asks for one of the two. */
export const noRow: Readonly<Record<string, string>> = {
  'dock.pins': 'The apps in the dock are kept and moved by dragging them there (pin_app, move_dock_app); a row could not say which.',
  'dock.showRunningDots': 'It is the choice None of the row Mark open apps (dock.mark); the other three choices switch it on and write the way of marking.',
  'wallpaper.seed': 'It is written by Another One and is not chosen: the number only makes one drawn picture and not another.',
};

/** The place of a row, or undefined for a name that has none. */
export function placeOf(name: string): Place | undefined {
  return Object.hasOwn(all, name) ? all[name] : undefined;
}

/** Every place, with its name. */
export function allPlaces(): [string, Place][] {
  return Object.entries(all);
}

/** The names of the rows of one page, in the order its file lists them. */
export function placesOn(page: PageId): string[] {
  return allPlaces()
    .filter(([, place]) => place.page === page)
    .map(([name]) => name);
}

/** Why a row cannot be used now (it is dimmed), as a key; undefined while it can, and for a row that is never dimmed. */
export function whyOff(place: Place, s: ShellState | null): StringKey | undefined {
  return s ? place.off?.(s) : undefined;
}

/**
 * The text under the title of a row, as a key, for the state it is drawn in; undefined when it has none. While the row is dimmed it is the reason,
 * which a person needs more than the note.
 */
export function noteOf(place: Place, s: ShellState | null): StringKey | undefined {
  const why = whyOff(place, s);
  if (why !== undefined) return why;
  if (place.note === undefined) return undefined;
  if (typeof place.note === 'string') return place.note;
  return s ? place.note(s) : undefined;
}

/** Whether the row is there now. A page draws a row only where this says so, which is what keeps find from leading to a row that is not shown. */
export function here(name: string, s: ShellState, info: AppInfo | null): boolean {
  const place = placeOf(name);
  return place !== undefined && (place.when?.(s, info) ?? true);
}
