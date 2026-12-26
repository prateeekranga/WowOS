// Finds rows by what a person types: "make the dock smaller", "clock seconds", "24", "transparent". Each word has to be found somewhere in
// the row (its title, the other words, its note, the name of its page), in any order, and what is found in the title counts most, then the
// other words, then the note. A title is measured with the sums of Search (`lib/search/rank.ts`). The other texts are lines of words, where the
// place of a word says nothing and letters scattered over the line are no match (`among`). A word that no row has as it was typed still finds
// its own: by its stem ("hiding" is "hide"), or when it is one letter wrong ("clock" is not "click", because a row has "clock"). When nothing
// answers a whole sentence, one word that nothing knows is let go of ("clock zebra" is "clock"), and failing that, in a sentence of three words or
// more, the rows that have half of its words or more are offered ("put the dock on the left": no row has "put", and the row of the position of
// the dock has the others).

import { fold, leaveUnknown, score } from '../search/rank';
import { t } from '../strings';
import type { AppInfo, ShellState } from '../types';
import { PAGES } from './pages';
import type { Place } from './place';
import { allPlaces, here, noteOf } from './places';

/** One row that answers, with how well. The best come first. */
export interface Found {
  name: string;
  place: Place;
  score: number;
}

/** How much a word found in each part of a row is worth. */
const WEIGHT = { title: 1, also: 0.75, note: 0.5, page: 0.35 } as const;

/** What a word is worth among other words: the whole word, the beginning of one, or a piece from the middle of one. */
const AMONG = { whole: 78, start: 72, inside: 55 } as const;

/** What it is worth when a word is only one letter wrong, or has another ending: less than any plain match of a title, more than a scattered one. */
const NEAR = 40;

/**
 * What a word is worth on top when the page of the row is called by it too, as a part of what it is found with there: between rows that answer equally
 * well, the one on the page of that name is meant ("hub" is the look of the Control Hub, not a symbol of the menu bar; "corners" are the screen's).
 */
const OWN_PAGE = 0.06;

/** What is added when all that was typed, as it stands, is among the other words of a row: "dark mode", "hard to read". */
const PHRASE = 25;

/** What a row counts for that only shows what Windows says: a person who looks for something to change is not sent there first. */
const ONLY_SHOWS = 0.6;

/** Words that say nothing about which setting is meant ("make the dock smaller"). A word of one letter says nothing either. */
const SMALL = new Set([
  ...['a', 'an', 'and', 'are', 'as', 'at', 'be', 'by', 'can', 'do', 'does', 'for', 'from', 'get', 'how', 'i', 'if', 'in', 'into', 'is', 'it'],
  ...['its', 'let', 'make', 'me', 'my', 'need', 'of', 'off', 'on', 'or', 'please', 'so', 'than', 'that', 'the', 'then', 'this', 'to', 'turn'],
  ...['up', 'use', 'want', 'we', 'what', 'where', 'which', 'with', 'would', 'you', 'your'],
]);

/** The words that count in what was typed, folded. A number counts however short. */
export function wordsOf(text: string): string[] {
  return fold(text)
    .split(/[^\p{L}\p{N}]+/u)
    .filter((word) => word !== '' && !SMALL.has(word) && (word.length > 1 || /\p{N}/u.test(word)));
}

/** The words of a line of words, folded. */
function split(text: string): string[] {
  return fold(text).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
}

/** How well a word is found in a line of words, where neither its place in the line nor the length of the line says anything. */
function among(word: string, text: string): number {
  const own = split(text);
  if (own.includes(word)) return AMONG.whole;
  if (own.some((one) => one.startsWith(word))) return AMONG.start;
  return word.length >= 3 && own.some((one) => one.includes(word)) ? AMONG.inside : 0;
}

/** Whether two words differ by one letter put in, left out or changed, or by two neighbouring letters swapped. */
function oneOff(a: string, b: string): boolean {
  if (a === b) return true;
  if (Math.abs(a.length - b.length) > 1) return false;
  let at = 0;
  while (at < a.length && at < b.length && a[at] === b[at]) at++;
  if (a.length === b.length) {
    return a.slice(at + 1) === b.slice(at + 1) || (a[at] === b[at + 1] && a[at + 1] === b[at] && a.slice(at + 2) === b.slice(at + 2));
  }
  const [long, short] = a.length > b.length ? [a, b] : [b, a];
  return long.slice(at + 1) === short.slice(at);
}

/**
 * What a word may be without the ending that a person puts on it: "searching" and "searched" are "search", "logs" are "log", "hiding" is "hide"
 * (the e that the ending took is put back) and "bigger" is "big" (the letter that it doubled is taken away). Each has three letters or more, and
 * only counts where a row has it as a whole word, so a stem that is no word finds nothing.
 */
function stemsOf(word: string): string[] {
  const stems = new Set<string>();
  for (const ending of ['ing', 'est', 'er', 'ed', 'en', 'es', 's']) {
    if (!word.endsWith(ending)) continue;
    const rest = word.slice(0, -ending.length);
    for (const stem of [rest, `${rest}e`, /(.)\1$/.test(rest) ? rest.slice(0, -1) : rest]) if (stem.length >= 3) stems.add(stem);
  }
  return [...stems];
}

/**
 * How well one typed word answers a part of a row. When `near` (no row has the word as it was typed) also: 40 when the text has its stem for a
 * word, or, in a title and among the other words, a word that is one letter off. A note is a sentence, and among so many words there is always one
 * that is nearly like another ("reset" and "Rest the pointer on ...").
 */
function wordScore(word: string, part: Part, near: boolean): number {
  const plain = part.of === 'title' ? score(word, part.text) : among(word, part.text);
  if (plain > 0 || !near || word.length < 3) return plain;
  const stems = stemsOf(word);
  const close = part.of === 'title' || part.of === 'also';
  // Three letters are few to be wrong in: the first of them has to be right ("dok" is "dock").
  const alike = (own: string) => own.length >= 4 && (word.length > 3 || own[0] === word[0]) && oneOff(word, own);
  return split(part.text).some((own) => stems.includes(own) || (close && alike(own))) ? NEAR : 0;
}

/** A text of a row that a word can be found in: which one it is, and what it says. */
type Part = { of: keyof typeof WEIGHT; text: string };

/** A row to look in: its name and place, and its texts. */
type Row = { name: string; place: Place; parts: Part[] };

/**
 * The rows that have at least `least` of `words` (those of `typed` that count), each found somewhere in the row, best first. A word that is not
 * found counts for nothing. `near` holds the words that may be found by their stem or one letter off.
 */
function answering(typed: string, words: string[], rows: Row[], least: number, near: ReadonlySet<string>): Found[] {
  const found: Found[] = [];
  const whole = ` ${split(typed).join(' ')} `;
  for (const { name, place, parts } of rows) {
    let total = 0;
    let have = 0;
    for (const word of words) {
      const best = Math.max(...parts.map((part) => WEIGHT[part.of] * wordScore(word, part, near.has(word))));
      if (best > 0) have++;
      total += best;
      // A piece from the middle of the name is not the name ("all" in Wallpaper).
      const named = Math.max(...parts.filter((part) => part.of === 'page').map((part) => among(word, part.text)));
      if (best > 0 && named >= AMONG.start) total += OWN_PAGE * named;
    }
    if (have < least) continue;
    // A phrase that is the start of the title is the likeliest row of all: "dock size" for "Dock size".
    const phrase = words.length > 1 ? score(words.join(' '), t(place.title)) : 0;
    const said = words.length > 1 && place.also && ` ${split(t(place.also)).join(' ')} `.includes(whole) ? PHRASE : 0;
    // A row that only shows something is behind the others, unless it was asked for by its name: "windows accent color".
    const less = place.shows && phrase < 80 ? ONLY_SHOWS : 1;
    found.push({ name, place, score: (total / words.length + phrase / 10 + said) * less });
  }
  // Stable: rows of equal worth stay in the order of their pages and files.
  return found.sort((a, b) => b.score - a.score);
}

/**
 * The rows that answer `text`, best first. A row that is not there now (`when` says no) is not offered, and nor is a setting that has no row
 * yet, so that finding a row never leads to one that is not shown. `text` with nothing in it that counts answers nothing.
 */
export function findPlaces(text: string, s: ShellState, info: AppInfo | null): Found[] {
  const typed = wordsOf(text);
  if (typed.length === 0) return [];
  const rows: Row[] = [];
  for (const [name, place] of allPlaces()) {
    if (!here(name, s, info)) continue;
    const note = noteOf(place, s);
    rows.push({
      name,
      place,
      parts: [
        { of: 'title', text: t(place.title) },
        { of: 'also', text: place.also ? t(place.also) : '' },
        { of: 'note', text: note ? t(note) : '' },
        { of: 'page', text: t(PAGES.find((page) => page.id === place.page)!.label) },
      ],
    });
  }
  // A word that is in some row as it was typed is what the person means: it does not also find rows by a word that is only like it.
  const near = new Set(typed.filter((word) => !rows.some((row) => row.parts.some((part) => among(word, part.text) > 0))));
  const exact = answering(text, typed, rows, typed.length, near);
  if (exact.length > 0) return exact;
  // One word that nothing knows is a slip and does not empty the list: "clock zebra" is "clock". Two such words are no slip.
  const rest = leaveUnknown(typed.join(' '), (word) => rows.some((row) => row.parts.some((part) => wordScore(word, part, true) > 0)));
  if (rest !== null) {
    const kept = answering(rest, rest.split(' '), rows, rest.split(' ').length, near);
    if (kept.length > 0) return kept;
  }
  return typed.length < 3 ? exact : answering(text, typed, rows, Math.ceil(typed.length / 2), near);
}
