// The tile of the date in the dock: which day it shows, how it is written, and when to look at the clock again. Pure, so that it can be tried with a
// fixed clock. The tile is drawn by the page (`surfaces/dock/Today.svelte`); the core never sends one (`lib/dock/items.ts` puts it in the list).

import { gregorian } from '../calendar';

/** A day as the tile writes it. */
export interface Day {
  /** Changes when the day does, and not before: the tile is drawn again only for another key. */
  key: string;
  /** The head of the tile: the weekday, short, in the language of the region. */
  weekday: string;
  /** The leaf of the tile: the day of the month, in Latin digits whatever the region's own are. */
  day: string;
  /** The name of the tile for the label above it and for a screen reader: the whole date. */
  full: string;
}

/**
 * The day of `now`. Always the Gregorian calendar in Latin digits, as the grid of the Today panel that a click opens is, so that the tile and the
 * panel never say two different days (a Persian or a Buddhist calendar would). The names of the day and the month follow the language.
 */
export function dayOf(now: Date, locale?: string): Day {
  const weekday = gregorian(locale, { weekday: 'short' }).format(now);
  return {
    key: `${now.getFullYear()}-${now.getMonth() + 1}-${now.getDate()}`,
    // Some languages end the short name with a dot or are lower case; on a head that is a few pixels high either is noise.
    weekday: weekday.replace(/\.$/, '').toLocaleUpperCase(locale),
    day: gregorian(locale, { day: 'numeric' }).format(now),
    full: gregorian(locale, { weekday: 'long', year: 'numeric', month: 'long', day: 'numeric' }).format(now),
  };
}

/** How long to wait for the clock's next minute, a hair past it so that the minute has come. */
export const untilNextMinute = (now: Date): number => 60_000 - (now.getTime() % 60_000) + 15;

/**
 * Looks at the clock once a minute, as the bar does, and calls `show` with the day: at once, and then only when it is another day. A computer
 * that has been asleep wakes late and finds the day when its next minute comes. Returns what stops it.
 */
export function watchDay(show: (day: Day) => void, clock: () => Date = () => new Date(), locale?: string): () => void {
  let shown = '';
  let timer: ReturnType<typeof setTimeout> | undefined;
  const look = () => {
    const now = clock();
    const day = dayOf(now, locale);
    if (day.key !== shown) {
      shown = day.key;
      show(day);
    }
    timer = setTimeout(look, untilNextMinute(now));
  };
  look();
  return () => clearTimeout(timer);
}

/**
 * The size of the weekday on the head of the tile, in thousandths of the tile's side: the usual size, smaller for a name that would not fit in the
 * width of the head (a language with a long short name).
 */
export function headSize(weekday: string): number {
  const WIDTH = 760;
  const USUAL = 150;
  return Math.min(USUAL, Math.floor(WIDTH / Math.max(1, [...weekday].length * 0.72)));
}
