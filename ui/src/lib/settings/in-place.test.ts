// What the switch "Hide the Windows taskbar" of a start beside the taskbar shows (`in-place.ts`): the core decides and the page shows.

import { describe, expect, it } from 'vitest';
import { LATE, STARTING_PATIENCE, endOf, isLate, lookOf, secondsShown, switchShowsOn } from './in-place';

describe('the look of the switch', () => {
  it('is off while nothing is kept and no trial runs, and says so for a core that does not know of trials', () => {
    expect(lookOf(false, null, false)).toBe('off');
    expect(lookOf(false, undefined, false)).toBe('off');
  });

  it('asks while the core says seconds are left, even the last part of one that rounds up to zero seconds', () => {
    expect(lookOf(false, 17, false)).toBe('asking');
    expect(lookOf(false, 1, false)).toBe('asking');
    // Zero is a number that the core would not send, but it is no "none": only null is.
    expect(lookOf(false, 0, false)).toBe('asking');
  });

  it('is kept when the setting is yes, and then no question is up, whatever the core still says for a moment', () => {
    expect(lookOf(true, null, false)).toBe('kept');
    expect(lookOf(true, 12, false)).toBe('kept');
    expect(lookOf(true, null, true)).toBe('kept');
  });

  it('is starting from the click until the core answers, and the answer wins', () => {
    expect(lookOf(false, null, true)).toBe('starting');
    expect(lookOf(false, 20, true)).toBe('asking');
  });

  it('shows the switch on in every look but off, so that it does not jump while the taskbar goes', () => {
    expect((['off', 'starting', 'asking', 'kept'] as const).map(switchShowsOn)).toEqual([false, true, true, true]);
  });
});

describe('the seconds the page says', () => {
  it('count down by rounding up, never say 0, and never more than the core said at the start', () => {
    expect(secondsShown(20_000, 0)).toBe(20);
    expect(secondsShown(20_000, 1)).toBe(20);
    expect(secondsShown(20_000, 1_000)).toBe(19);
    expect(secondsShown(20_000, 19_001)).toBe(1);
    expect(secondsShown(20_000, 19_999)).toBe(1);
    expect(secondsShown(20_000, 20_000)).toBe(1);
    expect(secondsShown(20_000, 25_000)).toBe(1);
  });

  it('are counted from when the core said them, not from when the row was drawn', () => {
    // Said at 5 seconds; the person looks at another page and comes back three seconds later.
    expect(secondsShown(endOf(5_000, 20), 5_000)).toBe(20);
    expect(secondsShown(endOf(5_000, 20), 8_000)).toBe(17);
  });

  it('are late when the count ran out and the core has still not said that the question is over', () => {
    expect(isLate(1000, 1000)).toBe(false);
    expect(isLate(1000, 1000 + LATE)).toBe(false);
    expect(isLate(1000, 1001 + LATE)).toBe(true);
  });

  it('wait for a start longer than the core may need to find its second program, and shorter than the trial itself', () => {
    expect(STARTING_PATIENCE).toBeGreaterThan(5000 + 1000);
    expect(STARTING_PATIENCE).toBeLessThan(20_000);
  });
});
