import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { RIM_REACH, forgetRims, rimOf, rimStyle, scaleOf } from './rim';
import { usePage, type Page } from './page';

// Only the making of the picture is asked of the page by the rim; it counts what it was asked for.
let made: { width: number; height: number; opaque: number; light: number }[];
const page: Page = {
  make: () => {
    throw new Error('the rim makes no filter');
  },
  stock: () => {
    throw new Error('the rim needs no stock');
  },
  picture(pixels, width, height) {
    let opaque = 0;
    let light = 0;
    for (let i = 3; i < pixels.length; i += 4) {
      if (pixels[i]! > 0) opaque++;
      light += pixels[i]!;
    }
    made.push({ width, height, opaque, light });
    return `pic:${made.length}`;
  },
  decode: () => Promise.resolve(),
};

beforeEach(() => {
  made = [];
  forgetRims();
  usePage(page);
});
afterEach(() => {
  forgetRims();
  usePage(null);
});

describe('scaleOf', () => {
  it('is the whole number of pixels of the picture that go to a pixel of the page, from 1 to 3', () => {
    expect(scaleOf(1)).toBe(1);
    expect(scaleOf(1.25)).toBe(2);
    expect(scaleOf(1.5)).toBe(2);
    expect(scaleOf(2)).toBe(2);
    expect(scaleOf(2.5)).toBe(3);
    expect(scaleOf(3)).toBe(3);
    expect(scaleOf(8)).toBe(3);
  });

  it('is 1 for a ratio that is not a number or is not above nothing', () => {
    expect(scaleOf(Number.NaN)).toBe(1);
    expect(scaleOf(Number.POSITIVE_INFINITY)).toBe(1);
    expect(scaleOf(0)).toBe(1);
    expect(scaleOf(-2)).toBe(1);
  });
});

describe('rimOf', () => {
  it('makes a picture of the size of its corners, twice, and a little more', () => {
    const rim = rimOf(26, 26, 'dark', 1);
    // The reach of the light is at most RIM_REACH; the corner reaches further than the radius.
    expect(rim.cap).toBe(Math.ceil(Math.max(26, Math.min(26, RIM_REACH)) + 4));
    expect(made).toHaveLength(1);
    expect(made[0]!.width).toBe(2 * rim.cap + 2);
    expect(made[0]!.height).toBe(made[0]!.width);
    expect(rim.slice).toBe(rim.cap);
  });

  it('makes a picture that is larger on a sharper display, and slices it in its own pixels', () => {
    const one = rimOf(20, 20, 'dark', 1);
    const two = rimOf(20, 20, 'dark', 2);
    expect(two.cap).toBe(one.cap);
    expect(two.slice).toBe(2 * one.cap);
    expect(made[1]!.width).toBe(2 * made[0]!.width);
  });

  it('draws light on some of the picture and leaves the middle empty', () => {
    rimOf(26, 26, 'dark', 1);
    const { width, opaque } = made[0]!;
    expect(opaque).toBeGreaterThan(0);
    // A ring along the rim, not the whole picture.
    expect(opaque).toBeLessThan(width * width * 0.6);
  });

  it('is made once for a radius, a reach, a scheme and a scale, and kept', () => {
    const a = rimOf(26, 26, 'dark', 1);
    const b = rimOf(26, 26, 'dark', 1);
    expect(b).toBe(a);
    expect(made).toHaveLength(1);
    rimOf(26, 26, 'light', 1);
    rimOf(22, 26, 'dark', 1);
    rimOf(26, 26, 'dark', 2);
    expect(made).toHaveLength(4);
  });

  it('keeps one picture for every depth of bevel beyond the reach of the light', () => {
    const a = rimOf(26, 40, 'dark', 1);
    const b = rimOf(26, 30, 'dark', 1);
    expect(b).toBe(a);
    expect(made).toHaveLength(1);
  });

  it('keeps only a few: a window that is resized for a day does not collect one for every radius', () => {
    for (let r = 4; r < 60; r++) rimOf(r, 20, 'dark', 1);
    made.length = 0;
    // The latest are still there ...
    rimOf(59, 20, 'dark', 1);
    expect(made).toHaveLength(0);
    // ... the first is not.
    rimOf(4, 20, 'dark', 1);
    expect(made).toHaveLength(1);
  });

  it('draws more light on light glass than on dark glass, or it would not be seen', () => {
    const dark = rimOf(26, 26, 'dark', 1);
    const light = rimOf(26, 26, 'light', 1);
    expect(light.cap).toBe(dark.cap);
    expect(made[1]!.light).toBeGreaterThan(made[0]!.light * 1.2);
  });
});

describe('rimOf for a sheet that is no wider than its corners', () => {
  it('is made for exactly the room there is: a pill needs no more than its radius, or its light would fall below the glass', () => {
    const pill = rimOf(31, 22, 'dark', 2, 31.5);
    expect(pill.cap).toBe(31);
    expect(pill.slice).toBe(62);
    expect(pill).not.toBe(rimOf(31, 22, 'dark', 2));
  });

  it('is the same picture for every sheet that has room for the corners, whatever its size', () => {
    const roomy = rimOf(26, 22, 'dark', 1, 400);
    expect(rimOf(26, 22, 'dark', 1, 401)).toBe(roomy);
    expect(rimOf(26, 22, 'dark', 1)).toBe(roomy);
    expect(made).toHaveLength(1);
  });
});

describe('rimOf for a radius that is too large', () => {
  it('is that of the largest radius, made in no time, however round the style says the corner is', () => {
    const start = performance.now();
    const huge = rimOf(9999, 26, 'dark', 3);
    expect(performance.now() - start).toBeLessThan(1500);
    expect(huge).toBe(rimOf(64, 26, 'dark', 3));
    expect(huge.cap).toBe(68);
    expect(made).toHaveLength(1);
  });

  it('is that of a square corner for a radius that is no number', () => {
    expect(rimOf(Number.NaN, 26, 'dark', 1)).toBe(rimOf(0, 26, 'dark', 1));
  });
});

describe('rimStyle', () => {
  it('is a transparent border of the width of the corner, with the picture over it, sliced where the corner ends', () => {
    expect(rimStyle({ url: 'data:x', cap: 30, slice: 60 })).toEqual({
      border: '30px solid transparent',
      borderImage: 'url("data:x") 60 / 30px stretch',
    });
  });

  it('is never wider than half the sheet, or the element would be taller than the glass and its light would fall below it', () => {
    expect(rimStyle({ url: 'data:x', cap: 35, slice: 35 }, 31.5)).toEqual({
      border: '31px solid transparent',
      borderImage: 'url("data:x") 35 / 31px stretch',
    });
    expect(rimStyle({ url: 'data:x', cap: 30, slice: 30 }, 60).border).toBe('30px solid transparent');
    expect(rimStyle({ url: 'data:x', cap: 30, slice: 30 }, 0).border).toBe('1px solid transparent');
  });
});
