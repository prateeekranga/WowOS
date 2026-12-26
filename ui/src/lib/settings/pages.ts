// The pages of the Settings window, in the order of their tabs. A page is a file `surfaces/settings/pages/<Id>.svelte` and a file of
// places `lib/settings/places/<id>.ts`; the window shows the tab as soon as both are there and the places file has a place in it, so that the
// builder of a page never has to open the frame.

import type { StringKey } from '../strings';
import type { AppInfo, ShellState } from '../types';
import type { GlyphName } from '../ui/Glyph.svelte';

export interface PageInfo {
  id: string;
  /** The name of the tab and the heading of the page. */
  label: StringKey;
  glyph: GlyphName;
}

export const PAGES = [
  { id: 'general', label: 'settings.general', glyph: 'gear' },
  { id: 'appearance', label: 'settings.appearance', glyph: 'sun' },
  { id: 'wallpaper', label: 'settings.wallpaper', glyph: 'picture' },
  { id: 'bar', label: 'settings.bar', glyph: 'bar' },
  { id: 'dock', label: 'settings.dock', glyph: 'equals' },
  { id: 'search', label: 'settings.search', glyph: 'search' },
  { id: 'grid', label: 'settings.grid', glyph: 'grid' },
  { id: 'hub', label: 'settings.hub', glyph: 'hub' },
  { id: 'corners', label: 'settings.corners', glyph: 'corners' },
  { id: 'shortcuts', label: 'settings.shortcuts', glyph: 'bolt' },
  { id: 'about', label: 'settings.about', glyph: 'logo' },
] as const satisfies readonly PageInfo[];

export type PageId = (typeof PAGES)[number]['id'];

/** What the window gives every page: the state, and what `get_info` says (null until it has answered). Pages read nothing else from outside. */
export interface PageProps {
  s: ShellState;
  info: AppInfo | null;
}

export function isPage(word: unknown): word is PageId {
  return PAGES.some((page) => page.id === word);
}

/** The name of the file of a page, below `surfaces/settings/pages/`: the id with a capital. */
export const pageFile = (id: PageId): string => `${id[0]!.toUpperCase()}${id.slice(1)}.svelte`;
