import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import type { GlassStep, Material, Pane, Scheme } from '../types';
import { holdFor, holdPixel, holdPixels, limitOf, type Hold } from './limit';
import { holdOf, tintOf, type Surface } from './steps';

interface Case {
  name: string;
  scheme: Scheme;
  tint: [number, number, number];
  alpha: number;
  hold: number;
  in: [number, number, number];
  out: [number, number, number];
}

const cases = JSON.parse(
  readFileSync(fileURLToPath(new URL('../../../../crates/wowos-shell/src/glass_limit_cases.json', import.meta.url)), 'utf8'),
) as Case[];

const hold = (c: Case): Hold => ({ scheme: c.scheme, tint: c.tint, alpha: c.alpha, hold: c.hold });

describe('the table of cases that the core is held to as well', () => {
  it('is there, and large enough to mean something', () => {
    expect(cases.length).toBeGreaterThanOrEqual(80);
    expect(new Set(cases.map((c) => c.name)).size).toBe(cases.length);
    expect(cases.filter((c) => c.scheme === 'dark').length).toBeGreaterThan(20);
    expect(cases.filter((c) => c.scheme === 'light').length).toBeGreaterThan(20);
    // Some pixels change and some do not: a table in which nothing changes would pass any code.
    expect(cases.filter((c) => c.in.join() !== c.out.join()).length).toBeGreaterThan(30);
    expect(cases.filter((c) => c.in.join() === c.out.join()).length).toBeGreaterThan(20);
  });

  it('gives exactly the whole numbers of every case', () => {
    const wrong = cases.filter((c) => holdPixel(hold(c), c.in).join() !== c.out.join()).map((c) => `${c.name}: ${holdPixel(hold(c), c.in)} not ${c.out}`);
    expect(wrong).toEqual([]);
  });

  it('has the table\'s own rows where it names one, so that a changed table asks for the cases to be made again', () => {
    const named = /^(frosted|liquid) (dark|light) (bar|shelf|panel) (clear|thin|standard|dense): /;
    let seen = 0;
    for (const c of cases) {
      const m = named.exec(c.name);
      if (!m) continue;
      seen++;
      const pane: Pane = { material: m[1] as Material, scheme: m[2] as Scheme, step: m[4] as GlassStep };
      const surface = m[3] as Surface;
      expect([c.tint, c.alpha, c.hold], c.name).toEqual([tintOf(pane, surface)!.rgb, tintOf(pane, surface)!.alpha, holdOf(pane, surface)]);
    }
    expect(seen).toBeGreaterThan(60);
  });
});

describe('the limit', () => {
  it('is worked out as the plan says: (hold - alpha * grey of the tint) / (1 - alpha)', () => {
    // Dark: the grey of (24, 27, 34) by the weights of luminance is 26.8676; (108 - 0.1 * 26.8676) / 0.9 = 117.0147 of 255.
    const dark = limitOf({ scheme: 'dark', tint: [24, 27, 34], alpha: 0.1, hold: 108 })!;
    expect(dark * 255).toBeCloseTo(117.0147, 3);
    // Light: the grey of (250, 251, 253) by the weights of luma is 250.929.
    const light = limitOf({ scheme: 'light', tint: [250, 251, 253], alpha: 0.06, hold: 131 })!;
    expect(light * 255).toBeCloseTo((131 - 0.06 * 250.929) / 0.94, 3);
  });

  it('is none where the glass cannot get beyond its hold, or has no hold', () => {
    expect(limitOf({ scheme: 'dark', tint: [24, 27, 34], alpha: 0.25, hold: 255 })).toBeNull();
    expect(limitOf({ scheme: 'light', tint: [250, 251, 253], alpha: 0.3, hold: 5 })).toBeNull();
    expect(limitOf({ scheme: 'dark', tint: [24, 27, 34], alpha: 1, hold: 100 })).toBeNull();
    expect(limitOf({ scheme: 'dark', tint: [24, 27, 34], alpha: Number.NaN, hold: 100 })).toBeNull();
    expect(limitOf({ scheme: 'light', tint: [250, 251, 253], alpha: 0.1, hold: Number.POSITIVE_INFINITY })).toBeNull();
  });

  it('is held to by the finished glass at every step: dark glass is at most its hold, light glass at least', () => {
    // A seeded walk through the colour cube; the whole picture of a wallpaper is something in it.
    let seed = 12345;
    const random = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
    const pixels: [number, number, number][] = [];
    for (let i = 0; i < 400; i++) pixels.push([Math.floor(random() * 256), Math.floor(random() * 256), Math.floor(random() * 256)]);
    for (const v of [0, 255]) pixels.push([v, v, v]);
    const weights = { dark: [0.2126, 0.7152, 0.0722], light: [0.299, 0.587, 0.114] } as const;
    for (const material of ['frosted', 'liquid'] as const)
      for (const scheme of ['dark', 'light'] as const)
        for (const surface of ['bar', 'shelf', 'panel'] as const)
          for (const step of ['clear', 'thin', 'standard', 'dense'] as const) {
            const pane: Pane = { material, scheme, step };
            const h = holdFor(pane, surface);
            if (!h) continue;
            for (const p of pixels) {
              const q = holdPixel(h, p);
              const finished = [0, 1, 2].reduce((sum, i) => sum + weights[scheme][i]! * (h.alpha * h.tint[i]! + (1 - h.alpha) * q[i]!), 0);
              // Rounding in the right direction costs no more than one level of one channel.
              if (scheme === 'dark') expect(finished, `${material} ${scheme} ${surface} ${step} ${p}`).toBeLessThanOrEqual(h.hold + 1e-6);
              else expect(finished, `${material} ${scheme} ${surface} ${step} ${p}`).toBeGreaterThanOrEqual(h.hold - 1e-6);
            }
          }
  });

  it('does not touch a pixel that is not beyond it', () => {
    const h: Hold = { scheme: 'dark', tint: [24, 27, 34], alpha: 0.1, hold: 108 };
    for (const p of [[0, 0, 0], [10, 100, 30], [100, 100, 100], [117, 117, 117]] as const) expect(holdPixel(h, p)).toEqual([...p]);
    const l: Hold = { scheme: 'light', tint: [250, 251, 253], alpha: 0.06, hold: 131 };
    for (const p of [[255, 255, 255], [250, 140, 255], [200, 200, 200]] as const) expect(holdPixel(l, p)).toEqual([...p]);
  });

  it('rounds down for dark glass and up for light glass, never past the limit', () => {
    const dark: Hold = { scheme: 'dark', tint: [24, 27, 34], alpha: 0.1, hold: 108 };
    expect(holdPixel(dark, [255, 255, 255])).toEqual([117, 117, 117]);
    expect(holdPixel(dark, [118, 118, 118])).toEqual([117, 117, 117]);
    const light: Hold = { scheme: 'light', tint: [250, 251, 253], alpha: 0.06, hold: 131 };
    // The limit is 123.345 of 255.
    expect(holdPixel(light, [0, 0, 0])).toEqual([124, 124, 124]);
    expect(holdPixel(light, [123, 123, 123])).toEqual([124, 124, 124]);
    expect(holdPixel(light, [124, 124, 124])).toEqual([124, 124, 124]);
  });

  it('takes a number that is not a pixel value as the nearest one, and does not throw', () => {
    const h: Hold = { scheme: 'dark', tint: [24, 27, 34], alpha: 0.1, hold: 108 };
    expect(holdPixel(h, [300, -5, Number.NaN])).toEqual(holdPixel(h, [255, 0, 0]));
    expect(holdPixel(h, [12.4, 12.6, 99.5])).toEqual(holdPixel(h, [12, 13, 100]));
  });

  it('holds a whole picture in place, with and without alpha, and leaves the alpha alone', () => {
    const h: Hold = { scheme: 'dark', tint: [24, 27, 34], alpha: 0.1, hold: 108 };
    const rgba = new Uint8ClampedArray([255, 255, 255, 200, 0, 0, 0, 255, 255, 0, 0, 7]);
    holdPixels(rgba, h);
    expect([...rgba]).toEqual([...holdPixel(h, [255, 255, 255]), 200, 0, 0, 0, 255, ...holdPixel(h, [255, 0, 0]), 7]);
    const rgb = new Uint8ClampedArray([255, 255, 255, 1, 2, 3]);
    holdPixels(rgb, h, 3);
    expect([...rgb]).toEqual([117, 117, 117, 1, 2, 3]);
    // Nothing is held: nothing changes.
    const same = new Uint8ClampedArray([255, 255, 255, 255]);
    holdPixels(same, { ...h, hold: 255 });
    expect([...same]).toEqual([255, 255, 255, 255]);
  });
});
