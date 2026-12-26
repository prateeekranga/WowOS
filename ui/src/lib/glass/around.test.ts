import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import type { Scheme } from '../types';
import { aroundOf, at, holdPixelsAmong, placesOf, rowOf, type Around, type Part } from './around';
import { greyOf, holdFor, holdPixel, holdPixelAmong, holdPixels, limitOf, type Hold } from './limit';

type Three = [number, number, number];
type Four = [number, number, number, number];
interface Means {
  name: string;
  width: number;
  height: number;
  ground: Three;
  boxes: [number, number, number, number, number, number, number][];
  columns: number;
  rows: number;
  cells: [number, number, number, number, number, number][];
}
interface Cases {
  means: Means[];
  cuts: { picture: number; part: Four; size: [number, number]; at: [number, number, number, number, number, number][] }[];
  pixels: { name: string; scheme: Scheme; tint: Three; alpha: number; hold: number; in: Three; around: Four; out: Three }[];
}

const cases = JSON.parse(readFileSync(fileURLToPath(new URL('../../../../crates/wowos-shell/src/glass_around_cases.json', import.meta.url)), 'utf8')) as Cases;

/** The pixels of a small picture of the cases: a ground and boxes on it, a later one over an earlier one. */
function pixelsOf({ width, height, ground, boxes }: Means): Uint8ClampedArray {
  const data = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const box = boxes.findLast(([left, top, w, h]) => x >= left && x < left + w && y >= top && y < top + h);
      data.set([...(box ? box.slice(4) : ground), 255], (y * width + x) * 4);
    }
  }
  return data;
}
const aroundOfCase = (one: Means): Around => aroundOf(pixelsOf(one), one.width, one.height)!;
const lying = (rgb: Three): Four => [...rgb, Math.round(greyOf(...rgb) * 255)];
const spread = (rgb: readonly number[]) => Math.max(...rgb) - Math.min(...rgb);

describe('the cases that the core is held to as well', () => {
  it('give the means of each picture byte for byte', () => {
    expect(cases.means).toHaveLength(4);
    for (const one of cases.means) {
      const { columns, rows, cells } = aroundOfCase(one);
      expect([columns, rows], one.name).toEqual([one.columns, one.rows]);
      for (const [x, y, ...four] of one.cells) expect([...cells.subarray((y * columns + x) * 4, (y * columns + x) * 4 + 4)], `${one.name}: ${x} ${y}`).toEqual(four);
    }
  });

  it('give what lies around the pixels of a cut byte for byte', () => {
    expect(cases.cuts).toHaveLength(7);
    for (const { picture, part, size, at: pixels } of cases.cuts) {
      const around = aroundOfCase(cases.means[picture]!);
      const columns = placesOf(part[0], part[2], size[0], around.columns);
      const rows = placesOf(part[1], part[3], size[1], around.rows);
      for (const [x, y, ...four] of pixels) {
        const row = rowOf(around, rows[y]!);
        expect([0, 1, 2, 3].map((c) => at(row, columns[x]!, c)), `${picture}: ${x} ${y}`).toEqual(four);
      }
    }
  });

  it('give what each pixel becomes, whole number for whole number', () => {
    expect(cases.pixels.length).toBeGreaterThanOrEqual(150);
    expect(cases.pixels.filter((one) => one.in.join() !== one.out.join()).length).toBeGreaterThanOrEqual(100);
    const wrong = cases.pixels.filter((one) => holdPixelAmong(one, one.in, one.around).join() !== one.out.join());
    expect(wrong.map((one) => `${one.name}: ${holdPixelAmong(one, one.in, one.around)} not ${one.out}`)).toEqual([]);
  });
});

describe('a pixel whose surroundings are known', () => {
  const panel = holdFor({ material: 'liquid', scheme: 'dark', step: 'standard' }, 'panel')!;

  it('ends at the limit or under it, whatever lies around, and stays as it is where it is under it already', () => {
    const limit = limitOf(panel)!;
    let seed = 4711;
    const next = () => (seed = (Math.imul(seed, 1103515245) + 12345) >>> 0) >>> 16;
    const colour = (): Three => [next() & 255, next() & 255, next() & 255];
    let went = 0;
    for (let n = 0; n < 40_000; n++) {
      const [pixel, near] = [colour(), lying(colour())];
      const out = holdPixelAmong(panel, pixel, near);
      if (greyOf(...out) > limit + 1e-9) throw new Error(`${pixel} among ${near} became ${out}`);
      if (greyOf(...pixel) <= limit) expect(out).toEqual(pixel);
      else went++;
    }
    expect(went).toBeGreaterThan(10_000);
  });

  it('keeps a white cloud and a star on a black sky without a colour, and gives a pale sun the colour of its glow', () => {
    expect(spread(holdPixelAmong(panel, [250, 250, 250], lying([250, 250, 250])))).toBeLessThanOrEqual(1);
    expect(spread(holdPixelAmong(panel, [255, 255, 255], lying([0, 0, 0])))).toBeLessThanOrEqual(1);
    const [sun, glow]: Three[] = [[255, 226, 196], [240, 145, 95]];
    const apart = (a: Three, b: Three) => Math.max(...a.map((c, i) => Math.abs(c - b[i]!)));
    expect(apart(holdPixelAmong(panel, sun!, lying(glow!)), holdPixelAmong(panel, glow!, lying(glow!)))).toBeLessThanOrEqual(12);
    expect(apart(holdPixel(panel, sun!), holdPixel(panel, glow!))).toBeGreaterThanOrEqual(30);
  });
});

describe('a picture held with what lies around it', () => {
  const one = cases.means[0]!;
  const part: Part = { around: aroundOfCase(one), x: 0.25, y: 0.125, width: 0.5, height: 0.375 };
  /** A cut of 48 by 22 from that part, one pixel of the picture each. */
  const cut = () => {
    const [whole, out] = [pixelsOf(one), new Uint8ClampedArray(48 * 22 * 4)];
    for (let y = 0; y < 22; y++) out.set(whole.subarray(((y + 7) * 96 + 24) * 4, ((y + 7) * 96 + 72) * 4), y * 48 * 4);
    return out;
  };
  const held = (hold: Hold, with_: Part | null) => {
    const data = cut();
    holdPixelsAmong(data, 48, hold, with_);
    return data;
  };
  const dark = holdFor({ material: 'liquid', scheme: 'dark', step: 'standard' }, 'panel')!;

  it('is held as each pixel of it is, and its alpha stays', () => {
    const [data, before] = [held(dark, part), cut()];
    const [columns, rows] = [placesOf(part.x, part.width, 48, part.around.columns), placesOf(part.y, part.height, 22, part.around.rows)];
    let changed = 0;
    for (let n = 0; n < 48 * 22; n++) {
      const row = rowOf(part.around, rows[Math.floor(n / 48)]!);
      const near = [0, 1, 2, 3].map((c) => at(row, columns[n % 48]!, c)) as Four;
      const [from, to] = [[...before.subarray(n * 4, n * 4 + 3)] as Three, [...data.subarray(n * 4, n * 4 + 4)]];
      expect(to).toEqual([...holdPixelAmong(dark, from, near), 255]);
      if (from.join() !== to.slice(0, 3).join()) changed++;
    }
    expect(changed).toBeGreaterThan(200);
  });

  it('is held as before by light glass, by a glass without a hold, and where nothing is known of what lies around', () => {
    const alone = (hold: Hold) => {
      const data = cut();
      holdPixels(data, hold);
      return data;
    };
    const light = holdFor({ material: 'liquid', scheme: 'light', step: 'standard' }, 'panel')!;
    expect(held(light, part)).toEqual(alone(light));
    expect(held({ ...dark, hold: 255 }, part)).toEqual(cut());
    expect(held(dark, null)).toEqual(alone(dark));
    expect(held(dark, part)).not.toEqual(alone(dark));
  });

  it('has no means for a picture without pixels, and never more than 40 along a side', () => {
    expect(aroundOf(new Uint8ClampedArray(0), 0, 5)).toBeNull();
    expect(aroundOf(new Uint8ClampedArray(8), 5, 5)).toBeNull();
    for (const [width, height] of [[1, 1], [3, 700], [300, 200], [200, 300]] as const) {
      const { columns, rows, cells } = aroundOf(new Uint8ClampedArray(width * height * 4), width, height)!;
      expect(Math.max(columns, rows)).toBeLessThanOrEqual(40);
      expect(columns <= width && rows <= height && cells.length === columns * rows * 4).toBe(true);
    }
  });
});
