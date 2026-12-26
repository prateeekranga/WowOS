import { describe, expect, it } from 'vitest';
import { GAP, LABEL, LEAST, MOST, ROW_GAP, besideGone, spread, stepTo, type Spread, type Step } from './overview';
import type { Rect } from './types';

const AREA: Rect = { x: 40, y: 48, width: 1456, height: 800 };
const FULL: Rect = { x: 0, y: 28, width: 1536, height: 856 };
const rect = (x: number, y: number, width: number, height: number): Rect => ({ x, y, width, height });
const right = (r: Rect) => r.x + r.width;
const bottom = (r: Rect) => r.y + r.height;

/** Windows of all sizes, always the same ones. */
function some(count: number): Rect[] {
  let seed = 7;
  const next = (from: number, to: number) => {
    seed = (seed * 48271) % 2147483647;
    return from + Math.floor((seed / 2147483647) * (to - from));
  };
  return Array.from({ length: count }, () => {
    const [width, height] = [next(160, 1536), next(120, 856)];
    return rect(next(0, 1536 - width + 1), next(28, 884 - height + 1), width, height);
  });
}

/** Everything that has to be true of any layout. */
function expectTidy(windows: readonly Rect[], { places, rows }: Spread, area = AREA) {
  expect(places).toHaveLength(windows.length);
  expect(rows.flat().toSorted((a, b) => a - b)).toEqual(windows.map((_, i) => i));
  places.forEach((place, i) => {
    expect(place.x).toBeGreaterThanOrEqual(area.x - 1);
    expect(right(place)).toBeLessThanOrEqual(right(area) + 1);
    expect(place.y).toBeGreaterThanOrEqual(area.y - 1);
    expect(bottom(place) + LABEL).toBeLessThanOrEqual(bottom(area) + 1);
    expect(place.width).toBeLessThanOrEqual(windows[i]!.width * MOST + 1);
    // As it is, only smaller.
    expect(Math.abs(place.width / place.height - windows[i]!.width / windows[i]!.height)).toBeLessThan((place.width / place.height) * (2 / Math.min(place.width, place.height)));
  });
  for (const row of rows) {
    // On one line, from left to right, with the space between them.
    expect(new Set(row.map((i) => bottom(places[i]!).toFixed(6))).size).toBe(1);
    row.slice(1).forEach((i, at) => expect(places[i]!.x - right(places[row[at]!]!)).toBeGreaterThanOrEqual(GAP - 1));
  }
  rows.slice(1).forEach((row, at) => {
    const above = Math.max(...rows[at]!.map((i) => bottom(places[i]!)));
    expect(Math.min(...row.map((i) => places[i]!.y)) - above).toBeGreaterThanOrEqual(LABEL + ROW_GAP - 1);
  });
}

describe('spread', () => {
  it('has nothing to do without windows', () => expect(spread([], AREA)).toEqual({ places: [], rows: [] }));

  it('shows one window in the middle, a little smaller than it is', () => {
    const small = rect(100, 100, 800, 500);
    const { places } = spread([small], AREA);
    // Its height and its title are 461 of the 800 there are.
    expect(places[0]).toEqual(rect(40 + (1456 - 680) / 2, 48 + 170, 680, 425));
    // One that fills the display is as large as there is room for.
    const [full] = spread([FULL], AREA).places;
    expect(full!.height + LABEL).toBeGreaterThan(700);
    expectTidy([FULL], spread([FULL], AREA));
  });

  it('puts none over another and none outside, however many there are', () => {
    for (const count of [2, 3, 4, 5, 7, 9, 12, 16, 24, 40, 60]) {
      const windows = some(count);
      expectTidy(windows, spread(windows, AREA));
    }
  });

  it('does so on a small display, and beside a dock', () => {
    const windows = some(12);
    for (const area of [rect(20, 40, 920, 480), rect(100, 40, 700, 1100), rect(16, 40, 600, 700)]) expectTidy(windows, spread(windows, area), area);
  });

  it('keeps them about where they are', () => {
    // Two halves of the display.
    const halves = [rect(768, 28, 768, 856), rect(0, 28, 768, 856)];
    expect(spread(halves, AREA).rows).toEqual([[1, 0]]);
    // Four quarters: two rows of two.
    const quarters = [rect(768, 456, 768, 428), rect(0, 456, 768, 428), rect(768, 28, 768, 428), rect(0, 28, 768, 428)];
    expect(spread(quarters, AREA).rows).toEqual([
      [3, 2],
      [1, 0],
    ]);
  });

  it('has those that are in the same place in their order, the one in front first', () => {
    const { rows } = spread([FULL, FULL, FULL, FULL], AREA);
    expect(rows).toEqual([
      [0, 1],
      [2, 3],
    ]);
  });

  it('shows a small window less small than a large one, and never larger than it is', () => {
    const windows = [FULL, FULL, FULL, FULL, rect(500, 300, 360, 240)];
    const { places } = spread(windows, AREA);
    const scales = places.map((place, i) => place.width / windows[i]!.width);
    expect(scales[4]! / scales[0]!).toBeGreaterThan(1.4);
    expect(scales[4]!).toBeLessThanOrEqual(MOST + 0.01);
  });

  it('leaves room for some of the title of a narrow window', () => {
    const narrow = [rect(0, 100, 60, 700), rect(200, 100, 60, 700), rect(400, 100, 60, 700)];
    const { places } = spread(narrow, AREA);
    const middles = places.map((place) => place.x + place.width / 2);
    expect(middles[1]! - middles[0]!).toBeGreaterThanOrEqual(LEAST + GAP - 1);
  });

  it('has a place for a window that has no picture', () => {
    const { places } = spread([FULL, rect(700, 400, 0, 0)], AREA);
    expect(places[1]!.width).toBeGreaterThan(60);
    expect(places[1]!.width / places[1]!.height).toBeCloseTo(1.6, 1);
  });

  it('puts everything on whole device pixels', () => {
    for (const ratio of [1, 1.25, 1.5, 1.75, 2]) {
      for (const place of spread(some(9), AREA, ratio).places) {
        for (const length of [place.x, place.y, place.width, place.height]) expect(Math.abs(length * ratio - Math.round(length * ratio))).toBeLessThan(1e-6);
      }
    }
  });
});

describe('stepTo', () => {
  // 0 1 2
  //  3 4
  const layout: Spread = {
    places: [rect(0, 0, 100, 80), rect(200, 0, 100, 80), rect(400, 0, 100, 80), rect(80, 200, 100, 80), rect(330, 200, 100, 80)],
    rows: [
      [0, 1, 2],
      [3, 4],
    ],
  };
  const walk = (from: number, ...steps: Step[]) => steps.reduce((at, how) => stepTo(layout, at, how), from);

  it('begins at the window in front, whichever key it is', () => {
    for (const how of ['left', 'right', 'up', 'down'] as const) expect(walk(-1, how)).toBe(0);
    expect(walk(-1, 'last')).toBe(4);
  });

  it('goes along the rows as one reads, and stops at the ends', () => {
    expect(walk(0, 'right', 'right', 'right')).toBe(3);
    expect(walk(3, 'left')).toBe(2);
    expect(walk(4, 'right')).toBe(4);
    expect(walk(0, 'left')).toBe(0);
  });

  it('goes up and down to the nearest', () => {
    expect(walk(0, 'down')).toBe(3);
    expect(walk(2, 'down')).toBe(4);
    expect(walk(4, 'up')).toBe(2);
    expect(walk(0, 'up')).toBe(0);
    expect(walk(3, 'down')).toBe(3);
  });

  it('knows the first and the last, and that there may be none', () => {
    expect(walk(4, 'first')).toBe(0);
    expect(walk(0, 'last')).toBe(4);
    expect(stepTo({ places: [], rows: [] }, -1, 'right')).toBe(-1);
  });
});

describe('besideGone', () => {
  it('keeps the choice while its window is there', () => {
    expect(besideGone([1, 2, 3], [3, 2], 2)).toBe(2);
    expect(besideGone([1, 2, 3], [3, 2, 1], 0)).toBe(0);
  });

  it('goes on to the next window when the chosen one has gone, or else back', () => {
    expect(besideGone([1, 2, 3, 4], [1, 3, 4], 2)).toBe(3);
    expect(besideGone([1, 2, 3, 4], [1, 4], 2)).toBe(4);
    expect(besideGone([1, 2, 3], [1, 2], 3)).toBe(2);
    expect(besideGone([1], [], 1)).toBe(0);
    // Another app's windows are shown.
    expect(besideGone([1, 2], [7, 8], 1)).toBe(0);
  });
});
