import { describe, expect, it } from 'vitest';
import { bell, labelMiddle, layoutDock, offsetBetween, onTheWay, parted, restLength, slotAt, type DockLayout, type DockMetrics } from './layout';

const m: DockMetrics = { tile: 48, gap: 6, pad: 8, separator: 12, maxScale: 1.8, range: 2.6 };
const apps = (n: number) => new Array<boolean>(n).fill(false);

describe('bell', () => {
  it('is 1 at the pointer and 0 at the edge of its reach', () => {
    expect(bell(0)).toBe(1);
    expect(bell(1)).toBe(0);
    expect(bell(2)).toBe(0);
  });

  it('falls steadily in between', () => {
    let last = 1;
    for (let d = 0.05; d < 1; d += 0.05) {
      const v = bell(d);
      expect(v).toBeLessThan(last);
      last = v;
    }
  });
});

describe('labelMiddle', () => {
  it('is over the icon where there is room', () => {
    expect(labelMiddle(500, 180, 1000)).toBe(500);
    expect(labelMiddle(96, 180, 1000)).toBe(96);
  });

  it('keeps all of the label inside the window at either end', () => {
    expect(labelMiddle(30, 180, 1000)).toBe(96);
    expect(labelMiddle(980, 180, 1000)).toBe(904);
  });

  it('centres a label that does not fit', () => {
    expect(labelMiddle(30, 1200, 1000)).toBe(500);
    expect(labelMiddle(30, 988, 1000)).toBe(500);
  });
});

describe('layoutDock at rest', () => {
  it('is centred on zero', () => {
    const l = layoutDock(apps(5), m, null, 0);
    const inner = restLength(apps(5), m);
    expect(inner).toBe(5 * 48 + 4 * 6);
    expect(l.slots[0]!.start).toBeCloseTo(-inner / 2);
    expect(l.shelfStart).toBeCloseTo(-inner / 2 - m.pad);
    expect(l.shelfLength).toBeCloseTo(inner + 2 * m.pad);
    for (const s of l.slots) expect(s.scale).toBe(1);
  });

  it('does not change when the pointer is present but magnification has not faded in', () => {
    const rest = layoutDock(apps(7), m, null, 0);
    const still = layoutDock(apps(7), m, 20, 0);
    expect(still).toEqual(rest);
  });

  it('gives separators their own width and never scales them', () => {
    const l = layoutDock([false, true, false], m, 0, 1);
    expect(l.slots[1]!.scale).toBe(1);
    expect(l.slots[1]!.length).toBe(m.separator);
  });

  it('handles an empty dock', () => {
    const l = layoutDock([], m, null, 0);
    expect(l.slots).toEqual([]);
    expect(l.shelfLength).toBe(2 * m.pad);
  });
});

describe('layoutDock magnified', () => {
  it('scales the icon under the pointer to the maximum', () => {
    // Seven slots: the centre of the middle one is at 0.
    const l = layoutDock(apps(7), m, 0, 1);
    expect(l.slots[3]!.scale).toBeCloseTo(m.maxScale);
    expect(l.slots[2]!.scale).toBeLessThan(m.maxScale);
    expect(l.slots[2]!.scale).toBeGreaterThan(1);
    expect(l.slots[2]!.scale).toBeCloseTo(l.slots[4]!.scale);
  });

  it('keeps the point under the pointer where it is', () => {
    // The pointer is at the centre of the middle slot at rest; it must still be at its centre.
    const l = layoutDock(apps(7), m, 0, 1);
    const mid = l.slots[3]!;
    expect(mid.start + mid.length / 2).toBeCloseTo(0);
  });

  it('stays symmetric when the pointer is in the middle', () => {
    const l = layoutDock(apps(7), m, 0, 1);
    expect(l.shelfStart).toBeCloseTo(-(l.shelfStart + l.shelfLength));
  });

  it('grows the shelf', () => {
    const rest = layoutDock(apps(9), m, null, 0);
    const big = layoutDock(apps(9), m, 0, 1);
    expect(big.shelfLength).toBeGreaterThan(rest.shelfLength);
  });

  it('never overlaps slots and keeps the gap', () => {
    for (let p = -300; p <= 300; p += 7) {
      const l = layoutDock(apps(9), m, p, 1);
      for (let i = 1; i < l.slots.length; i++) {
        const prev = l.slots[i - 1]!;
        expect(l.slots[i]!.start).toBeCloseTo(prev.start + prev.length + m.gap);
      }
    }
  });

  it('moves smoothly as the pointer moves', () => {
    let prev = layoutDock(apps(9), m, -260, 1);
    for (let p = -259; p <= 260; p += 1) {
      const next = layoutDock(apps(9), m, p, 1);
      for (let i = 0; i < next.slots.length; i++) {
        // One pixel of pointer travel never moves an icon by more than about two pixels.
        expect(Math.abs(next.slots[i]!.start - prev.slots[i]!.start)).toBeLessThan(2.5);
        expect(Math.abs(next.slots[i]!.scale - prev.slots[i]!.scale)).toBeLessThan(0.03);
      }
      prev = next;
    }
  });

  it('leaves far icons alone', () => {
    const l = layoutDock(apps(15), m, 0, 1);
    expect(l.slots[0]!.scale).toBe(1);
    expect(l.slots[14]!.scale).toBe(1);
  });

  it('fades in with amount', () => {
    const half = layoutDock(apps(7), m, 0, 0.5);
    expect(half.slots[3]!.scale).toBeCloseTo(1 + (m.maxScale - 1) / 2);
  });

  it('holds the near end still when the pointer is beyond it', () => {
    const rest = layoutDock(apps(5), m, null, 0);
    const beyond = layoutDock(apps(5), m, rest.slots[0]!.start - 30, 1);
    expect(beyond.slots[0]!.start).toBeCloseTo(rest.slots[0]!.start);
  });
});

describe('parted', () => {
  const layout = layoutDock(apps(4), m, null, 0);

  it('makes room in front of a slot, to both sides alike, and the shelf grows as much', () => {
    const wide = parted(layout, 2, 20);
    expect(wide.slots.map((slot, i) => slot.start - layout.slots[i]!.start)).toEqual([-10, -10, 10, 10]);
    expect(wide.slots.map(({ length, scale }) => ({ length, scale }))).toEqual(layout.slots.map(({ length, scale }) => ({ length, scale })));
    expect(wide.shelfLength).toBe(layout.shelfLength + 20);
    expect(wide.shelfStart).toBe(layout.shelfStart - 10);
  });

  it('leaves the ends of the shelf as far from the icons as they were', () => {
    const wide = parted(layout, 3, 17);
    const last = wide.slots.at(-1)!;
    expect(wide.slots[0]!.start - wide.shelfStart).toBeCloseTo(m.pad);
    expect(wide.shelfStart + wide.shelfLength - (last.start + last.length)).toBeCloseTo(m.pad);
  });

  it('is the same dock with no room, or where there is no such slot', () => {
    for (const [at, by] of [[2, 0], [0, 20], [-1, 20], [4, 20]] as const) expect(parted(layout, at, by)).toBe(layout);
  });
});

describe('a dock that something has come into or gone from', () => {
  const middles = (layout: DockLayout) => layout.slots.map((slot) => slot.start + slot.length / 2);
  const [three, four] = [layoutDock(apps(3), m, 10, 1), layoutDock(apps(4), m, 10, 1)];

  it('begins where everything was, with the new icon in its own place, and ends where everything belongs', () => {
    // The second of the four is new.
    const offset = offsetBetween(three, four, [0, -1, 1, 2]);
    const start = onTheWay(four, offset, 1);
    const [a, , b, c] = middles(start);
    [a, b, c].forEach((middle, i) => expect(middle).toBeCloseTo(middles(three)[i]!));
    expect(middles(start)[1]).toBeCloseTo(middles(four)[1]!);
    expect(start.shelfStart).toBeCloseTo(three.shelfStart);
    expect(start.shelfLength).toBeCloseTo(three.shelfLength);
    expect(onTheWay(four, offset, 0)).toEqual(four);
  });

  it('closes up in the same way, however large the icons are at that moment', () => {
    // The first of the four has gone.
    const offset = offsetBetween(four, three, [1, 2, 3]);
    const start = onTheWay(three, offset, 1);
    middles(start).forEach((middle, i) => expect(middle).toBeCloseTo(middles(four)[i + 1]!));
    const half = onTheWay(three, offset, 0.5);
    middles(half).forEach((middle, i) => expect(middle).toBeCloseTo((middles(four)[i + 1]! + middles(three)[i]!) / 2));
    // Each is as large as it is where it goes.
    expect(half.slots.map(({ length, scale }) => ({ length, scale }))).toEqual(three.slots.map(({ length, scale }) => ({ length, scale })));
  });

  it('is only there when nothing was before', () => {
    const none = layoutDock([], m, null, 0);
    const offset = offsetBetween(none, four, [-1, -1, -1, -1]);
    expect(middles(onTheWay(four, offset, 1))).toEqual(middles(four));
  });
});

describe('slotAt', () => {
  it('finds the slot under the pointer in the scaled layout', () => {
    const l = layoutDock(apps(7), m, 0, 1);
    expect(slotAt(l, 0, m.gap)).toBe(3);
    expect(slotAt(l, l.slots[0]!.start + 1, m.gap)).toBe(0);
    expect(slotAt(l, l.shelfStart - 50, m.gap)).toBe(-1);
  });
});
