// The Magnification row of the Dock page: one row of four words (Off, Subtle, Large, Custom) in place of a switch and two sliders. The table has three
// settings behind it (`dock.magnify`, `dock.magnifyScale`, `dock.magnifyReach`); Subtle and Large are two sets of values of the last two, and Custom
// is "whatever the sliders say", which are drawn only then.

import type { Change } from './change.svelte';
import type { Settings } from '../types';

export const MAGNIFY_WORDS = ['off', 'subtle', 'large', 'custom'] as const;
export type Magnification = (typeof MAGNIFY_WORDS)[number];

/** The largest size and the reach that Subtle and Large stand for. Large is what the dock comes as. */
export const PRESETS = {
  subtle: { scale: 1.3, reach: 2 },
  large: { scale: 1.7, reach: 2.6 },
} as const;

/** Two numbers of the table are the same when they are within what a slider can tell apart (its steps are a tenth). */
const same = (a: number, b: number) => Math.abs(a - b) < 0.005;

/**
 * Whether the person asked for Custom in this window. It is the window's and not the shell's, because Custom is "the sliders", and a slider
 * can be pulled to the values of Subtle or Large: the sliders must stay while the thumb is on them, and not vanish from under it.
 */
export const asked = $state({ custom: false });

/** The word of the row for the dock's settings: Off, a preset when both numbers are one of the two, else Custom (also while Custom was asked for). */
export function magnificationOf(dock: Pick<Settings['dock'], 'magnify' | 'magnifyScale' | 'magnifyReach'>, custom = asked.custom): Magnification {
  if (!dock.magnify) return 'off';
  if (custom) return 'custom';
  for (const word of ['subtle', 'large'] as const) {
    if (same(dock.magnifyScale, PRESETS[word].scale) && same(dock.magnifyReach, PRESETS[word].reach)) return word;
  }
  return 'custom';
}

/**
 * What a choice writes, all in one command so that the dock is laid out once. Subtle and Large write their two numbers; Off only switches it off,
 * which keeps the numbers for the next time; Custom keeps the numbers as they are and only switches magnification on if it was off.
 */
export function magnifyChanges(word: Magnification, dock: Pick<Settings['dock'], 'magnify'>): Change[] {
  if (word === 'off') return [{ path: 'dock.magnify', value: false }];
  if (word === 'custom') return dock.magnify ? [] : [{ path: 'dock.magnify', value: true }];
  return [
    { path: 'dock.magnify', value: true },
    { path: 'dock.magnifyScale', value: PRESETS[word].scale },
    { path: 'dock.magnifyReach', value: PRESETS[word].reach },
  ];
}

/** Whether a word is one of the row's. */
export function isMagnification(word: string): word is Magnification {
  return (MAGNIFY_WORDS as readonly string[]).includes(word);
}
