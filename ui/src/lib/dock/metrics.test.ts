import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { defaultSettings } from '../mock/data';
import type { DockPosition, Settings } from '../types';
import { layoutDock, restLength } from './layout';
import { DEPTH_STEP, FREE_AT_THE_ENDS, LEAST_FITTED, LEAST_TILE, dockGeometry, endMargin, fittingScale, fittingSize, maxGrowth, reservedDepth, type DockLook } from './metrics';

const usual = (): Settings['dock'] => defaultSettings().dock;

/** One example of `dock_metrics_cases.json`, which the core's tests read as well: the settings that count (the rest are the usual ones) and the sums. */
interface Case {
  name: string;
  dock: Partial<Settings['dock']>;
  expect: {
    tile: number;
    maxScale: number;
    padTop: number;
    padBottom: number;
    edge: number;
    clear: number;
    shelfHeight: number;
    windowDepth: number;
    reservedDepth: number;
  };
}
const cases: Case[] = JSON.parse(readFileSync(fileURLToPath(new URL('../../../../crates/wowos-shell/src/dock_metrics_cases.json', import.meta.url)), 'utf8'));

describe('dockGeometry', () => {
  it('reads the table of cases that the core is held to, so the two sides cannot drift apart', () => {
    expect(cases.length).toBeGreaterThanOrEqual(15);
    for (const { name, dock, expect: wanted } of cases) {
      const g = dockGeometry({ ...usual(), ...dock }, dock.position ?? 'bottom');
      const found = { tile: g.tile, maxScale: g.maxScale, padTop: g.padTop, padBottom: g.padBottom, edge: g.edge, clear: g.clear };
      expect(found, name).toEqual({
        tile: wanted.tile,
        maxScale: wanted.maxScale,
        padTop: wanted.padTop,
        padBottom: wanted.padBottom,
        edge: wanted.edge,
        clear: wanted.clear,
      });
      expect([g.shelfHeight, g.windowDepth, reservedDepth(g)], name).toEqual([wanted.shelfHeight, wanted.windowDepth, wanted.reservedDepth]);
    }
  });

  it('gives a window whose depth is a whole number of pixels at every scale of a display, which is what a multiple of eight is', () => {
    for (const size of [24, 31, 48, 50, 64, 77, 96]) {
      for (const edgeGap of [0, 6, 7, 20, 32]) {
        for (const position of ['bottom', 'left'] as DockPosition[]) {
          const depth = dockGeometry({ ...usual(), size, edgeGap }, position).windowDepth;
          expect(depth % DEPTH_STEP, `${size} ${edgeGap} ${position}`).toBe(0);
          for (const percent of [100, 125, 150, 175, 187.5, 200, 225, 250, 300]) {
            expect((depth * percent) / 100 % 1, `${depth} at ${percent}`).toBe(0);
          }
        }
      }
    }
  });

  it('is the usual dock, to the number, for the usual settings: the page is told no new size by a person who changes nothing', () => {
    const g = dockGeometry(usual());
    expect(g).toMatchObject({ tile: 48, gap: 4, pad: 7, separator: 13, padTop: 6, padBottom: 9, edge: 6, clear: 6, range: 2.6, radius: 20 });
    expect(g.shelfHeight).toBe(63);
    expect(g.windowDepth).toBe(144);
  });

  it('is the same at the side of the display, with more room for the names', () => {
    const [below, beside] = [dockGeometry(usual()), dockGeometry(usual(), 'left')];
    expect(beside.windowDepth).toBe(360);
    expect({ ...beside, windowDepth: below.windowDepth }).toEqual(below);
    expect(dockGeometry(usual(), 'right')).toEqual(beside);
  });

  it('takes the shelf at the edge to the edge: no gap, no free space behind it, and the shelf is as thick as before', () => {
    const g = dockGeometry({ ...usual(), shelf: 'edge', edgeGap: 20 });
    expect([g.edge, g.clear, g.shelfHeight, reservedDepth(g)]).toEqual([0, 0, 63, 63]);
  });

  it('takes a dock without a shelf as one with a shelf, because the core does not know it is not there', () => {
    expect(dockGeometry({ ...usual(), shelf: 'none' })).toEqual(dockGeometry(usual()));
  });

  it('makes the space between the icons and the reach of the magnification the page\'s own: neither moves the window', () => {
    for (const spacing of [0, 0.25, 1, 3]) {
      for (const magnifyReach of [1, 2.6, 5]) {
        const g = dockGeometry({ ...usual(), spacing, magnifyReach });
        expect([g.windowDepth, reservedDepth(g)]).toEqual([144, 75]);
        expect(g.gap).toBe(Math.round((48 / 12) * spacing));
        expect(g.range).toBe(magnifyReach);
      }
    }
  });

  it('rounds the shelf as much as is asked, and gives the icon at either end room inside the curve', () => {
    expect(dockGeometry({ ...usual(), roundness: 0 }).radius).toBe(0);
    expect(dockGeometry({ ...usual(), roundness: 50 }).radius).toBe(31);
    for (const size of [24, 36, 48, 64, 80, 96]) {
      for (const roundness of [0, 10, 32, 40, 50]) {
        const g = dockGeometry({ ...usual(), size, roundness });
        // The corner of the icon's square, in from the end of the shelf and down from its top, lies inside the circle of the corner.
        const [x, y] = [g.radius - g.pad, g.radius - g.padTop];
        if (x > 0 && y > 0) expect(Math.hypot(x, y), `${size} at ${roundness}`).toBeLessThanOrEqual(g.radius);
        expect(g.pad, `${size} at ${roundness}`).toBeGreaterThanOrEqual(Math.round(size * 0.15));
      }
    }
    // The corners are never rounder than half the shelf is thick, at any size, whether that is a whole number of pixels or not.
    for (const size of [24, 31, 36, 48, 53, 64, 80, 96]) {
      const g = dockGeometry({ ...usual(), size, roundness: 50 });
      expect(g.radius, `${size}`).toBeLessThanOrEqual(g.shelfHeight / 2);
      expect(g.radius, `${size}`).toBeGreaterThanOrEqual((g.shelfHeight - 1) / 2 - 0.5);
    }
    // Not rounder than the usual: the space is as it was.
    expect(dockGeometry({ ...usual(), roundness: 32 }).pad).toBe(7);
  });

  it('keeps settings inside their limits', () => {
    const look = (over: Partial<DockLook>): DockLook => ({ ...usual(), ...over });
    expect(dockGeometry(look({ size: 10 })).tile).toBe(24);
    expect(dockGeometry(look({ size: 500 })).tile).toBe(96);
    expect(dockGeometry(look({ magnifyScale: 9 })).maxScale).toBe(2.2);
    expect(dockGeometry(look({ magnifyScale: 0.2 })).maxScale).toBe(1);
    expect(dockGeometry(look({ edgeGap: 99 })).edge).toBe(32);
    expect(dockGeometry(look({ edgeGap: -4 })).edge).toBe(0);
    expect(dockGeometry(look({ spacing: 9 })).gap).toBe(12);
    expect(dockGeometry(look({ magnifyReach: 9 })).range).toBe(5);
    expect(dockGeometry(look({ roundness: 99 })).radius).toBe(31);
    expect(dockGeometry(look({ size: Number.NaN })).tile).toBe(24);
  });
});

describe('fittingSize', () => {
  const dock = (icons: number) => Array.from({ length: icons + 1 }, (_, i) => i === icons - 2);
  const plain = (size: number): DockLook => ({ ...usual(), size, magnify: false, magnifyScale: 1.7 });
  const grows = (size: number, magnifyScale = 1.7): DockLook => ({ ...usual(), size, magnify: true, magnifyScale });

  it('leaves the size alone while there is room', () => {
    // Twenty icons of 48 are about 1000 long, which fits a display of 1536 and not one of 900.
    expect(fittingSize(dock(20), plain(48), 1536)).toBe(48);
    expect(fittingSize(dock(20), grows(48), 1536)).toBe(48);
    expect(fittingSize(dock(20), plain(48), 900)).toBeLessThan(48);
  });

  it('gives the largest icons with which the whole dock is on the display', () => {
    // What `fittingSize` gives may be smaller than what can be chosen.
    for (const icons of [12, 18, 25, 40]) {
      for (const room of [560, 884, 1280, 1536]) {
        const size = fittingSize(dock(icons), plain(64), room);
        const long = (tile: number) => {
          const g = dockGeometry({ ...plain(64), size: tile }, 'bottom', LEAST_FITTED);
          return restLength(dock(icons), g) + 2 * (g.pad + FREE_AT_THE_ENDS);
        };
        if (size > LEAST_FITTED) expect(long(size), `${icons} on ${room}`).toBeLessThanOrEqual(room);
        if (size < 64) expect(long(size + 1), `${icons} on ${room}`).toBeGreaterThan(room);
      }
    }
  });

  it('leaves room for the icon at either end to grow under the pointer', () => {
    for (const [icons, room, scale] of [[18, 932, 1.7], [30, 1536, 2.2], [16, 700, 1.3]] as const) {
      const size = fittingSize(dock(icons), grows(48, scale), room);
      expect(size).toBeLessThan(48);
      expect(size).toBeGreaterThan(LEAST_TILE);
      const g = dockGeometry(grows(size, scale));
      const { slots } = layoutDock(dock(icons), g, null, 0);
      const middles = [slots[0]!, slots.at(-1)!].map((slot) => slot.start + slot.length / 2);
      const [first, last] = middles.map((middle) => layoutDock(dock(icons), g, middle, 1));
      expect(first!.shelfStart).toBeGreaterThanOrEqual(-room / 2 + FREE_AT_THE_ENDS);
      expect(last!.shelfStart + last!.shelfLength).toBeLessThanOrEqual(room / 2 - FREE_AT_THE_ENDS);
    }
  });

  it('never goes below the smallest icons, nor above the size that was asked for', () => {
    expect(fittingSize(dock(200), plain(48), 800)).toBe(LEAST_FITTED);
    expect(fittingSize(dock(5), plain(48), 0)).toBe(LEAST_FITTED);
    expect(fittingSize(dock(5), plain(24), 5000)).toBe(24);
    expect(fittingSize(dock(5), plain(500), 5000)).toBe(96);
    expect(fittingSize([], plain(48), 800)).toBe(48);
  });

  it('keeps both ends of a dock at the side on the display when Windows shows its text at 200 percent, with icons smaller than can be chosen', () => {
    // 1920 by 1080 at 125 percent and 200 percent text is a page 432 high; the bar has 28 of it.
    const room = 404;
    for (const icons of [15, 16, 18, 20]) {
      const size = fittingSize(dock(icons), plain(48), room);
      expect(size, `${icons}`).toBeGreaterThan(LEAST_FITTED);
      expect(size, `${icons}`).toBeLessThan(LEAST_TILE);
      const g = dockGeometry({ ...plain(48), size }, 'left', LEAST_FITTED);
      expect(g.tile, `${icons}`).toBe(size);
      expect(restLength(dock(icons), g) + 2 * (g.pad + FREE_AT_THE_ENDS), `${icons}`).toBeLessThanOrEqual(room);
    }
    // A setting is still held to what can be chosen, as in the core.
    expect(dockGeometry(plain(16)).tile).toBe(LEAST_TILE);
  });

  it('needs no more depth than the core gives the dock, which knows the size that was chosen and not this one', () => {
    for (const chosen of [24, 48, 96]) {
      for (const look of [plain(chosen), grows(chosen), { ...grows(chosen, 2.2), shelf: 'edge' as const }, { ...plain(chosen), edgeGap: 32 }]) {
        for (const side of ['bottom', 'left'] as const) {
          const given = dockGeometry(look, side);
          for (let size = LEAST_FITTED; size <= chosen; size++) {
            const g = dockGeometry({ ...look, size }, side, LEAST_FITTED);
            expect(reservedDepth(g), `${size} of ${chosen}`).toBeLessThanOrEqual(reservedDepth(given));
            expect(g.windowDepth, `${size} of ${chosen}`).toBeLessThanOrEqual(given.windowDepth);
          }
        }
      }
    }
  });
});

describe('fittingScale', () => {
  const dock = (icons: number) => Array.from({ length: icons + 1 }, (_, i) => i === icons - 2);
  /** The dock that the page draws: icons of the size that fits, and the magnification that was chosen. */
  const drawn = (icons: number, room: number, over: Partial<Settings['dock']> = {}) => {
    const look: DockLook = { ...usual(), size: 48, magnify: true, magnifyScale: 1.7, magnifyReach: 2.6, ...over };
    return dockGeometry({ ...look, size: fittingSize(dock(icons), look, room) });
  };
  /** How far past the display the grown dock reaches, over every place the pointer can be on it: 0 or less when it stays inside, less the margin. */
  const past = (icons: number, g: ReturnType<typeof dockGeometry>, room: number) => {
    const half = restLength(dock(icons), g) / 2;
    let most = -Infinity;
    for (let at = -half; at <= half; at += 1) {
      const grown = layoutDock(dock(icons), g, at, 1);
      most = Math.max(most, -grown.shelfStart - (room / 2 - endMargin(g)), grown.shelfStart + grown.shelfLength - (room / 2 - endMargin(g)));
    }
    return most;
  };

  it('leaves the magnification that was chosen to a dock that has room for it, so that a person with few icons sees nothing change', () => {
    for (const [icons, room] of [[10, 1280], [15, 1280], [18, 1920], [8, 700]] as const) {
      const g = drawn(icons, room);
      expect(fittingScale(dock(icons), g, room), `${icons} on ${room}`).toBe(g.maxScale);
      expect(past(icons, g, room)).toBeLessThanOrEqual(0.001);
    }
    // Magnification off is none, and an empty dock has nothing to grow.
    expect(fittingScale(dock(25), drawn(25, 1280, { magnify: false }), 1280)).toBe(1);
    expect(fittingScale([], drawn(3, 1280), 1280)).toBe(drawn(3, 1280).maxScale);
  });

  it('makes the icon under the pointer smaller for a dock that fills the display, so that no icon and no end of the shelf is cut wherever the pointer is', () => {
    for (const [icons, room] of [[25, 1280], [30, 1536], [16, 700], [40, 1920]] as const) {
      const g = drawn(icons, room);
      expect(past(icons, g, room), `before, ${icons} on ${room}`).toBeGreaterThan(0);
      const scale = fittingScale(dock(icons), g, room);
      expect(scale).toBeLessThan(g.maxScale);
      expect(scale).toBeGreaterThanOrEqual(1);
      expect(past(icons, { ...g, maxScale: scale }, room), `after, ${icons} on ${room}`).toBeLessThanOrEqual(0.001);
      // And it is the most that stays inside: a little more is cut again.
      if (scale > 1.001) expect(past(icons, { ...g, maxScale: scale + 0.02 }, room), `a little more, ${icons} on ${room}`).toBeGreaterThan(0);
    }
  });

  it('keeps the margin at either end that the shelf has, at every look: none for a ledge, the gap of the others up to what a dock at rest keeps', () => {
    for (const edgeGap of [0, 6, 10, 32]) {
      for (const shelf of ['free', 'edge'] as const) {
        const g = drawn(25, 1280, { shelf, edgeGap });
        const scale = fittingScale(dock(25), g, 1280);
        expect(past(25, { ...g, maxScale: scale }, 1280), `${shelf} ${edgeGap}`).toBeLessThanOrEqual(0.001);
      }
    }
    // A larger gap leaves less room, and so a smaller icon under the pointer.
    const [near, far] = [0, 32].map((edgeGap) => fittingScale(dock(25), drawn(25, 1280, { shelf: 'free', edgeGap }), 1280));
    expect(far!).toBeLessThanOrEqual(near!);
  });

  it('keeps no margin for a ledge, the gap of the shelf for the others, and never more than a dock at rest is given', () => {
    expect(endMargin(drawn(25, 1280, { shelf: 'edge', edgeGap: 20 }))).toBe(0);
    expect(endMargin(drawn(25, 1280, { shelf: 'free', edgeGap: 4 }))).toBe(4);
    expect(endMargin(drawn(25, 1280, { shelf: 'free', edgeGap: 32 }))).toBe(FREE_AT_THE_ENDS);
  });

  it('is never less than no magnification, nor more than what was chosen, whatever the room', () => {
    for (const room of [0, 100, 400, 1280, 5000, Number.NaN]) {
      const g = drawn(25, 1280);
      const scale = fittingScale(dock(25), g, room);
      expect(scale, String(room)).toBeGreaterThanOrEqual(1);
      expect(scale, String(room)).toBeLessThanOrEqual(g.maxScale);
    }
  });
});

describe('maxGrowth', () => {
  it('bounds how far the shelf really grows on either side, for every reach and every space between the icons', () => {
    for (const [size, scale] of [[48, 1.7], [32, 2.2], [72, 1.3]] as const) {
      for (const reach of [1, 1.5, 2.6, 4, 5]) {
        for (const spacing of [0, 0.25, 1, 2, 3]) {
          const g = dockGeometry({ ...usual(), size, magnify: true, magnifyScale: scale, magnifyReach: reach, spacing });
          const separators = Array.from({ length: 18 }, (_, i) => i === 14);
          const inner = restLength(separators, g);
          const restStart = -inner / 2 - g.pad;
          const restEnd = inner / 2 + g.pad;
          const bound = maxGrowth(g);
          for (let p = -inner / 2 - 20; p <= inner / 2 + 20; p += 3) {
            const l = layoutDock(separators, g, p, 1);
            expect(restStart - l.shelfStart, `${size} x${scale}, reach ${reach}, space ${spacing}`).toBeLessThanOrEqual(bound);
            expect(l.shelfStart + l.shelfLength - restEnd, `${size} x${scale}, reach ${reach}, space ${spacing}`).toBeLessThanOrEqual(bound);
          }
        }
      }
    }
  });

  it('is also what fittingSize keeps room for, with the extremes of reach and space', () => {
    const icons = Array.from({ length: 19 }, (_, i) => i === 16);
    for (const [reach, spacing] of [[1, 0], [5, 3], [5, 0], [1, 3]] as const) {
      const look: DockLook = { ...usual(), magnifyReach: reach, spacing };
      const room = 900;
      const size = fittingSize(icons, look, room);
      expect(size, `reach ${reach}, space ${spacing}`).toBeGreaterThan(LEAST_TILE);
      const g = dockGeometry({ ...look, size });
      const { slots } = layoutDock(icons, g, null, 0);
      const [first, last] = [slots[0]!, slots.at(-1)!].map((slot) => layoutDock(icons, g, slot.start + slot.length / 2, 1));
      // The end that the pointer is at; the other end of the dock moves as far as the whole row grows, which is the dock's own to use.
      expect(first!.shelfStart, `reach ${reach}, space ${spacing}`).toBeGreaterThanOrEqual(-room / 2 + FREE_AT_THE_ENDS - 1e-6);
      expect(last!.shelfStart + last!.shelfLength, `reach ${reach}, space ${spacing}`).toBeLessThanOrEqual(room / 2 - FREE_AT_THE_ENDS + 1e-6);
    }
  });
});
