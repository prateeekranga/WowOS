// Month grids for the Today panel. Pure, so it can be tested with fixed dates.

export interface DayCell {
  year: number;
  /** 0 = January. */
  month: number;
  day: number;
  /** False for the days of the neighbouring months that fill the first and last rows. */
  inMonth: boolean;
}

/**
 * Six weeks of days that contain the given month.
 * @param month 0 = January
 * @param weekStart 0 = Sunday, 1 = Monday, and so on
 */
export function monthGrid(year: number, month: number, weekStart: number): DayCell[] {
  const first = new Date(year, month, 1);
  const lead = (first.getDay() - weekStart + 7) % 7;
  const cells: DayCell[] = [];
  for (let i = 0; i < 42; i++) {
    const d = new Date(year, month, 1 - lead + i);
    cells.push({ year: d.getFullYear(), month: d.getMonth(), day: d.getDate(), inMonth: d.getMonth() === month });
  }
  return cells;
}

/** A month grid cut into its rows, seven days each. */
export function weeksOf<T>(cells: readonly T[]): T[][] {
  const weeks: T[][] = [];
  for (let i = 0; i < cells.length; i += 7) weeks.push(cells.slice(i, i + 7));
  return weeks;
}

/**
 * Weekday names in display order, starting at `weekStart`. `narrow` is one letter (the picture: in English
 * two of them are "S" and two "T"), `long` is the whole name (what a screen reader is told).
 */
export function weekdayNames(locale: string | undefined, weekStart: number, width: 'narrow' | 'long' = 'narrow'): string[] {
  const format = new Intl.DateTimeFormat(locale, { weekday: width });
  // 4 January 1970 was a Sunday.
  return Array.from({ length: 7 }, (_, i) => format.format(new Date(1970, 0, 4 + ((weekStart + i) % 7))));
}

/**
 * A date formatter in the language of `locale` that writes the Gregorian calendar in Latin digits. The grid of
 * the Today panel is always Gregorian with Latin digits, so a date written beside it in the locale's own
 * calendar (Persian, Buddhist, a Japanese era) or in its own digits (Arabic-Indic, Persian) would say another
 * day or year than the grid it sits over. The names of months and days still follow the language.
 */
export function gregorian(locale: string | undefined, options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  return new Intl.DateTimeFormat(locale, { ...options, calendar: 'gregory', numberingSystem: 'latn' });
}

/** First day of the week for a locale: 0 = Sunday. Monday when the browser cannot say. */
export function weekStartOf(locale: string | undefined): number {
  try {
    const l = new Intl.Locale(locale ?? navigator.language) as Intl.Locale & {
      getWeekInfo?: () => { firstDay: number };
      weekInfo?: { firstDay: number };
    };
    const info = l.getWeekInfo?.() ?? l.weekInfo;
    // The platform counts Monday as 1 and Sunday as 7.
    if (info) return info.firstDay % 7;
  } catch {
    // Unknown locale: fall through.
  }
  return 1;
}

/** Moves a (year, month) pair by a number of months. */
export function shiftMonth(year: number, month: number, by: number): { year: number; month: number } {
  const d = new Date(year, month + by, 1);
  return { year: d.getFullYear(), month: d.getMonth() };
}
