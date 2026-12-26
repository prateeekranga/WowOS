import { describe, expect, it } from 'vitest';
import { gregorian, monthGrid, shiftMonth, weekdayNames, weeksOf } from './calendar';

describe('monthGrid', () => {
  it('always has six full weeks', () => {
    for (let m = 0; m < 12; m++) expect(monthGrid(2026, m, 1)).toHaveLength(42);
  });

  it('starts December 2026 on the right day, weeks from Monday', () => {
    // 1 December 2026 is a Tuesday, so the row starts on Monday 30 November.
    const g = monthGrid(2026, 11, 1);
    expect(g[0]).toEqual({ year: 2026, month: 10, day: 30, inMonth: false });
    expect(g[1]).toEqual({ year: 2026, month: 11, day: 1, inMonth: true });
    expect(g[31]).toEqual({ year: 2026, month: 11, day: 31, inMonth: true });
    expect(g[32]).toEqual({ year: 2027, month: 0, day: 1, inMonth: false });
  });

  it('starts December 2026 on the right day, weeks from Sunday', () => {
    const g = monthGrid(2026, 11, 0);
    expect(g[0]).toEqual({ year: 2026, month: 10, day: 29, inMonth: false });
    expect(g[2]!.day).toBe(1);
  });

  it('has no leading days when the month starts on the first day of the week', () => {
    // 1 June 2026 is a Monday.
    expect(monthGrid(2026, 5, 1)[0]).toEqual({ year: 2026, month: 5, day: 1, inMonth: true });
  });

  it('handles a leap February', () => {
    const days = monthGrid(2028, 1, 1).filter((c) => c.inMonth);
    expect(days).toHaveLength(29);
  });
});

describe('shiftMonth', () => {
  it('crosses year boundaries both ways', () => {
    expect(shiftMonth(2026, 11, 1)).toEqual({ year: 2027, month: 0 });
    expect(shiftMonth(2026, 0, -1)).toEqual({ year: 2025, month: 11 });
    expect(shiftMonth(2026, 5, -18)).toEqual({ year: 2024, month: 11 });
  });
});

describe('weekdayNames', () => {
  it('rotates to the first day of the week', () => {
    const monday = weekdayNames('en-GB', 1);
    const sunday = weekdayNames('en-US', 0);
    expect(monday).toHaveLength(7);
    expect(monday[0]).toBe('M');
    expect(sunday[0]).toBe('S');
    expect(monday[6]).toBe(sunday[0]);
  });

  it('gives whole names for a screen reader, which the one-letter heads cannot tell apart', () => {
    const narrow = weekdayNames('en-US', 0);
    expect(narrow[0]).toBe(narrow[6]); // S and S
    expect(narrow[2]).toBe(narrow[4]); // T and T
    expect(weekdayNames('en-US', 0, 'long')).toEqual(['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday']);
  });

  it('starts the long names at the first day of the week too', () => {
    const long = weekdayNames('en-GB', 1, 'long');
    expect(long).toHaveLength(7);
    expect(long[0]).toBe('Monday');
    expect(long[6]).toBe('Sunday');
    expect(new Set(long).size).toBe(7);
  });

  it('leaves the narrow names as they were when no width is given', () => {
    expect(weekdayNames('en-US', 0)).toEqual(weekdayNames('en-US', 0, 'narrow'));
  });
});

describe('weeksOf', () => {
  it('cuts a month into six rows of seven that keep the order of the days', () => {
    const cells = monthGrid(2026, 11, 1);
    const weeks = weeksOf(cells);
    expect(weeks).toHaveLength(6);
    for (const week of weeks) expect(week).toHaveLength(7);
    expect(weeks.flat()).toEqual(cells);
  });

  it('starts every row on the first day of the week', () => {
    // 1 December 2026 is a Tuesday; with Monday first the second row starts on Monday 7 December.
    const weeks = weeksOf(monthGrid(2026, 11, 1));
    expect(weeks[0]![0]).toEqual({ year: 2026, month: 10, day: 30, inMonth: false });
    expect(weeks[1]![0]).toEqual({ year: 2026, month: 11, day: 7, inMonth: true });
  });

  it('keeps a short last row as it is and gives nothing for nothing', () => {
    expect(weeksOf([1, 2, 3, 4, 5, 6, 7, 8])).toEqual([[1, 2, 3, 4, 5, 6, 7], [8]]);
    expect(weeksOf([])).toEqual([]);
  });
});

describe('gregorian', () => {
  // 24 December 2026: 3 Dey 1405 in the Persian calendar, 2569 in the Buddhist one.
  const day = new Date(2026, 11, 24);
  const nonLatin = /[\u0660-\u0669\u06f0-\u06f9]/;

  it('writes the Gregorian year and day in Latin digits where the locale would not, as the grid does', () => {
    // The locale's own way, which is what the panel used to show next to a Gregorian grid.
    expect(new Intl.DateTimeFormat('fa-IR', { year: 'numeric' }).format(day)).not.toContain('2026');
    expect(new Intl.DateTimeFormat('ar-EG', { day: 'numeric' }).format(day)).toMatch(nonLatin);
    for (const locale of ['fa-IR', 'ar-EG', 'ar-SA', 'ps-AF']) {
      const title = gregorian(locale, { month: 'long', year: 'numeric' }).format(day);
      expect(title, locale).toContain('2026');
      expect(title, locale).not.toMatch(nonLatin);
      const full = gregorian(locale, { dateStyle: 'full' }).format(day);
      expect(full, locale).toContain('24');
      expect(full, locale).toContain('2026');
      expect(full, locale).not.toMatch(nonLatin);
    }
  });

  it('writes the Gregorian year where the locale counts another', () => {
    expect(gregorian('th-TH', { year: 'numeric' }).format(day)).toContain('2026');
    expect(gregorian('ja-JP-u-ca-japanese', { year: 'numeric' }).format(day)).toContain('2026');
  });

  it('still writes the names in the language of the locale', () => {
    expect(gregorian('de-DE', { month: 'long', year: 'numeric' }).format(day)).toBe('Dezember 2026');
    expect(gregorian('en-US', { month: 'long', year: 'numeric' }).format(day)).toBe('December 2026');
    expect(gregorian('fa-IR', { weekday: 'long' }).format(day)).toBe(new Intl.DateTimeFormat('fa-IR', { weekday: 'long' }).format(day));
  });

  it('takes no locale, for a browser that gave none', () => {
    expect(gregorian(undefined, { year: 'numeric' }).format(day)).toBe('2026');
  });
});
