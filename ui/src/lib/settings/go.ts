// Where a word from outside leads in the Settings window: `settings:dock.size`, `settings://section`, `?section=`. The word is the id of a page
// (`dock`) or the name of a row (`dock.size`). A page is opened and nothing more. A row is opened on its page, brought into view, lit for a
// moment and given the keyboard (`reveal.ts` does that part). Which row is lit when the row asked for is not there now is decided here.

import type { AppInfo, ShellState } from '../types';
import { isPage, type PageId } from './pages';
import { here, placeOf } from './places';

/** What is lit: a row, by its name, or the heading of the page (`'heading'`). Nothing for a word that is no row. */
export type Light = { row: string } | 'heading' | null;

/** The page a word leads to among those that have a tab (`open`): General for a word that names no page and no row, or one that has no tab. */
export function pageFor(word: string | null | undefined, open: readonly PageId[]): PageId {
  const found = isPage(word) ? word : word ? placeOf(word)?.page : undefined;
  return found !== undefined && open.includes(found) ? found : 'general';
}

/**
 * What to light for a word that names a row. The row itself while it is shown. When it is not (the largest size of the dock while it does not
 * magnify), the row whose state decides that (`needs` of its place) if that one is shown, which is where the person can bring it back; else the
 * heading of its page, which at least says where they are. Nothing for a page or a word that leads nowhere.
 */
export function lightFor(word: string | null | undefined, s: ShellState, info: AppInfo | null): Light {
  const place = word ? placeOf(word) : undefined;
  if (!word || !place) return null;
  if (here(word, s, info)) return { row: word };
  return place.needs !== undefined && here(place.needs, s, info) ? { row: place.needs } : 'heading';
}

/** Both at once, for the window: the page to show, and what to light on it. A row on a page that has no tab leads to General and lights nothing. */
export function wayTo(word: string | null | undefined, s: ShellState, info: AppInfo | null, open: readonly PageId[]): { page: PageId; light: Light } {
  const page = pageFor(word, open);
  const place = word ? placeOf(word) : undefined;
  return { page, light: place && place.page === page ? lightFor(word, s, info) : null };
}
