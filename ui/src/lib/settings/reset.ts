// What "Reset This Page" sends, when it is not needed, and what the line that offers to take it back says. The core does the resetting
// (`reset_settings`) and keeps what it changed (`undo_settings`, `get_info.undo`); this is only which names a page holds.

import type { StringKey } from '../strings';
import type { Settings, SettingsUndo } from '../types';
import type { PageId } from './pages';
import { placeOf, placesOn } from './places';
import { entryOf, valueOf } from './table';

/**
 * Settings of a page that have no row of their own and still belong to it: the number that makes one drawn wallpaper and not another is
 * written by Another One, and the switch of the mark of open apps is the word None of the row that says how; Reset puts them back with the rest
 * of the page.
 */
const ALSO: Readonly<Partial<Record<PageId, readonly string[]>>> = {
  wallpaper: ['wallpaper.seed'],
  dock: ['dock.showRunningDots'],
};

/**
 * The names a reset of the page sends: the settings of the table that have a place on it, without those that a reset leaves alone (the apps in
 * the dock, starting at sign-in, hiding the taskbar: marked `reset: false`), and those that have no row. Never a name that is no setting
 * (`windows.theme`, `dock.folders`), which would make the core refuse the whole batch. Empty for a page that has none (General, About).
 */
export function namesOn(page: PageId): string[] {
  return [...placesOn(page), ...(ALSO[page] ?? [])].filter((name) => {
    const entry = entryOf(name);
    return entry !== undefined && entry.reset !== false;
  });
}

/** Whether every one of the settings is what it comes as: a reset would change nothing, so the button is off. A setting the core does not send has its usual value. */
export function asItComes(names: readonly string[], settings: Settings): boolean {
  return names.every((name) => {
    const now = valueOf(settings, name);
    return now === undefined || JSON.stringify(now) === JSON.stringify(entryOf(name)?.default);
  });
}

/**
 * Whether a reset of these settings brings the wallpaper from before back: WowOS's own is up (`wallpaper.source` is not what it comes as), and the
 * core puts the old one back when the source goes to `windows`. The page says so beside its button.
 */
export function putsWallpaperBack(names: readonly string[], settings: Settings): boolean {
  const now = valueOf(settings, 'wallpaper.source');
  return names.includes('wallpaper.source') && now !== undefined && now !== entryOf('wallpaper.source')?.default;
}

/** The page a setting is on, by its place; one without a row of its own has the page that holds it (`ALSO`). */
export function pageOfSetting(name: string): PageId | undefined {
  const own = placeOf(name)?.page;
  if (own !== undefined) return own;
  return (Object.keys(ALSO) as PageId[]).find((page) => ALSO[page]?.includes(name));
}

/** The one page that all of these names are on, or null when they are on several, or on none (a journal that something else wrote). */
export function pageOfAll(names: readonly string[]): PageId | null {
  const pages = new Set(names.map(pageOfSetting));
  const [only] = pages;
  return pages.size === 1 && only !== undefined ? only : null;
}

/** What the line says after a reset of each page. The pages that have no Reset have no line; a journal that is on none of these says it in general. */
const WAS_RESET: Readonly<Partial<Record<PageId, StringKey>>> = {
  appearance: 'settings.wasReset.appearance',
  wallpaper: 'settings.wasReset.wallpaper',
  bar: 'settings.wasReset.bar',
  dock: 'settings.wasReset.dock',
  search: 'settings.wasReset.search',
  grid: 'settings.wasReset.grid',
  hub: 'settings.wasReset.hub',
  corners: 'settings.wasReset.corners',
  shortcuts: 'settings.wasReset.shortcuts',
};

/**
 * The words of the line that stands while something can be taken back: which page was reset, if it was one. A style that was tried and a settings file
 * that was loaded leave the same journal, and say what they were instead of a page.
 */
export function wasReset(names: readonly string[], what?: SettingsUndo['what']): StringKey {
  if (what === 'style') return 'settings.style.was';
  if (what === 'file') return 'settings.file.was';
  const page = pageOfAll(names);
  return (page !== null && WAS_RESET[page]) || 'settings.wasReset.some';
}
