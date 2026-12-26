import { describe, expect, it } from 'vitest';
import { EDGE, GAP_ABOVE, GAP_BELOW, placePanel } from './panel-place';

const bounds = { x: 0, y: 0, width: 1000, height: 600 };
const size = { width: 200, height: 300 };

describe('placePanel', () => {
  it('hangs a menu below its title, left edges together', () => {
    const r = placePanel({ x: 100, y: 2, width: 60, height: 24 }, 'below', 'start', size, bounds);
    expect(r).toEqual({ x: 100, y: 26 + GAP_BELOW, width: 200, height: 300 });
  });

  it('lines right edges up for status items', () => {
    const r = placePanel({ x: 900, y: 2, width: 40, height: 24 }, 'below', 'end', size, bounds);
    expect(r.x + r.width).toBe(940);
  });

  it('centres a dock menu above its icon', () => {
    const r = placePanel({ x: 480, y: 520, width: 48, height: 48 }, 'above', 'center', size, bounds);
    expect(r.x + r.width / 2).toBe(504);
    expect(r.y + r.height).toBe(520 - GAP_ABOVE);
  });

  it('puts the menu of a dock at the side beside its icon', () => {
    const icon = (x: number, y: number) => ({ x, y, width: 48, height: 48 });
    const left = placePanel(icon(12, 280), 'right', 'center', size, bounds);
    expect([left.x, left.y + left.height / 2]).toEqual([60 + GAP_ABOVE, 304]);
    const right = placePanel(icon(940, 280), 'left', 'center', size, bounds);
    expect([right.x + right.width, right.y + right.height / 2]).toEqual([940 - GAP_ABOVE, 304]);
    // Near an end of the dock, as near to its icon as the display allows; and with the other two ways to line up.
    expect(placePanel(icon(12, 540), 'right', 'center', size, bounds).y).toBe(600 - EDGE - 300);
    expect(placePanel(icon(12, 100), 'right', 'start', size, bounds).y).toBe(100);
    expect(placePanel(icon(12, 400), 'right', 'end', size, bounds).y).toBe(148);
  });

  it('stays on the display at the right edge', () => {
    const r = placePanel({ x: 950, y: 2, width: 40, height: 24 }, 'below', 'start', size, bounds);
    expect(r.x + r.width).toBe(1000 - EDGE);
  });

  it('stays on the display at the left edge', () => {
    const r = placePanel({ x: 10, y: 520, width: 48, height: 48 }, 'above', 'center', size, bounds);
    expect(r.x).toBe(EDGE);
  });

  it('respects bounds that do not start at the origin', () => {
    const second = { x: 1000, y: -200, width: 800, height: 600 };
    const r = placePanel({ x: 1001, y: -198, width: 30, height: 24 }, 'below', 'end', size, second);
    expect(r.x).toBe(1000 + EDGE);
    expect(r.y).toBe(-174 + GAP_BELOW);
  });
});
