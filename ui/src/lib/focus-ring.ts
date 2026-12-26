// Tab inside a panel. A panel is a window of its own with nowhere to tab to, so Hub and Today keep
// the focus in a ring of their own controls instead of letting it fall out of the page.

/** What Tab can land on in a panel: enabled buttons and anything with a tabindex of its own, but nothing with -1 (the panel itself, and
    all but one of a group that the arrow keys go through). */
export const TAB_STOPS = 'button:not(:disabled):not([tabindex="-1"]), [tabindex]:not([tabindex="-1"])';

/**
 * Where Tab goes in a ring of `count` stops. `at` is the index of the stop that has the focus,
 * or -1 when none of them has (the dialog itself has it): forward then goes to the first stop, backward to the last.
 * Returns -1 when there are no stops.
 */
export function nextInRing(at: number, count: number, backwards: boolean): number {
  if (count <= 0) return -1;
  if (backwards) return at <= 0 ? count - 1 : at - 1;
  return (at + 1) % count;
}
