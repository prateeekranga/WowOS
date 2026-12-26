import { afterEach, describe, expect, it, vi } from 'vitest';
import { dayText, firstDayFor, hour24Of, hourCycleOf, localeFor, localeOf, textDirection } from './locale';

afterEach(() => vi.unstubAllGlobals());

describe('localeOf', () => {
  it('accepts a tag and writes it the standard way', () => {
    expect(localeOf('en-GB')).toBe('en-GB');
    expect(localeOf('de')).toBe('de');
    expect(localeOf('en-gb')).toBe('en-GB');
    expect(localeOf(' fr-CA ')).toBe('fr-CA');
  });

  it('gives undefined, and does not throw, for what Intl refuses', () => {
    expect(localeOf('')).toBeUndefined();
    expect(localeOf(undefined)).toBeUndefined();
    expect(localeOf(null)).toBeUndefined();
    expect(localeOf('xx_YY')).toBeUndefined();
    // A Windows sort-order suffix; the core strips it, and the page copes if it does not.
    expect(localeOf('es-ES_tradnl')).toBeUndefined();
    expect(localeOf('de-DE_phoneb')).toBeUndefined();
    expect(localeOf('not a locale')).toBeUndefined();
    expect(localeOf('und')).toBeUndefined();
  });

  it('gives a tag that Intl can really format with', () => {
    for (const tag of ['en-GB', 'de-DE', 'ja-JP', 'ar-SA', 'he-IL']) {
      expect(() => new Intl.DateTimeFormat(localeOf(tag), { weekday: 'long' }).format(new Date(2026, 0, 1))).not.toThrow();
    }
  });
});

describe('localeFor', () => {
  it('prefers the regional format from the core', () => {
    vi.stubGlobal('navigator', { language: 'en-US' });
    expect(localeFor({ locale: 'de-DE' })).toBe('de-DE');
  });

  it('falls back to the browser language when the region is missing', () => {
    vi.stubGlobal('navigator', { language: 'en-US' });
    expect(localeFor(undefined)).toBe('en-US');
    expect(localeFor(null)).toBe('en-US');
  });

  it('falls back when the core could not read it or sent a tag Intl refuses', () => {
    vi.stubGlobal('navigator', { language: 'fr-FR' });
    expect(localeFor({ locale: '' })).toBe('fr-FR');
    expect(localeFor({ locale: 'es-ES_tradnl' })).toBe('fr-FR');
    expect(localeFor({ locale: 'xx_YY' })).toBe('fr-FR');
  });

  it('is undefined when nothing is usable, so Intl uses its own default', () => {
    vi.stubGlobal('navigator', { language: '' });
    expect(localeFor(undefined)).toBeUndefined();
    vi.stubGlobal('navigator', undefined);
    expect(localeFor({ locale: '' })).toBeUndefined();
  });
});

describe('firstDayFor', () => {
  it('takes the day from a region the core could read', () => {
    expect(firstDayFor({ locale: 'en-US', firstDay: 0, hour24: false })).toBe(0);
    expect(firstDayFor({ locale: 'de-DE', firstDay: 1, hour24: true })).toBe(1);
    expect(firstDayFor({ locale: 'ar-EG', firstDay: 6, hour24: false })).toBe(6);
  });

  it('is undefined when there is no region, or the core could not read one', () => {
    expect(firstDayFor(undefined)).toBeUndefined();
    expect(firstDayFor(null)).toBeUndefined();
    expect(firstDayFor({ locale: '', firstDay: 0, hour24: false })).toBeUndefined();
  });

  it('is undefined for a day that is not a day', () => {
    expect(firstDayFor({ locale: 'en-US', firstDay: 7, hour24: false })).toBeUndefined();
    expect(firstDayFor({ locale: 'en-US', firstDay: -1, hour24: false })).toBeUndefined();
    expect(firstDayFor({ locale: 'en-US', firstDay: 1.5, hour24: false })).toBeUndefined();
    expect(firstDayFor({ locale: 'en-US', firstDay: Number.NaN, hour24: false })).toBeUndefined();
  });
});

describe('hourCycleOf', () => {
  it('names the cycle', () => {
    expect(hourCycleOf(true)).toBe('h23');
    expect(hourCycleOf(false)).toBe('h12');
  });

  it('prints midnight as 00:05 on a 24-hour clock, whatever the locale', () => {
    const midnight = new Date(2026, 0, 1, 0, 5);
    for (const tag of ['en-US', 'en-GB', 'de-DE', 'ja-JP']) {
      const text = new Intl.DateTimeFormat(tag, { hour: '2-digit', minute: '2-digit', hourCycle: hourCycleOf(true) }).format(midnight);
      expect(text).toBe('00:05');
    }
  });

  it('prints midnight as 12:05 on a 12-hour clock', () => {
    const midnight = new Date(2026, 0, 1, 0, 5);
    const text = new Intl.DateTimeFormat('en-US', { hour: 'numeric', minute: '2-digit', hourCycle: hourCycleOf(false) }).format(midnight);
    // Newer ICU puts a narrow no-break space before AM.
    expect(text.replace(/\s/g, ' ')).toBe('12:05 AM');
  });
});

describe('textDirection', () => {
  it('is rtl for right-to-left languages', () => {
    for (const tag of ['ar', 'ar-SA', 'he', 'he-IL', 'fa-IR', 'ur-PK', 'ps', 'sd', 'ug', 'yi', 'dv', 'ckb']) {
      expect(textDirection(tag), tag).toBe('rtl');
    }
  });

  it('is ltr for the rest', () => {
    for (const tag of ['en-US', 'de-DE', 'ja-JP', 'zh-Hans', 'ru', 'hi-IN', 'tr-TR']) {
      expect(textDirection(tag), tag).toBe('ltr');
    }
  });

  it('is ltr for anything unreadable', () => {
    expect(textDirection(undefined)).toBe('ltr');
    expect(textDirection('')).toBe('ltr');
    expect(textDirection('xx_YY')).toBe('ltr');
  });
});

describe('hour24Of', () => {
  it('is the person\'s own choice when they made one', () => {
    expect(hour24Of(true, { hour24: false })).toBe(true);
    expect(hour24Of(false, { hour24: true })).toBe(false);
  });

  it('does as Windows does until they choose: absent and null both mean follow', () => {
    expect(hour24Of(null, { hour24: true })).toBe(true);
    expect(hour24Of(undefined, { hour24: true })).toBe(true);
    expect(hour24Of(null, { hour24: false })).toBe(false);
  });

  it('is a 12-hour clock when the core said nothing at all', () => {
    expect(hour24Of(undefined, undefined)).toBe(false);
    expect(hour24Of(null, null)).toBe(false);
  });
});

describe('dayText', () => {
  // Noon UTC, so that the day is the same in every time zone from UTC-11 to UTC+11.
  const noon = Date.UTC(2026, 11, 24, 12) / 1000;

  it('writes a day in the regional format', () => {
    expect(dayText(noon, 'en-US')).toMatch(/Dec 24, 2026/);
    expect(dayText(noon, 'en-GB')).toMatch(/24 Dec 2026/);
    expect(dayText(noon, 'de-DE')).toMatch(/24\.? Dez\.? 2026/);
  });

  it('is empty for no time, for what is no number and for what a date cannot hold', () => {
    for (const value of [null, undefined, Number.NaN, Number.POSITIVE_INFINITY, 1e15, -1e15]) expect(dayText(value, 'en-US')).toBe('');
  });

  it('copes with a tag it was not given in the standard way, and with none', () => {
    expect(dayText(noon, undefined)).not.toBe('');
    expect(dayText(noon, 'not a tag')).toBe('');
  });
});
