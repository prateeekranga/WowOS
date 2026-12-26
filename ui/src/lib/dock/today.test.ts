import { describe, expect, it, vi } from 'vitest';
import { dayOf, headSize, untilNextMinute, watchDay, type Day } from './today';

// A Saturday in December, at ten to midnight. Months are counted from zero in a Date.
const saturday = new Date(2026, 11, 26, 23, 50, 12, 340);

describe('dayOf', () => {
  it('has the weekday for the head of the tile, short and in capitals, and the day for the leaf', () => {
    const day = dayOf(saturday, 'en-US');
    expect(day.weekday).toBe('SAT');
    expect(day.day).toBe('26');
  });

  it('has the whole date as the name of the tile, with the year', () => {
    expect(dayOf(saturday, 'en-US').full).toBe('Saturday, December 26, 2026');
  });

  it('is the Gregorian day in Latin digits where the region’s own calendar and digits are another, as the Today panel’s grid is', () => {
    // Persian (Solar Hijri calendar, Persian digits) and Arabic (Arabic-Indic digits) must not turn the tile into a day that the panel does not show.
    for (const locale of ['fa-IR', 'ar-EG', 'ar-SA', 'th-TH', 'hi-IN']) {
      const day = dayOf(saturday, locale);
      expect(day.day, locale).toBe('26');
      expect(day.full, locale).toMatch(/2026/);
      expect(day.full, locale).not.toMatch(/[\u0660-\u0669\u06f0-\u06f9\u0e50-\u0e59]/);
    }
  });

  it('writes the names of the weekday and the month in the language of the region', () => {
    expect(dayOf(saturday, 'de-DE').weekday).toBe('SA');
    expect(dayOf(saturday, 'de-DE').full).toBe('Samstag, 26. Dezember 2026');
    expect(dayOf(saturday, 'fr-FR').full).toBe('samedi 26 décembre 2026');
  });

  it('puts no full stop and no lower case on the head, which a few pixels high would make noise of', () => {
    for (const locale of ['de-DE', 'fr-FR', 'es-ES', 'pt-BR', 'nl-NL']) {
      const { weekday } = dayOf(saturday, locale);
      expect(weekday, locale).not.toMatch(/\.$/);
      expect(weekday, locale).toBe(weekday.toLocaleUpperCase(locale));
    }
  });

  it('changes its key with the day, and with nothing else', () => {
    const key = dayOf(saturday, 'en-US').key;
    expect(dayOf(new Date(2026, 11, 26, 0, 0, 0), 'en-US').key).toBe(key);
    expect(dayOf(new Date(2026, 11, 26, 23, 59, 59), 'fr-FR').key).toBe(key);
    expect(dayOf(new Date(2026, 11, 27, 0, 0, 0), 'en-US').key).not.toBe(key);
    expect(dayOf(new Date(2027, 11, 26), 'en-US').key).not.toBe(key);
    expect(dayOf(new Date(2026, 10, 26), 'en-US').key).not.toBe(key);
  });
});

describe('untilNextMinute', () => {
  it('is the time left in the minute and a hair more, so that the next minute has come when it ends', () => {
    expect(untilNextMinute(new Date(2026, 11, 26, 10, 0, 0, 0))).toBe(60_015);
    expect(untilNextMinute(new Date(2026, 11, 26, 10, 0, 30, 0))).toBe(30_015);
    expect(untilNextMinute(new Date(2026, 11, 26, 10, 0, 59, 999))).toBe(16);
  });
});

describe('watchDay', () => {
  /** A clock that the test moves. */
  const clockAt = (start: Date) => {
    let now = start.getTime();
    return { read: () => new Date(now), advance: (ms: number) => (now += ms) };
  };

  it('shows the day at once, and then again only when the day has changed', () => {
    vi.useFakeTimers();
    try {
      const clock = clockAt(saturday);
      const shown: Day[] = [];
      const stop = watchDay((day) => shown.push(day), clock.read, 'en-US');
      expect(shown.map((day) => day.day)).toEqual(['26']);

      // Nine minutes pass: nine looks at the clock, and no new drawing of the tile.
      for (let minute = 0; minute < 9; minute++) {
        clock.advance(60_000);
        vi.advanceTimersByTime(60_000);
      }
      expect(shown).toHaveLength(1);

      // Midnight has gone by: the next look finds another day and shows it once.
      clock.advance(60_000);
      vi.advanceTimersByTime(60_000);
      expect(shown.map((day) => day.day)).toEqual(['26', '27']);
      clock.advance(60_000);
      vi.advanceTimersByTime(60_000);
      expect(shown).toHaveLength(2);
      stop();
    } finally {
      vi.useRealTimers();
    }
  });

  it('looks once a minute and not oftener: the only wake of an idle dock', () => {
    vi.useFakeTimers();
    try {
      const clock = clockAt(new Date(2026, 11, 26, 10, 0, 0, 0));
      const read = vi.fn(clock.read);
      const stop = watchDay(() => undefined, read, 'en-US');
      expect(read).toHaveBeenCalledTimes(1);
      for (let minute = 1; minute <= 5; minute++) {
        clock.advance(60_015);
        vi.advanceTimersByTime(60_015);
        expect(read, `after ${minute} minutes`).toHaveBeenCalledTimes(1 + minute);
      }
      stop();
    } finally {
      vi.useRealTimers();
    }
  });

  it('finds the day when a computer that was asleep wakes, and does not look any more once stopped', () => {
    vi.useFakeTimers();
    try {
      const clock = clockAt(saturday);
      const shown: string[] = [];
      const stop = watchDay((day) => shown.push(day.day), clock.read, 'en-US');
      // The clock jumped three days while no timer ran; the timer that was waiting fires late.
      clock.advance(3 * 24 * 3_600_000);
      vi.advanceTimersByTime(60_015);
      expect(shown).toEqual(['26', '29']);
      stop();
      clock.advance(24 * 3_600_000);
      vi.advanceTimersByTime(10 * 60_000);
      expect(shown).toEqual(['26', '29']);
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('headSize', () => {
  it('is the usual size for a name of the usual length, and smaller for a name that would not fit the head, never more than the usual', () => {
    const usual = headSize('SAT');
    expect(headSize('SUN')).toBe(usual);
    expect(usual).toBeLessThanOrEqual(150);
    expect(headSize('DONNERSTAG')).toBeLessThan(usual);
    expect(headSize('DONNERSTAG')).toBeGreaterThan(0);
    expect(headSize('')).toBe(usual);
  });

  it('gets smaller as the name gets longer, and never grows again', () => {
    const sizes = ['SA', 'SAM', 'SAMS', 'SAMST', 'SAMSTAG', 'SAMSTAGSTAG'].map(headSize);
    for (let i = 1; i < sizes.length; i++) expect(sizes[i]!).toBeLessThanOrEqual(sizes[i - 1]!);
  });
});
