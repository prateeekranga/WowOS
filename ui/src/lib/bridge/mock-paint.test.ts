// The stand-in's small pictures: every set that the stand-in offers has its pictures, light and dark, for both seeds; each is a real picture of the painter
// and at most 12,000 bytes; and none of them is part of the program's own pages (they are not below `ui/`).

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { mockDesigns } from '../mock/wallpaper';
import { mockPaintUrl } from './mock-paint';

const folder = fileURLToPath(new URL('../../../../research/live-tools/walls/', import.meta.url));
const fileOf = (address: string) => `${folder}${address.replace(/^walls\//, '')}`;

describe('the address of a small picture in the stand-in', () => {
  const ask = { design: 'ridges', palette: 'rose', dark: true, seed: 4, width: 320, height: 200 };

  it('is a file of the stand-in, named by the design, the set, light or dark, and one of the two seeds the painter was run for', () => {
    expect(mockPaintUrl({ ...ask, seed: 4 })).toBe('walls/card-ridges-rose-dark-1.jpg');
    expect(mockPaintUrl({ ...ask, seed: 5 })).toBe('walls/card-ridges-rose-dark-3.jpg');
    expect(mockPaintUrl({ ...ask, dark: false, design: 'paper', palette: 'green', seed: 2 })).toBe('walls/card-paper-green-light-2.jpg');
    expect(mockPaintUrl({ ...ask, design: 'silk', palette: 'graphite', seed: 3 })).toBe('walls/card-silk-graphite-dark-4.jpg');
    expect(mockPaintUrl({ ...ask, design: 'haze', palette: 'violet', seed: 1_000_000 })).toBe('walls/card-haze-violet-dark-3.jpg');
  });

  it('is the picture of the likeness for what a display shows, since the stand-in has no display, and none without one, for any display', () => {
    expect(mockPaintUrl({ now: 0, width: 240, height: 150, likeness: ask })).toBe(mockPaintUrl(ask));
    expect(mockPaintUrl({ now: 1, width: 240, height: 150, likeness: ask })).toBe(mockPaintUrl(ask));
    for (const display of [0, 1, 255]) expect(mockPaintUrl({ now: display, width: 240, height: 150 }), String(display)).toBe('');
  });

  it('has the four later designs too, in their own sets', () => {
    expect(mockPaintUrl({ ...ask, design: 'ribbons', palette: 'green', seed: 2 })).toBe('walls/card-ribbons-green-dark-1.jpg');
    expect(mockPaintUrl({ ...ask, design: 'night', palette: 'violet', dark: false, seed: 1 })).toBe('walls/card-night-violet-light-2.jpg');
    expect(mockPaintUrl({ ...ask, design: 'shallows', palette: 'blue', seed: 2 })).toBe('walls/card-shallows-blue-dark-1.jpg');
    expect(mockPaintUrl({ ...ask, design: 'sands', palette: 'sand', seed: 1 })).toBe('walls/card-sands-sand-dark-3.jpg');
  });

  it('draws a design that lacks the set asked for in its first, as the painter does, and the hue is no part of the address', () => {
    expect(mockPaintUrl({ ...ask, design: 'silk', palette: 'violet', seed: 2 })).toBe('walls/card-silk-blue-dark-2.jpg');
    expect(mockPaintUrl({ ...ask, hue: 90 })).toBe(mockPaintUrl(ask));
  });

  it('takes a design of the offered ones for `any` while it is what a display shows, the same one for the same seed', () => {
    const like = (seed: number) => ({ now: 0, width: 240, height: 150, likeness: { ...ask, design: 'any', palette: 'blue', seed } });
    for (const seed of [1, 2, 3, 4, 5, 6, 7, 8]) {
      expect(mockPaintUrl(like(seed)), String(seed)).toMatch(/^walls\/card-(haze|ridges|silk|paper|ribbons|night|shallows|sands)-(blue|sand)-dark-\d\.jpg$/);
      expect(mockPaintUrl(like(seed))).toBe(mockPaintUrl(like(seed)));
    }
    expect(new Set([1, 2, 3, 4].map((seed) => mockPaintUrl(like(seed)).split('-')[1])).size).toBeGreaterThan(1);
  });

  it('is none for a design the stand-in has no picture of, and a seed that is no number does no harm', () => {
    expect(mockPaintUrl({ ...ask, design: 'lava' })).toBe('');
    expect(mockPaintUrl({ ...ask, seed: Number.NaN })).toMatch(/^walls\/card-ridges-rose-dark-\d\.jpg$/);
  });
});

// The pictures lie in a folder that git leaves out: in a fresh copy of the sources there is nothing to look at, and the stand-in draws the colours of the set.
describe.skipIf(!existsSync(folder))('the pictures', () => {
  // Every design the painter has, also one that is not offered yet (`?designs=all` shows it).
  const sets = mockDesigns(true).flatMap((design) => design.palettes.map((palette) => ({ design: design.id, palette: palette.id })));

  it('are there for every set the stand-in has, in both versions and for both seeds, and nowhere that the program carries', () => {
    expect(sets.length).toBeGreaterThanOrEqual(21);
    for (const { design, palette } of sets) {
      for (const dark of [false, true]) {
        for (const seed of [0, 1]) {
          const address = mockPaintUrl({ design, palette, dark, seed, width: 1, height: 1 });
          expect(existsSync(fileOf(address)), address).toBe(true);
        }
      }
    }
    // The folder is beside the tools and not below `ui/`, where a build would pick it up.
    expect(folder).not.toMatch(/[\\/]ui[\\/]/);
  });

  it('are small, real pictures of the painter: a JPEG each, at most 12,000 bytes, and as many as there are sets, versions and seeds', () => {
    const files = readdirSync(folder).filter((name) => name.startsWith('card-'));
    expect(files).toHaveLength(sets.length * 2 * 2);
    for (const name of files) {
      expect(statSync(`${folder}${name}`).size, name).toBeLessThanOrEqual(12_000);
      const head = readFileSync(`${folder}${name}`).subarray(0, 3);
      expect([...head], name).toEqual([0xff, 0xd8, 0xff]);
    }
  });
});
