// How well a name answers what was typed. Plain rules, in order of how sure the match is, so the
// ranking can be explained and tested.

/** Lower case, without accents, so "cafe" finds "Café". */
export function fold(text: string): string {
  return text.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();
}

function words(text: string): string[] {
  return text.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
}

/** The first letters of each word, and of each capitalised part: "Visual Studio Code" gives "vsc". */
function initials(original: string): string {
  return original
    .split(/[^\p{L}\p{N}]+/u)
    .flatMap((word) => word.split(/(?<=\p{Ll})(?=\p{Lu})/u))
    .filter(Boolean)
    .map((part) => fold(part[0]!))
    .join('');
}

/**
 * How tightly the letters of `query` appear, in order, in `text`, starting at the start of a
 * word: 0 when they do not, up to 1. Starting anywhere would match letters buried in the middle
 * of unrelated words, which reads as noise.
 */
function inOrder(query: string, text: string): number {
  let best = 0;
  for (let start = text.indexOf(query[0]!); start >= 0; start = text.indexOf(query[0]!, start + 1)) {
    if (start > 0 && /[\p{L}\p{N}]/u.test(text[start - 1]!)) continue;
    let from = start + 1;
    let last = start;
    let found = true;
    for (const letter of query.slice(1)) {
      const at = text.indexOf(letter, from);
      if (at < 0) {
        found = false;
        break;
      }
      last = at;
      from = at + 1;
    }
    if (found) best = Math.max(best, query.length / (last - start + 1));
  }
  return best;
}

/**
 * Scores `text` against `query`: 0 means no match, 100 means they are the same.
 * Both are compared without case or accents.
 */
export function score(query: string, text: string): number {
  const q = fold(query).trim();
  const t = fold(text);
  if (q === '' || t === '') return 0;
  if (t === q) return 100;
  // A shorter name that starts the same way is the likelier one.
  const tail = Math.min(10, (t.length - q.length) * 0.2);
  if (t.startsWith(q)) return 90 - tail;

  const parts = words(t);
  if (parts.some((word) => word.startsWith(q))) return 78 - tail;

  const typed = words(q);
  if (typed.length > 1 && typed.every((one) => parts.some((word) => word.startsWith(one)))) return 74 - tail;

  if (q.length >= 2 && initials(text).startsWith(q)) return 70;
  if (t.includes(q)) return 60 - tail;
  if (typed.length > 1 && typed.every((one) => t.includes(one))) return 52 - tail;

  if (q.length >= 3 && !q.includes(' ')) {
    const tight = inOrder(q, t);
    // Letters scattered across a long name are a coincidence, not a match.
    if (tight >= 0.5) return 25 + tight * 20;
  }
  return 0;
}

/**
 * What was typed, without the one word that nothing knows, so that the others can still be answered: "chrome zzz" is "chrome". Null when
 * there is only one word, when every word is known (the text then has nothing to let go of), or when two or more are unknown: that is not a
 * slip of one word but a sentence of nonsense, and nothing is offered for it. `knows` says whether anything at all answers a single word.
 */
export function leaveUnknown(typed: string, knows: (word: string) => boolean): string | null {
  const words = typed.split(/\s+/).filter(Boolean);
  if (words.length < 2) return null;
  const unknown = words.filter((word) => !knows(word));
  if (unknown.length !== 1) return null;
  const at = words.indexOf(unknown[0]!);
  return words.filter((_, i) => i !== at).join(' ');
}
