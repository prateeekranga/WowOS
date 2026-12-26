import { t, type StringKey } from '../strings';
import { kindWord, plain, spokenFile } from './files';
import type { Result, ResultKind } from './sources';

// What a row of Search says: the words it is drawn with, and the label at its right. They live here, and
// not in the page, so that the hidden status line can speak the best match in the very words that are on
// screen, and so that the rule for a conversion is written once and tested.

/** A unit conversion such as "12 km in miles". It is a `sum` for ranking and for the clipboard, but it is read differently. */
export function isConversion(result: Result): boolean {
  return result.key === 'conversion';
}

const kinds: Record<ResultKind, StringKey> = {
  app: 'search.kind.app',
  window: 'search.kind.window',
  setting: 'search.kind.setting',
  action: 'search.kind.action',
  sum: 'search.kind.sum',
  web: 'search.kind.web',
  file: 'search.kind.file',
};

/**
 * The string for the label at the right of a row: "App", "Windows Settings", "WowOS Settings", "Calculator", "Conversion", and for
 * a file or folder the plain word "File" or "Folder" (the row itself draws the ending in capitals: `kindWords`).
 */
export function kindKey(result: Result): StringKey {
  if (result.file) return kindWord(result.file);
  // A page of Settings is Windows' or ours: ours is opened by the core and not by an address.
  if (result.kind === 'setting' && result.run.do === 'action') return 'search.kind.own';
  return isConversion(result) ? 'search.kind.conversion' : kinds[result.kind];
}

/**
 * The main text of a row as it is drawn. A sum reads "= 4"; a conversion reads "12 km = 7.456454 mi",
 * with how the question was understood in front of the answer so that a wrong reading ("90 m" taken as
 * minutes, "8 oz" as fluid ounces) can be caught; the web row says what it will search for.
 */
export function titleOf(result: Result): string {
  // A name comes from outside; the characters that could turn its ending around are shown as what they are.
  if (result.kind === 'file') return plain(result.title);
  if (result.kind === 'sum') return isConversion(result) && result.detail ? `${result.detail} = ${result.title}` : `= ${result.title}`;
  if (result.kind === 'web' && result.key === 'web') return t('search.web', { query: result.title });
  return result.title;
}

/**
 * What the hidden status line says for a row. A sum is drawn "= 4" and a conversion "12 km = 7.456454 mi",
 * but a screen reader may drop or misread the "=", so they are said in words: "result 4" and "12 km equals
 * 7.456454 mi". A file is said as its name, its kind and its place. Every other row is said as it is drawn.
 */
export function spokenOf(result: Result): string {
  if (result.kind === 'file') return spokenFile(result);
  if (result.kind !== 'sum') return titleOf(result);
  return isConversion(result) && result.detail
    ? t('search.spoken.conversion', { from: result.detail, result: result.title })
    : t('search.spoken.sum', { result: result.title });
}
