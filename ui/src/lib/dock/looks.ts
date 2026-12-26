import type { Change } from '../settings/change.svelte';
import type { Settings, DockShelf, StripGlass } from '../types';

// The four looks of the dock, each a set of five settings that a card on the Dock page writes together: a click on a card changes the shelf, its
// distance from the edge, its roundness, the space between the icons and the strength of the glass with one command, so that Windows lays its
// windows out once and not five times. Every one of the values is inside what the core accepts, which the test of this file asks the table of
// settings.

export const LOOK_NAMES = ['shelf', 'capsule', 'ledge', 'bare'] as const;
export type LookName = (typeof LOOK_NAMES)[number];

/** The five settings a look sets, under the names the core knows them by (without `dock.`). */
export interface LookValues {
  shelf: DockShelf;
  edgeGap: number;
  roundness: number;
  spacing: number;
  glass: StripGlass;
}

/**
 * Shelf is the dock as it has always been. Capsule floats a little higher, is round at both ends, has more room between the icons and lighter
 * glass. Ledge is joined to the edge of the screen, less round and darker, so that it reads as part of the screen. Bare has no shelf at all: the
 * icons stand on the wallpaper, each with its ring.
 */
export const LOOKS: Readonly<Record<LookName, LookValues>> = {
  shelf: { shelf: 'free', edgeGap: 6, roundness: 32, spacing: 1, glass: 'same' },
  capsule: { shelf: 'free', edgeGap: 10, roundness: 50, spacing: 1.5, glass: 'thin' },
  ledge: { shelf: 'edge', edgeGap: 6, roundness: 22, spacing: 1, glass: 'dense' },
  bare: { shelf: 'none', edgeGap: 6, roundness: 32, spacing: 1, glass: 'same' },
};

/** The look whose five values are all the person's, or null when they match none (a slider has been moved since, as the card shows by marking none). */
export function lookOfDock(dock: Pick<Settings['dock'], keyof LookValues>): LookName | null {
  return LOOK_NAMES.find((name) => (Object.keys(LOOKS[name]) as (keyof LookValues)[]).every((key) => LOOKS[name][key] === dock[key])) ?? null;
}

/** What one `change_settings` is given to put a look in force: all five, so that nothing of an earlier look is left behind. No undo is asked for. */
export function changesFor(name: LookName): Change[] {
  return (Object.entries(LOOKS[name]) as [keyof LookValues, unknown][]).map(([key, value]) => ({ path: `dock.${key}`, value }));
}

/** Whether a word is the name of a look, for a card that hands the word back as text. */
export function isLook(word: string): word is LookName {
  return (LOOK_NAMES as readonly string[]).includes(word);
}
