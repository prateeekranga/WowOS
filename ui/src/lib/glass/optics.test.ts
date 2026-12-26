import { describe, expect, it } from 'vitest';
import { LIGHT, MAX_RADIUS, NEUTRAL, OPTICS, assembleMap, bend, capOf, clampRadius, curveOf, cutOf, depthAt, mapPixels, partsOf, rimPixels, softOf } from './optics';

/** The greatest difference of any one value of any one pixel between two maps. */
function greatest(a: Uint8ClampedArray, b: Uint8ClampedArray): number {
  expect(a.length).toBe(b.length);
  let most = 0;
  for (let i = 0; i < a.length; i++) most = Math.max(most, Math.abs(a[i]! - b[i]!));
  return most;
}

describe('clampRadius', () => {
  it('leaves the radii of a page as they are, and takes a corner that is rounder than a lens is made for down to the largest', () => {
    for (const r of [0, 3.5, 12, 22, 26, MAX_RADIUS]) expect(clampRadius(r)).toBe(r);
    expect(clampRadius(MAX_RADIUS + 0.5)).toBe(MAX_RADIUS);
    expect(clampRadius(9999)).toBe(MAX_RADIUS);
    expect(clampRadius(Number.POSITIVE_INFINITY)).toBe(MAX_RADIUS);
  });

  it('makes nothing of a radius that is less than nothing or no number', () => {
    expect(clampRadius(-4)).toBe(0);
    expect(clampRadius(Number.NaN)).toBe(0);
    expect(clampRadius(Number.NEGATIVE_INFINITY)).toBe(0);
  });

  it('keeps the sums of the corner of the largest radius small: the map and the rim of it are made in no time', () => {
    const start = performance.now();
    mapPixels(capOf(MAX_RADIUS, 26) * 2 + 4, capOf(MAX_RADIUS, 26) * 2 + 4, MAX_RADIUS, 26);
    rimPixels(MAX_RADIUS, 16, LIGHT.dark, 3);
    expect(performance.now() - start).toBeLessThan(1500);
  });
});

describe('bend', () => {
  it('is strongest at the rim, falls towards the inside and is nothing where the glass is flat', () => {
    expect(bend(1)).toBe(0);
    expect(bend(1.5)).toBe(0);
    expect(bend(Number.NaN)).toBe(0);
    const at = [0, 0.1, 0.25, 0.5, 0.75, 0.95].map((t) => bend(t));
    for (const v of at) expect(Number.isFinite(v) && v > 0).toBe(true);
    for (let i = 1; i < at.length; i++) expect(at[i]!).toBeLessThan(at[i - 1]!);
  });

  it('reads the curve from just inside the rim, where it is not a step: a rim point and one a hair inside are the same', () => {
    expect(bend(0)).toBe(bend(0.012));
    expect(bend(-3)).toBe(bend(0.012));
  });

  it('bends more where the glass is thicker or its index of refraction is higher', () => {
    expect(bend(0.3, { ...OPTICS, base: 2 })).toBeGreaterThan(bend(0.3, OPTICS));
    expect(bend(0.3, { ...OPTICS, index: 1.8 })).toBeGreaterThan(bend(0.3, OPTICS));
  });
});

describe('curveOf', () => {
  const curve = curveOf();
  it('runs from 1 at the rim to 0 where the glass is flat, never rising', () => {
    expect(curve(0)).toBeCloseTo(1, 12);
    expect(curve(1)).toBe(0);
    let last = 1;
    for (let i = 0; i <= 200; i++) {
      const v = curve(i / 200);
      expect(v).toBeLessThanOrEqual(last + 1e-12);
      expect(v).toBeGreaterThanOrEqual(0);
      last = v;
    }
  });

  it('takes a value outside 0 to 1 as the nearest end, and does not throw', () => {
    expect(curve(-2)).toBe(curve(0));
    expect(curve(7)).toBe(0);
  });
});

describe('depthAt', () => {
  const soft = softOf(22, 22);

  it('is the distance to the side along a straight edge, with the side in the direction it points', () => {
    // 400 by 100, the point 5 pixels below the top edge, far from any corner.
    const top = depthAt(10, -45, 200, 50, 22, soft);
    expect(top.d).toBeCloseTo(5, 2);
    expect(top.nx).toBeCloseTo(0, 6);
    expect(top.ny).toBeCloseTo(-1, 6);
    const left = depthAt(-195, 3, 200, 50, 22, soft);
    expect(left.d).toBeCloseTo(5, 2);
    expect(left.nx).toBeCloseTo(-1, 6);
    expect(left.ny).toBeCloseTo(0, 6);
  });

  it('follows the corner round: the direction is a unit vector that points along the radius from the arc\'s centre', () => {
    // The centre of the top left arc is 22 in from both sides: (-178, -28). A point on the diagonal, 2 pixels in from the arc, where the lines
    // of equal depth still have the corner of the edge itself (their radius is 22 - d, down to `soft`, which is 19.8 here).
    const k = Math.SQRT1_2;
    const p = depthAt(-178 - 20 * k, -28 - 20 * k, 200, 50, 22, soft);
    expect(p.d).toBeCloseTo(2, 1);
    expect(Math.hypot(p.nx, p.ny)).toBeCloseTo(1, 6);
    expect(p.nx).toBeCloseTo(-k, 3);
    expect(p.ny).toBeCloseTo(-k, 3);
  });

  it('is the same on all four sides: the shape is symmetric', () => {
    const a = depthAt(-170, -40, 200, 50, 22, soft);
    for (const [sx, sy] of [[1, 1], [-1, 1], [1, -1]] as const) {
      const b = depthAt(-170 * sx, -40 * sy, 200, 50, 22, soft);
      expect(b.d).toBeCloseTo(a.d, 9);
      expect(b.nx).toBeCloseTo(a.nx * sx, 9);
      expect(b.ny).toBeCloseTo(a.ny * sy, 9);
    }
  });

  it('puts a point outside the shape on the edge itself, and gives no direction at the very middle', () => {
    expect(depthAt(-199.9, -49.9, 200, 50, 22, soft).d).toBe(0);
    const middle = depthAt(0, 0, 200, 50, 22, soft);
    expect(middle.d).toBeGreaterThan(40);
    expect(Number.isFinite(middle.nx) && Number.isFinite(middle.ny)).toBe(true);
  });

  it('writes into the object it is given, so that a loop over a map allocates nothing', () => {
    const into = { d: 9, nx: 9, ny: 9 };
    expect(depthAt(10, -45, 200, 50, 22, soft, into)).toBe(into);
    expect(into.d).toBeCloseTo(5, 2);
  });

  it('copes with a rectangle with square corners and with one that is smaller than its bevel', () => {
    expect(depthAt(-98, -18, 100, 20, 0, 0).d).toBeCloseTo(2, 2);
    const tiny = depthAt(0, 0, 3, 2, 12, softOf(12, 11));
    expect(Number.isFinite(tiny.d)).toBe(true);
  });
});

describe('mapPixels', () => {
  const w = 240;
  const h = 90;
  const map = mapPixels(w, h, 22, 22);

  it('is as large as asked, opaque, and flat (the middle of the scale) where the glass is flat', () => {
    expect(map.length).toBe(w * h * 4);
    const at = ((h / 2) * w + w / 2) * 4;
    expect([map[at], map[at + 1], map[at + 2], map[at + 3]]).toEqual([NEUTRAL, NEUTRAL, NEUTRAL, 255]);
    for (let i = 3; i < map.length; i += 4) expect(map[i]).toBe(255);
  });

  it('moves the picture inwards at every side: the shift points away from the side it is near', () => {
    // Red is the shift along x: a value above the middle takes the picture from further right. At the left edge it must, at the right edge not.
    const row = Math.floor(h / 2);
    expect(map[(row * w + 1) * 4]!).toBeGreaterThan(NEUTRAL + 20);
    expect(map[(row * w + w - 2) * 4]!).toBeLessThan(NEUTRAL - 20);
    // Green is the same along y.
    const column = Math.floor(w / 2);
    expect(map[(1 * w + column) * 4 + 1]!).toBeGreaterThan(NEUTRAL + 20);
    expect(map[((h - 2) * w + column) * 4 + 1]!).toBeLessThan(NEUTRAL - 20);
  });

  it('is mirrored: a pixel and the one across the middle have shifts that are opposite, within a step', () => {
    for (let y = 0; y < h; y += 7)
      for (let x = 0; x < w; x += 5) {
        const a = (y * w + x) * 4;
        const b = ((h - 1 - y) * w + (w - 1 - x)) * 4;
        expect(Math.abs(map[a]! + map[b]! - 255)).toBeLessThanOrEqual(1);
        expect(Math.abs(map[a + 1]! + map[b + 1]! - 255)).toBeLessThanOrEqual(1);
      }
  });

  it('shifts less the further in it is, never turning round', () => {
    const row = Math.floor(h / 2);
    let last = 255;
    for (let x = 0; x < 30; x++) {
      const v = map[(row * w + x) * 4]!;
      expect(v).toBeLessThanOrEqual(last);
      last = v;
    }
  });
});

describe('the map in nine parts', () => {
  it('cuts a side that is short drawn whole, and a long one in two ends and one line between them', () => {
    expect(cutOf(60, 30)).toEqual({ whole: true, spans: [{ from: 0, to: 0, size: 60, length: 60 }] });
    expect(cutOf(61, 30).whole).toBe(true);
    const long = cutOf(200, 30);
    expect(long.whole).toBe(false);
    // The ends are as long as the cap, the line is stretched to what is left and reaches one pixel under each end.
    expect(long.spans).toEqual([
      { from: 0, to: 0, size: 30, length: 30 },
      { from: 30, to: 29, size: 1, length: 142 },
      { from: 31, to: 170, size: 30, length: 30 },
    ]);
  });

  it('draws a long map with eight cells, and the picture they are cut from is 2 * cap + 1 on a side', () => {
    const cap = 40;
    const { width, height, cells } = partsOf(300, 200, cap);
    expect([width, height]).toEqual([81, 81]);
    expect(cells).toHaveLength(8);
    // The stretched cells come first, so that the corners lie over their ends.
    expect(cells.slice(0, 4).every((c) => c.sw === 1 || c.sh === 1)).toBe(true);
    expect(cells.slice(4).every((c) => c.sw === cap && c.sh === cap)).toBe(true);
    for (const c of cells) {
      expect(c.sx + c.sw).toBeLessThanOrEqual(width);
      expect(c.sy + c.sh).toBeLessThanOrEqual(height);
      expect(c.x).toBeGreaterThanOrEqual(0);
      expect(c.y).toBeGreaterThanOrEqual(0);
      expect(c.x + c.w).toBeLessThanOrEqual(300);
      expect(c.y + c.h).toBeLessThanOrEqual(200);
    }
  });

  it('has three cells where one side is short, one where both are, and draws a short side at its own length', () => {
    const cap = 40;
    const flat = partsOf(300, 64, cap);
    expect([flat.width, flat.height, flat.cells.length]).toEqual([81, 64, 3]);
    const tall = partsOf(64, 300, cap);
    expect([tall.width, tall.height, tall.cells.length]).toEqual([64, 81, 3]);
    const small = partsOf(50, 30, cap);
    expect([small.width, small.height, small.cells]).toEqual([50, 30, [{ sx: 0, sy: 0, sw: 50, sh: 30, x: 0, y: 0, w: 50, h: 30 }]]);
  });

  it('is exactly the map drawn whole, for ten sizes and shapes of edge (the greatest difference is 0)', () => {
    const shapes: [number, number, number, number][] = [
      // width, height, radius, bevel: the shelf, a short and a tall one, a panel, a menu, the bar, a tile, a key, a long dock, an upright dock.
      [480, 64, 22, 22],
      [301, 120, 22, 22],
      [324, 640, 26, 26],
      [236, 330, 14, 20],
      [1000, 35, 0, 9],
      [140, 96, 16, 12],
      [90, 56, 12, 12],
      [1900, 64, 22, 22],
      [64, 700, 22, 22],
      [257, 123, 18, 26],
    ];
    let worst = 0;
    for (const [w, h, r, bevel] of shapes) {
      const whole = mapPixels(w, h, r, bevel);
      const parts = assembleMap(w, h, r, bevel);
      worst = Math.max(worst, greatest(whole, parts));
    }
    expect(worst).toBe(0);
  });

  it('would not be exact with a cap that is too small: the check above has something to catch', () => {
    // The drawing's own cap, ceil(max(r, bevel) + 2), leaves a crease in a corner; cutting at it gives a difference.
    const [w, h, r, bevel] = [480, 120, 22, 22];
    const small = Math.ceil(Math.max(r, bevel) + 2);
    expect(small).toBeLessThan(capOf(r, bevel));
    const whole = mapPixels(w, h, r, bevel);
    const { width, height, cells } = partsOf(w, h, small);
    const tile = mapPixels(width, height, r, bevel);
    // Rebuild with the small cap by hand, the way assembleMap does.
    const out = new Uint8ClampedArray(w * h * 4);
    for (let i = 0; i < w * h; i++) out.set([NEUTRAL, NEUTRAL, NEUTRAL, 255], i * 4);
    for (const c of cells)
      for (let y = 0; y < c.h; y++)
        for (let x = 0; x < c.w; x++) {
          const sx = c.sx + (c.sw === c.w ? x : Math.min(c.sw - 1, Math.floor((x * c.sw) / c.w)));
          const sy = c.sy + (c.sh === c.h ? y : Math.min(c.sh - 1, Math.floor((y * c.sh) / c.h)));
          const from = (sy * width + sx) * 4;
          out.set(tile.subarray(from, from + 4), ((c.y + y) * w + c.x + x) * 4);
        }
    expect(greatest(whole, out)).toBeGreaterThan(2);
  });
});

describe('the light on the rim', () => {
  const r = 22;
  const bevel = 16;
  const scale = 2;
  const { pixels, size, cap } = rimPixels(r, bevel, LIGHT.dark, scale);
  const alpha = (x: number, y: number) => pixels[(y * size + x) * 4 + 3]!;

  it('is a picture of the corners and one line of each side: (2 * cap + 2) pixels, times the scale, on a side', () => {
    expect(cap).toBe(Math.ceil(Math.max(r, bevel) + 4));
    expect(size).toBe((2 * cap + 2) * scale);
    expect(pixels.length).toBe(size * size * 4);
  });

  it('is nothing in the middle, outside the rounded corner, and brightest on the rim', () => {
    expect(alpha(size / 2, size / 2)).toBe(0);
    expect(alpha(0, 0)).toBe(0);
    // Just inside the top edge, halfway along it.
    const top = Math.max(...Array.from({ length: 6 }, (_, y) => alpha(size / 2, y)));
    expect(top).toBeGreaterThan(100);
    // The same line a few bevels in has faded.
    expect(alpha(size / 2, Math.round(bevel * scale * 0.9))).toBeLessThan(top / 3);
  });

  it('is stronger on the side that faces the light (top left) than on the one that turns away (bottom right)', () => {
    const near = (x: number, y: number, dx: number, dy: number) => Math.max(...Array.from({ length: 6 }, (_, i) => alpha(x + dx * i, y + dy * i)));
    const m = size / 2;
    expect(near(m, 0, 0, 1)).toBeGreaterThan(near(m, size - 1, 0, -1));
    expect(near(0, m, 1, 0)).toBeGreaterThan(near(size - 1, m, -1, 0));
  });

  it('is brighter for the light scheme, which needs more to be seen at all', () => {
    const lit = rimPixels(r, bevel, LIGHT.light, scale);
    const sum = (a: Uint8ClampedArray) => a.reduce((s, v, i) => (i % 4 === 3 ? s + v : s), 0);
    expect(sum(lit.pixels)).toBeGreaterThan(sum(pixels));
  });
});
