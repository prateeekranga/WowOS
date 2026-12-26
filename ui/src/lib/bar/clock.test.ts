import { describe, expect, it } from 'vitest';
import type { ClockForm } from '../types';
import { DATE_FORMS, STACKED_HEIGHT, dateFormatOf, dateTextOf, stacks, widest, zeroOf } from './clock';

// A Thursday, so that a weekday is told apart from a day of the month.
const THURSDAY = new Date(2026, 11, 24, 18, 5, 7);
const FORMS = Object.keys(DATE_FORMS) as ClockForm[];

describe('the five forms of the date', () => {
  const texts = (locale: string) => Object.fromEntries(FORMS.map((form) => [form, dateTextOf(form, locale, THURSDAY)])) as Record<ClockForm, string>;

  it('are the five that the plan names, in the order that Settings offers them', () => {
    expect(FORMS).toEqual(['short', 'day', 'weekday', 'numbers', 'long']);
  });

  it('read Thu, Dec 24 / Dec 24 / Thu / 12/24/2026 / Thursday, December 24 in US English', () => {
    expect(texts('en-US')).toEqual({ short: 'Thu, Dec 24', day: 'Dec 24', weekday: 'Thu', numbers: '12/24/2026', long: 'Thursday, December 24' });
  });

  it('put the day before the month in British English and keep the names', () => {
    expect(texts('en-GB')).toEqual({ short: 'Thu 24 Dec', day: '24 Dec', weekday: 'Thu', numbers: '24/12/2026', long: 'Thursday 24 December' });
  });

  it('are written in the language of the region: German', () => {
    expect(texts('de-DE')).toEqual({ short: 'Do., 24. Dez.', day: '24. Dez.', weekday: 'Do', numbers: '24.12.2026', long: 'Donnerstag, 24. Dezember' });
  });

  it('are written in the language of the region: Japanese, year first and the weekday in a bracket', () => {
    expect(texts('ja-JP')).toEqual({ short: '12月24日(木)', day: '12月24日', weekday: '木', numbers: '2026/12/24', long: '12月24日木曜日' });
  });

  it('are written in the language and the digits of the region: Arabic of Egypt', () => {
    const arabic = texts('ar-EG');
    expect(arabic.weekday).toBe('الخميس');
    expect(arabic.day).toBe('٢٤ ديسمبر');
    // The date in numbers has the region's digits and, between them, the marks that tell a right-to-left text where it runs.
    expect(arabic.numbers.replace(/\p{Cf}/gu, '')).toBe('٢٤/١٢/٢٠٢٦');
    // Every form has the day of the month in the region's digits, except the one that is only the weekday.
    for (const form of ['short', 'day', 'numbers', 'long'] as const) expect(arabic[form], form).toMatch(/٢٤/);
  });

  it('give five different texts in a region that has a short and a long weekday and a numeric date (all but Arabic, which writes both names in full)', () => {
    for (const locale of ['en-US', 'en-GB', 'de-DE', 'ja-JP']) expect(new Set(Object.values(texts(locale))).size, locale).toBe(5);
  });

  it('follow the browser when no region is known', () => {
    expect(dateFormatOf('short', undefined).format(THURSDAY)).toBe(new Intl.DateTimeFormat(undefined, { weekday: 'short', day: 'numeric', month: 'short' }).format(THURSDAY));
  });

  it('keep `short` as the bar has always told the date, which is what a person who changes nothing sees', () => {
    expect(DATE_FORMS.short).toEqual({ weekday: 'short', day: 'numeric', month: 'short' });
  });
});

describe('the clock on two lines', () => {
  it('needs 26 pixels of height, a date to put under the time, and a person who asked for it', () => {
    expect(STACKED_HEIGHT).toBe(26);
    expect(stacks(true, true, 26)).toBe(true);
    expect(stacks(true, true, 40)).toBe(true);
    expect(stacks(true, true, 25)).toBe(false);
    expect(stacks(true, true, 22)).toBe(false);
    expect(stacks(true, false, 30)).toBe(false);
    expect(stacks(false, true, 30)).toBe(false);
  });

  it('is off for a person who changes nothing: the bar is 28 high and the clock is one line', () => {
    expect(stacks(false, true, 28)).toBe(false);
  });
});

describe('the width that the clock keeps', () => {
  it('writes every digit of the time as a zero, and nothing else is changed', () => {
    expect(widest('6:48:07 PM', '0')).toBe('0:00:00 PM');
    expect(widest('Fri, Dec 25', '0')).toBe('Fri, Dec 00');
    expect(widest('10:00', '0')).toBe('00:00');
  });

  it('does not change the length of the text, so a time with one digit of hour does not take the room of two', () => {
    for (const text of ['9:05 AM', '10:05 AM', '23:59:59', '0:00']) expect(widest(text, '0')).toHaveLength(text.length);
    expect(widest('9:05 AM', '0')).not.toBe(widest('10:05 AM', '0'));
  });

  it('leaves text with no digits as it is', () => {
    expect(widest('noon', '0')).toBe('noon');
    expect(widest('', '0')).toBe('');
  });

  it('writes digits of other scripts with the zero of their own', () => {
    // Arabic-Indic digits, as a regional format of Egypt may write them.
    expect(widest('٦:٤٨ م', '٠')).toBe('٠:٠٠ م');
    // A digit of another script is a digit, too.
    expect(widest('६:४८', '०')).toBe('०:००');
  });

  it('finds the zero of a format, and Latin digits where the language has no others', () => {
    expect(zeroOf('en-US')).toBe('0');
    expect(zeroOf(undefined)).toMatch(/^\p{Nd}$/u);
    expect(zeroOf('ar-EG')).toMatch(/^\p{Nd}$/u);
    expect(zeroOf('hi-IN-u-nu-deva')).toBe('०');
  });
});
