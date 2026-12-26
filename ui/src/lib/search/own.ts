// Single settings of WowOS as rows of Search: "clock seconds" offers "Menu Bar: Clock seconds", which opens Settings at that row. The rows come from the index of
// the Settings window (`lib/settings/find.ts`, the same words and the same sums as its own field), so there is one list of what a setting is called and no second one
// here. That index and the texts of Settings are only loaded the first time that text of three characters has been typed: a person who only opens an app never pays
// for them, and the window of Search never carries them until then.

import { t } from '../strings';
import type { AppInfo, ShellState } from '../types';
import { fromSource } from './guard';

/** The fewest characters typed before settings are offered: a start of two letters would fit rows of every page. */
export const LEAST_TEXT = 3;
/** The most rows of settings in a list. */
export const MOST_SETTINGS = 3;
/** What a row must score in the index to be offered: its title or one of its other words, and not only a word of its note. */
const LEAST_SCORE = 54;

/** One setting that answers the text: its name as Settings opens it (`settings:dock.size`), the words of its row and of its page. */
export interface OwnSetting {
  name: string;
  title: string;
  page: string;
}

/** The settings that answer a text, best first, at most `MOST_SETTINGS`; none for a text that is too short. */
export type OwnFinder = (text: string, s: ShellState, info: AppInfo | null) => OwnSetting[];

/** Loads the index of Settings. It is a chunk of its own, asked for once. */
export async function loadFinder(): Promise<OwnFinder> {
  const [{ findPlaces }, { PAGES }] = await Promise.all([import('../settings/find'), import('../settings/pages')]);
  // A fault in the index gives no rows of settings, and the rows of the other sources stay (`fromSource`).
  return (text, s, info) => {
    if (text.trim().length < LEAST_TEXT) return [];
    return fromSource('WowOS settings', () => {
      const found: OwnSetting[] = [];
      for (const one of findPlaces(text, s, info)) {
        // The foot of every page ("Reset This Page") is a row of the index too, and says the same on all eleven pages.
        if (one.score < LEAST_SCORE || one.name.endsWith('.reset')) continue;
        const page = PAGES.find((candidate) => candidate.id === one.place.page);
        if (page) found.push({ name: one.name, title: t(one.place.title), page: t(page.label) });
        if (found.length === MOST_SETTINGS) break;
      }
      return found;
    }, []);
  };
}
