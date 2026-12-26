// The sums of the clock in the menu bar that do not need a page: how much of the day it tells, and how wide it keeps itself.

import type { ClockForm } from '../types';

/**
 * The options of `Intl.DateTimeFormat` for each form of the date, written in the person's region: the order of day and month, the names and the
 * digits are the region's own. In US English: Thu, Dec 24 / Dec 24 / Thu / 12/24/2026 / Thursday, December 24. `short` is what the bar has always
 * told, to the letter, so a person who changes nothing sees the same.
 */
export const DATE_FORMS: Readonly<Record<ClockForm, Intl.DateTimeFormatOptions>> = {
  short: { weekday: 'short', day: 'numeric', month: 'short' },
  day: { day: 'numeric', month: 'short' },
  weekday: { weekday: 'short' },
  numbers: { year: 'numeric', month: 'numeric', day: 'numeric' },
  long: { weekday: 'long', day: 'numeric', month: 'long' },
};

/** The formatter of one form of the date. Built when a setting changes and not at every tick. */
export function dateFormatOf(form: ClockForm, locale: string | undefined): Intl.DateTimeFormat {
  return new Intl.DateTimeFormat(locale, DATE_FORMS[form]);
}

/** The date as a form writes it, for the row in Settings that shows each form as today's date. */
export function dateTextOf(form: ClockForm, locale: string | undefined, now: Date): string {
  return dateFormatOf(form, locale).format(now);
}

/**
 * The least height of the bar that has room for the time and the date on two lines, CSS pixels: two lines of 11 pixels, 12 apart. Below this the clock
 * stays on one line, and the row in Settings says why (`bar.height` is 22 to 40, and 28 at first).
 */
export const STACKED_HEIGHT = 26;

/** Whether the clock is drawn on two lines: it is asked for, there is a date to put under the time, and the bar is high enough. */
export function stacks(asked: boolean, date: boolean, height: number): boolean {
  return asked && date && height >= STACKED_HEIGHT;
}

/**
 * The zero of a regional format's own digits: "0", or "٠" for the Arabic-Indic digits of `ar-EG`, or whatever the language writes. The format of the clock
 * and this one use the same numbering system, because both come from the same tag.
 */
export function zeroOf(locale: string | undefined): string {
  return new Intl.NumberFormat(locale, { useGrouping: false }).format(0);
}

/**
 * The text with every digit written as a zero. No digit of a font is wider than its zero, and the clock holds the width of this and not of what the time
 * is just now, so that a narrower digit does not move what stands beside the clock when it comes and goes (see `Clock.svelte`).
 */
export function widest(text: string, zero: string): string {
  return text.replace(/\p{Nd}/gu, zero);
}
