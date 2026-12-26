// The rules of a list in which some things are shown, in the order the person chose, and the rest are not shown. The Settings window's
// `Arrange` part draws and changes such a list (the modules of the Control Hub); the menu bar's right-click menu uses the same rules.
//
// A list holds words. `usual` is every word there is, in the order they come in when nobody has chosen. The list that is stored (`shown`)
// holds only the words that are on, in the person's order; it may hold a word `usual` does not know (a file from another version) or a word
// twice, and every function here ignores those, so a damaged list never breaks a page. Nothing here changes what it is given.

/** One line of the list as it is drawn: a word and whether it is shown. */
export interface Line {
  word: string;
  on: boolean;
}

/** `shown` as it counts: only the words `usual` knows, each once, in the order given. */
export function cleaned(shown: readonly string[], usual: readonly string[]): string[] {
  const seen = new Set<string>();
  const kept: string[] = [];
  for (const word of shown) {
    if (!usual.includes(word) || seen.has(word)) continue;
    seen.add(word);
    kept.push(word);
  }
  return kept;
}

/** All lines in the order they are drawn: the shown words in the person's order, then the others in the usual order. */
export function lines(shown: readonly string[], usual: readonly string[]): Line[] {
  const on = cleaned(shown, usual);
  const off = usual.filter((word) => !on.includes(word));
  return [...on.map((word) => ({ word, on: true })), ...off.map((word) => ({ word, on: false }))];
}

/** What the list looked like when the first line was switched, kept until the hand has left it. */
export interface Still {
  /** Every word, in the order the lines were drawn. */
  order: readonly string[];
  /** The words that were on then. */
  on: readonly string[];
}

/** The lines while the list keeps still: each stays where it was drawn, or the next one would slide under the pointer and a second click would hit it. */
export function stillLines(still: Still | null, shown: readonly string[], usual: readonly string[]): Line[] {
  // Another choice of words than when it was drawn: then there is nothing to keep.
  if (!still || still.order.length !== usual.length || !usual.every((word) => still.order.includes(word))) return lines(shown, usual);
  return still.order.map((word) => ({ word, on: shown.includes(word) }));
}

/**
 * The list with `word` switched on again while it keeps still: a word that was on when it was drawn goes back to where it was among the others,
 * and one that was off goes where `switchedOn` puts it.
 */
export function switchedBack(still: Still, shown: readonly string[], usual: readonly string[], word: string): string[] {
  return switchedOn(shown, still.on.includes(word) ? still.order : usual, word);
}

/**
 * The list with `word` switched on. It goes behind the nearest shown word that comes before it in the usual order, or to the front when
 * no shown word does: so a word comes back near the ones it belongs with, and never in front of one that the usual order puts after it
 * unless nothing is before it. A word that is shown already, or that `usual` does not know, changes nothing.
 */
export function switchedOn(shown: readonly string[], usual: readonly string[], word: string): string[] {
  const list = cleaned(shown, usual);
  const own = usual.indexOf(word);
  if (own < 0 || list.includes(word)) return list;
  let after = -1;
  let nearest = -1;
  list.forEach((other, at) => {
    const place = usual.indexOf(other);
    if (place < own && place > nearest) {
      nearest = place;
      after = at;
    }
  });
  return [...list.slice(0, after + 1), word, ...list.slice(after + 1)];
}

/** The list with `word` switched off. A word that is not shown changes nothing. */
export function switchedOff(shown: readonly string[], usual: readonly string[], word: string): string[] {
  return cleaned(shown, usual).filter((other) => other !== word);
}

/** The list with `word` put at place `to` (counted from 0 among the shown words, and held inside the list). A word not shown changes nothing. */
export function dropped(shown: readonly string[], usual: readonly string[], word: string, to: number): string[] {
  const list = cleaned(shown, usual);
  const from = list.indexOf(word);
  if (from < 0) return list;
  const rest = list.filter((other) => other !== word);
  const at = Math.min(Math.max(Math.trunc(to), 0), rest.length);
  return [...rest.slice(0, at), word, ...rest.slice(at)];
}

/** The list with `word` moved `by` places (-1 up, 1 down); at either end it stays. */
export function moved(shown: readonly string[], usual: readonly string[], word: string, by: number): string[] {
  const from = cleaned(shown, usual).indexOf(word);
  return from < 0 ? cleaned(shown, usual) : dropped(shown, usual, word, from + by);
}

/** True when the two lists hold the same words in the same order. */
export function sameList(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((word, at) => word === b[at]);
}
