import { describe, expect, it } from 'vitest';
import { radioAfter, tabStop } from './roving';

describe('radioAfter', () => {
  it('goes on with Right and Down, back with Left and Up', () => {
    expect(radioAfter('ArrowRight', 0, 3)).toBe(1);
    expect(radioAfter('ArrowDown', 1, 3)).toBe(2);
    expect(radioAfter('ArrowLeft', 2, 3)).toBe(1);
    expect(radioAfter('ArrowUp', 1, 3)).toBe(0);
  });

  it('wraps at both ends', () => {
    expect(radioAfter('ArrowRight', 2, 3)).toBe(0);
    expect(radioAfter('ArrowDown', 3, 4)).toBe(0);
    expect(radioAfter('ArrowLeft', 0, 3)).toBe(2);
    expect(radioAfter('ArrowUp', 0, 2)).toBe(1);
  });

  it('answers null for keys that do not move', () => {
    for (const key of ['Enter', ' ', 'Tab', 'Home', 'End', 'a', 'Escape', 'PageDown']) {
      expect(radioAfter(key, 1, 3)).toBeNull();
    }
  });

  it('answers null when there is nothing to move to', () => {
    expect(radioAfter('ArrowRight', 0, 0)).toBeNull();
    expect(radioAfter('ArrowLeft', -1, 0)).toBeNull();
  });

  it('stays on a lone radio', () => {
    expect(radioAfter('ArrowRight', 0, 1)).toBe(0);
    expect(radioAfter('ArrowLeft', 0, 1)).toBe(0);
  });

  it('starts at the first going on and the last going back when the focus is not on a radio', () => {
    expect(radioAfter('ArrowRight', -1, 4)).toBe(0);
    expect(radioAfter('ArrowLeft', -1, 4)).toBe(3);
  });
});

describe('tabStop', () => {
  it('is the checked radio', () => {
    expect(tabStop([false, true, false])).toBe(1);
    expect(tabStop([false, false, true, false])).toBe(2);
    expect(tabStop([true, false])).toBe(0);
  });

  it('is the first radio when none is checked, so the group can still be reached', () => {
    expect(tabStop([false, false, false, false])).toBe(0);
  });

  it('is the first checked one if several are', () => {
    expect(tabStop([false, true, true])).toBe(1);
  });
});
