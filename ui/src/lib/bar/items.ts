// What stands at the right end of the menu bar: the words of `bar.items`, in the order the person chose, and which of them are there just now. The clock is not
// one of them: it always stays, and it is the last.

import { cleaned } from '../shown-list';
import type { StringKey } from '../strings';
import type { BarItem, MediaStatus, SystemStatus } from '../types';

/**
 * Every item there is, in the order they have when nobody has chosen (the table's words, which a test holds equal). `Arrange` in Settings and the
 * menu of a right-click on the bar both put a word that is switched on back by this order, as `lib/shown-list.ts` says.
 */
export const USUAL: readonly BarItem[] = ['awake', 'playing', 'language', 'battery', 'network', 'volume', 'search', 'hub'];

/** The name of each item in the right-click menu, in the common table (the Settings window has its own words, which the bar may not ask for). */
export const NAME: Readonly<Record<BarItem, StringKey>> = {
  awake: 'bar.item.awake',
  playing: 'bar.item.playing',
  language: 'bar.item.language',
  battery: 'bar.item.battery',
  network: 'bar.item.network',
  volume: 'bar.item.volume',
  search: 'bar.item.search',
  hub: 'bar.item.hub',
};

/**
 * What a press on an item does: it opens the Control Hub (`hub`, where the radios, the sound and the buttons of the music are), runs Search (`search`), or
 * nothing, for what is only to be read (the input language). The bar draws a button for the first two and plain text for the last.
 */
export const PRESS: Readonly<Record<BarItem, 'hub' | 'search' | null>> = {
  awake: 'hub',
  playing: 'hub',
  language: null,
  battery: 'hub',
  network: 'hub',
  volume: 'hub',
  search: 'search',
  hub: 'hub',
};

/** How long what was playing stays in the bar after it stops, in milliseconds. */
export const HOLD_MS = 60_000;

/** What was playing the last time something did. */
export interface Held {
  title: string;
  artist: string;
  /** The app that played it. */
  app: string;
  /** It is playing at this moment. Then it is shown whatever the time: a long song is not taken away by the clock. */
  live: boolean;
  /** The last moment (milliseconds, the clock of `Date.now`) it was heard: when it stopped, for what is not live any more. */
  at: number;
}

/**
 * What the bar shows as playing: what plays now, or what played in the last minute. Nothing shown is changed: the answer is a new value, or `held` itself while
 * it is still good. A title that is empty is no title. Something that is only paused, and was never heard by this bar, is not shown: it did not play. The core
 * tells the bar when something changes and not at every moment, so the minute begins when the bar is told that it stopped.
 */
export function holdPlaying(media: MediaStatus | null, held: Held | null, now: number): Held | null {
  if (media?.playing && media.title.trim() !== '') return { title: media.title, artist: media.artist, app: media.app, live: true, at: now };
  if (held?.live) return { ...held, live: false, at: now };
  return held !== null && now - held.at < HOLD_MS ? held : null;
}

/** Milliseconds until what is held is no longer shown, or null when nothing is held, or it plays (then it stays). At least 1, so that a timer set with it always comes after. */
export function holdEnds(held: Held | null, now: number): number | null {
  return held === null || held.live ? null : Math.max(1, HOLD_MS - (now - held.at));
}

/** What a status has of each item: whether it is there to be drawn. Those that are always there are not asked. */
export function thereOf(status: Pick<SystemStatus, 'awake' | 'language' | 'battery'>, held: Held | null): (item: BarItem) => boolean {
  return (item) => {
    if (item === 'awake') return status.awake;
    if (item === 'language') return status.language !== '';
    if (item === 'battery') return status.battery.present;
    if (item === 'playing') return held !== null;
    return true;
  };
}

/**
 * The items to draw, in the person's order: the words of the list that this version knows, each once, and of those the ones that are there now. A word the list
 * does not have is not drawn, and the list may be empty: then only the clock stands at the right.
 */
export function shownItems(list: readonly string[], there: (item: BarItem) => boolean): BarItem[] {
  return (cleaned(list, USUAL) as BarItem[]).filter(there);
}
