// The mark of an open app on the Dock page: one row of four words (None, Dot, Dash, A dot for each window) in place of a switch and a row of three
// words. The table has two settings behind it: `dock.showRunningDots` (marked or not) and `dock.mark` (how). None is the first set to false, so
// that choosing it keeps the way the person had marked before, for the next time.

import type { Change } from './change.svelte';
import type { Settings } from '../types';

export const MARK_WORDS = ['none', 'dot', 'dash', 'windows'] as const;
export type Mark = (typeof MARK_WORDS)[number];

/** The word of the row for the dock's settings. */
export function markOf(dock: Pick<Settings['dock'], 'showRunningDots' | 'mark'>): Mark {
  return dock.showRunningDots ? dock.mark : 'none';
}

/** What a choice writes: the switch alone for None, the switch and the way for the others, in one command. */
export function markChanges(word: Mark): Change[] {
  if (word === 'none') return [{ path: 'dock.showRunningDots', value: false }];
  return [
    { path: 'dock.showRunningDots', value: true },
    { path: 'dock.mark', value: word },
  ];
}

/** Whether a word is one of the row's. */
export function isMark(word: string): word is Mark {
  return (MARK_WORDS as readonly string[]).includes(word);
}
