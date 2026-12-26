import { describe, expect, it } from 'vitest';
import { nextInRing } from './focus-ring';

describe('nextInRing', () => {
  it('starts at the first stop going forward and the last going back, when nothing has the focus', () => {
    expect(nextInRing(-1, 3, false)).toBe(0);
    expect(nextInRing(-1, 3, true)).toBe(2);
  });

  it('wraps at both ends', () => {
    expect(nextInRing(2, 3, false)).toBe(0);
    expect(nextInRing(0, 3, true)).toBe(2);
  });

  it('steps by one in between', () => {
    expect(nextInRing(1, 3, false)).toBe(2);
    expect(nextInRing(1, 3, true)).toBe(0);
    expect(nextInRing(0, 3, false)).toBe(1);
    expect(nextInRing(2, 3, true)).toBe(1);
  });

  it('answers -1 when there is nothing to land on', () => {
    expect(nextInRing(0, 0, false)).toBe(-1);
    expect(nextInRing(-1, 0, true)).toBe(-1);
  });

  it('stays on a single stop', () => {
    expect(nextInRing(0, 1, false)).toBe(0);
    expect(nextInRing(0, 1, true)).toBe(0);
    expect(nextInRing(-1, 1, false)).toBe(0);
    expect(nextInRing(-1, 1, true)).toBe(0);
  });

  it('goes all the way round and back to where it began', () => {
    let at = -1;
    const seen: number[] = [];
    for (let i = 0; i < 5; i++) seen.push((at = nextInRing(at, 4, false)));
    expect(seen).toEqual([0, 1, 2, 3, 0]);
    for (let i = 0; i < 4; i++) at = nextInRing(at, 4, true);
    expect(at).toBe(0);
  });
});
