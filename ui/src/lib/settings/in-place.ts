// What the switch "Hide the Windows taskbar" of a start beside the taskbar (`--beside`) shows and says, from what the core says (`AppInfo.trialLeft`) and what the
// setting holds. Kept apart from the row so that it can be tried without a screen. The core decides everything (it counts the 20 seconds and
// puts the taskbar back); the page only shows it, and counts down for the eye between two answers of the core.

/** The switch is off; a start was sent and not yet answered; the question is up; the taskbar stays hidden (the setting is yes). */
export type InPlaceLook = 'off' | 'starting' | 'asking' | 'kept';

/**
 * How long a start may go unanswered before the page asks by itself. The core answers every one, so this is for an answer that got lost; it is longer
 * than the core may take, which waits up to five seconds for the second program that watches over the taskbar (`READY_WAIT` in `guard.rs`).
 */
export const STARTING_PATIENCE = 10_000;

/** How long after its own count has run out the page waits for the core to say the question is over, before it asks. */
export const LATE = 1500;

export function lookOf(kept: boolean, trialLeft: number | null | undefined, starting: boolean): InPlaceLook {
  if (kept) return 'kept';
  if (trialLeft !== null && trialLeft !== undefined) return 'asking';
  return starting ? 'starting' : 'off';
}

/** The switch shows on from the moment it is turned on, so that it does not jump back and forth while the core hides the taskbar. */
export const switchShowsOn = (look: InPlaceLook): boolean => look !== 'off';

/** When the count ends (milliseconds): `left` seconds after the core said so, at `learnedAt`, however much later the row that counts is drawn. */
export const endOf = (learnedAt: number, left: number): number => learnedAt + left * 1000;

/** The seconds to say while a count ends at `end` (milliseconds): rounded up, and never below 1, as the sentence says seconds. */
export function secondsShown(end: number, now: number): number {
  return Math.max(1, Math.ceil((end - now) / 1000));
}

/** The page's own count ran out some time ago and the core has not said that the question is over. */
export const isLate = (end: number, now: number): boolean => now - end > LATE;
