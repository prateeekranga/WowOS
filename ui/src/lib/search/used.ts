import type { UsedEntry } from '../types';
import type { Result } from './sources';

// What Search learns of what is opened from it, and what that is worth in the ranking. The core keeps the weights (`src-tauri/src/used.rs`), tells
// Search the heaviest hundred when it opens (`surface://show`, only while learning is on), and refuses anything that may not be learned; the page
// says only what the core would take, so that nothing is sent that is bound to be refused. Nothing typed is ever part of it.

/** The dock's own places that a row can stand for (`PLACES` of the core). */
export const LEARNED_PLACES = ['files', 'downloads', 'bin'] as const;

/**
 * The actions that can be learned (`ACTIONS` of the core): each only opens something of WowOS's or changes the look, and none can lose anything.
 * Power, quitting and the rest are never learned, however often they are used.
 */
export const LEARNED_ACTIONS = ['toggle-theme', 'show-desktop', 'open-grid', 'open-overview', 'open-app-overview', 'open-hub', 'open-today', 'next-wallpaper'] as const;

/** The most that Search is told of when it opens (`MOST_SHOWN` of the core), and the most often-opened rows shown before anything is typed. */
export const MOST_USED = 100;
export const MOST_OFTEN = 6;

/** The most that habit can add to the points of a match. */
const MOST_BOOST = 14;
/** What a name must score to begin with the text that was typed, and so never to be passed by a name that only has the text inside: `90 - 10` at worst. */
const BEGINS = 80;
/** The highest a name that does not begin with the text can come to by habit: below every name that does. */
const BELOW_BEGINNING = BEGINS - 1;

/** The longest `what` the core keeps (`MOST_WHAT`), so that nothing long is ever sent or believed. */
const MOST_WHAT = 200;

/**
 * Whether this is something that may be learned, by the rule of the core (`used::allowed`) as far as the page can know it: an app (the core also asks
 * whether it is installed), one of the dock's places, a page of Windows' own Settings, one of a few actions. A word that is not one of these is
 * neither sent nor believed, so that what is told to the page cannot make a power action or a file rank higher.
 */
export function learnable(what: string): boolean {
  if (what === '' || what.length > MOST_WHAT || /\p{Cc}/u.test(what)) return false;
  const colon = what.indexOf(':');
  const [kind, id] = [what.slice(0, colon), what.slice(colon + 1)];
  if (colon < 0 || id === '') return false;
  if (kind === 'app') return true;
  if (kind === 'item') return (LEARNED_PLACES as readonly string[]).includes(id);
  if (kind === 'setting') return /^ms-settings:[A-Za-z0-9_.-]+$/.test(id);
  return kind === 'action' && (LEARNED_ACTIONS as readonly string[]).includes(id);
}

/**
 * What the core is told when this row has been run, or null for a row that may not be learned: an app, one of the dock's places, a page of Windows'
 * own Settings, and a few actions of WowOS. Never a file, a window, a sum, something typed, a web search, power or quitting.
 */
export function whatOf(result: Pick<Result, 'key' | 'run'>): string | null {
  const { key, run } = result;
  const ofRow = run.do === 'app' ? `app:${run.id}` : run.do === 'item' ? `item:${run.id}` : run.do === 'uri' ? `setting:${run.uri}` : run.do === 'action' ? `action:${run.id}` : null;
  return ofRow !== null && key === ofRow && learnable(key) ? key : null;
}

/** The weight of each thing that was told, by the key of its row. Anything that may not be learned, or is not a plain positive number, is left out. */
export function weightsOf(used: readonly UsedEntry[] | undefined): ReadonlyMap<string, number> {
  const weights = new Map<string, number>();
  for (const { what, weight } of used ?? []) {
    if (typeof what === 'string' && typeof weight === 'number' && Number.isFinite(weight) && weight > 0 && learnable(what)) weights.set(what, weight);
  }
  return weights;
}

/** What a weight is worth in points: nothing for nothing, and never as much as `MOST_BOOST` however often a thing was opened. */
export function boost(weight: number): number {
  return weight > 0 ? (MOST_BOOST * weight) / (weight + 3) : 0;
}

/**
 * The points of a match once habit is counted: habit decides among good matches. A name that begins with the text keeps all of its boost; one that
 * only has the text inside it, or at the start of a later word, comes at most just below the least a beginning can score, so that an app that is
 * opened all the time still never passes one whose name begins with what was typed.
 */
export function learnedPoints(points: number, weight: number | undefined): number {
  if (weight === undefined || points <= 0) return points;
  const more = boost(weight);
  return points >= BEGINS ? points + more : Math.max(points, Math.min(points + more, BELOW_BEGINNING));
}

/** The rows to show before anything is typed: those that were opened most, the heaviest first, at most `most`. */
export function heaviest<T extends { key: string }>(rows: readonly T[], weights: ReadonlyMap<string, number>, most = MOST_OFTEN): T[] {
  return rows
    .map((row, at) => ({ row, at, weight: weights.get(row.key) ?? 0 }))
    .filter((one) => one.weight > 0)
    .sort((a, b) => b.weight - a.weight || a.at - b.at)
    .slice(0, most)
    .map((one) => one.row);
}
