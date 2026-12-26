// What the parts share: the ids that tie a row's words to its control, the words and the value of a row found from its name, and the arrow
// keys of a group of radio buttons. A part takes `at`, the name of a setting (or of a row that is none: `windows.theme`), and everything else
// comes from here.

import { noteOf, placeOf } from '../../../lib/settings/places';
import { entryOf, valueOf, wordsOf } from '../../../lib/settings/table';
import { radioAfter } from '../../../lib/roving';
import { shell } from '../../../lib/state.svelte';
import { t, type StringKey } from '../../../lib/strings';

// Ids that tie a row's words to its control, from the row's name (each row is on screen once at a time).
export const rowId = (at: string) => `row-${at.replaceAll('.', '-')}`;
export const noteId = (at: string) => `${rowId(at)}-note`;
export const doId = (at: string) => `${rowId(at)}-do`;

/** An `aria-describedby` value from the ids that exist. */
export const describe = (...ids: (string | undefined)[]) => ids.filter(Boolean).join(' ') || undefined;

/** The id of the note of a row, for a control to be described by: undefined while the row has none. */
export function aboutOf(at: string): string | undefined {
  const place = placeOf(at);
  return place && noteOf(place, shell.s) ? noteId(at) : undefined;
}

/** The title of a row, as the control that is in it is named. Empty for a name with no place. */
export function titleOf(at: string): string {
  const place = placeOf(at);
  return place ? t(place.title) : '';
}

/** What the setting holds now (undefined before the state has come, and for a name that is no setting). */
export function valueNow(at: string): unknown {
  return shell.s ? valueOf(shell.s.settings, at) : undefined;
}

/** One word of a setting with its name: the words of the table in the table's order, unless the page says which and in what order. */
export interface Choice {
  value: string;
  text: string;
}

/** The name of a word of a setting, from the place of the row; a word with no name is shown as it is, which a test will not let pass. */
export function labelOf(at: string, word: string): string {
  const key = placeOf(at)?.choices?.[word];
  return key ? t(key) : word;
}

/** The choices a row of words offers: the table's words, or the ones given (in the order given, and only if the table has them). */
export function choicesOf(at: string, words?: readonly string[]): Choice[] {
  const known = wordsOf(at);
  const wanted = words === undefined ? known : words.filter((word) => known.includes(word));
  return wanted.map((word) => ({ value: word, text: labelOf(at, word) }));
}

/**
 * The whole numbers of a setting as choices, for a list: the range of the table, and before it the one text for `0` where the table allows it
 * (`zero`: "Automatic", for as many as fit). The values are numbers written as text, which is how a list gives them back.
 */
export function countChoices(at: string, zero: StringKey): Choice[] {
  const entry = entryOf(at);
  const first = entry?.min ?? 0;
  const count = Math.max(0, Math.trunc((entry?.max ?? first) - first) + 1);
  const numbers = Array.from({ length: count }, (_, i): Choice => ({ value: String(first + i), text: String(first + i) }));
  return entry?.zero ? [{ value: '0', text: t(zero) }, ...numbers] : numbers;
}

/** What a list gives back as a text, as the setting takes it: a number for a setting that is a number, else the word. */
export function valueFrom(at: string, text: string): string | number {
  const type = entryOf(at)?.type;
  return type === 'whole' || type === 'number' ? Number(text) : text;
}

/** The range the core accepts for a number setting. */
export function rangeOf(at: string): { min: number; max: number } {
  const entry = entryOf(at);
  return { min: entry?.min ?? 0, max: entry?.max ?? 100 };
}

/** The radio that an arrow key goes to from the one that has the focus, or null when the key is no arrow (or is pressed with Alt, Ctrl or Meta). */
function radioFor(e: KeyboardEvent): HTMLElement | null {
  if (e.altKey || e.ctrlKey || e.metaKey) return null;
  const here = e.currentTarget as HTMLElement;
  const radios = [...(here.parentElement?.querySelectorAll<HTMLElement>('[role=radio]') ?? [])];
  const at = radioAfter(e.key, radios.indexOf(here), radios.length);
  if (at === null) return null;
  e.preventDefault();
  return radios[at] ?? null;
}

/** Arrow keys move through a group of radio buttons and choose as they go, as radio buttons do. Put on each radio of the group. */
export function arrows(e: KeyboardEvent): void {
  const next = radioFor(e);
  next?.focus();
  next?.click();
}

/**
 * The arrow keys of a group where a choice is a big step (a ready-made style moves twenty settings): they only move the focus, and the choice is
 * made by Space or Enter, which a button answers by itself. Put on each radio of the group.
 */
export function arrowsFocus(e: KeyboardEvent): void {
  radioFor(e)?.focus();
}
