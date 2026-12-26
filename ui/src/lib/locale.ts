// Which language to write dates in. The web engine's own language (`navigator.language`) is the Windows
// display language, not the regional format the person chose for dates, times and the first day of the
// week, so the core sends that as `appearance.region` (see `Region` in types.ts). It may be missing (an
// older core, or one that could not read it), and Windows sometimes hands over names `Intl` refuses.

import type { Region } from './types';

/**
 * A language tag that `Intl` accepts, written the standard way ("en-gb" becomes "en-GB"), or undefined for
 * anything it does not: empty, "es-ES_tradnl" (a Windows sort-order suffix), "xx_YY", "und". Never throws.
 */
export function localeOf(tag: string | null | undefined): string | undefined {
  if (!tag) return undefined;
  try {
    const locale = new Intl.Locale(tag.trim());
    // "und" (undetermined) is valid but names no language. Some engines say so with an empty language, not "und".
    return !locale.language || locale.language === 'und' ? undefined : locale.toString();
  } catch {
    return undefined;
  }
}

/**
 * The tag to format dates and numbers with: the regional format Windows reports when there is a usable one,
 * otherwise the browser's own language, otherwise undefined (which makes `Intl` use its default).
 * Pass `shell.s?.appearance.region`.
 */
export function localeFor(region: Pick<Region, 'locale'> | null | undefined): string | undefined {
  return localeOf(region?.locale) ?? localeOf(typeof navigator === 'undefined' ? undefined : navigator.language);
}

/**
 * The first day of the week Windows is set to, 0 = Sunday to 6 = Saturday, or undefined when the core did not
 * send a region it could read (then ask the locale: `weekStartOf` in calendar.ts).
 */
export function firstDayFor(region: Region | null | undefined): number | undefined {
  if (!region || region.locale === '') return undefined;
  return Number.isInteger(region.firstDay) && region.firstDay >= 0 && region.firstDay <= 6 ? region.firstDay : undefined;
}

/**
 * The `hourCycle` option for `Intl.DateTimeFormat`. Use it instead of `hour12`, and never pass both:
 * whether `hour12: false` prints 24:05 or 00:05 for midnight depends on the engine, `h23` always prints 00:05.
 */
export function hourCycleOf(hour24: boolean): 'h23' | 'h12' {
  return hour24 ? 'h23' : 'h12';
}

/**
 * Whether times are written with a 24-hour clock: the person's own choice when they made one (`true` or
 * `false`), and what Windows does (`appearance.region.hour24`) when they did not (absent or `null`), and 12-hour
 * when the core said nothing about either.
 */
export function hour24Of(choice: boolean | null | undefined, region: Pick<Region, 'hour24'> | null | undefined): boolean {
  return typeof choice === 'boolean' ? choice : (region?.hour24 ?? false);
}

/** Formatters made so far, by language tag: a date is written for every row of a list, and a formatter costs more than a format. */
const dayFormats = new Map<string, Intl.DateTimeFormat>();

/**
 * A calendar day written in the regional format ("24 Dec 2026", "Dec 24, 2026"), from seconds since 1 January 1970 (UTC).
 * Empty for no time, for one that is not a number, and for one outside what a date can hold. Never throws.
 * `locale` is what `localeFor` gives: a tag that `Intl` accepts, or undefined for the browser's own.
 */
export function dayText(seconds: number | null | undefined, locale: string | undefined): string {
  if (typeof seconds !== 'number' || !Number.isFinite(seconds)) return '';
  // A date holds 8.64e15 milliseconds either way from 1970; anything past that makes an invalid date.
  if (Math.abs(seconds) > 8.64e12) return '';
  const key = locale ?? '';
  let format = dayFormats.get(key);
  if (!format) {
    try {
      format = new Intl.DateTimeFormat(locale, { day: 'numeric', month: 'short', year: 'numeric' });
    } catch {
      return '';
    }
    // The tags are the few the person's Windows can name, but a bound keeps a stream of odd ones from growing the map.
    if (dayFormats.size >= 16) dayFormats.clear();
    dayFormats.set(key, format);
  }
  try {
    return format.format(new Date(seconds * 1000));
  } catch {
    return '';
  }
}

/** Scripts that are written right to left, for engines that cannot say it of a language directly. */
const RTL_SCRIPTS = new Set(['Arab', 'Hebr', 'Thaa', 'Syrc', 'Nkoo', 'Adlm', 'Rohg', 'Mand', 'Samr']);

/** 'rtl' for languages written right to left (Arabic, Hebrew, Persian, Urdu and others), 'ltr' for the rest and for anything unreadable. */
export function textDirection(tag: string | null | undefined): 'ltr' | 'rtl' {
  const usable = localeOf(tag);
  if (!usable) return 'ltr';
  try {
    const locale = new Intl.Locale(usable) as Intl.Locale & {
      getTextInfo?: () => { direction: string };
      textInfo?: { direction: string };
    };
    const info = locale.getTextInfo?.() ?? locale.textInfo;
    if (info) return info.direction === 'rtl' ? 'rtl' : 'ltr';
    return RTL_SCRIPTS.has(locale.maximize().script ?? '') ? 'rtl' : 'ltr';
  } catch {
    return 'ltr';
  }
}
