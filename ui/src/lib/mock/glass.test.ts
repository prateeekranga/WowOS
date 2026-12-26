import { describe, expect, it } from 'vitest';
import { holdFor } from '../glass/limit';
import type { Surface } from '../glass/steps';
import type { Appearance, GlassStep, Material, Pane, Scheme } from '../types';
import { defaultSettings } from './data';
import {
  CLEAR,
  MOST_LIQUID_PIXELS,
  SOFT,
  barStrip,
  clearFilter,
  clearSize,
  clearUnder,
  judged,
  judgingCut,
  planCut,
  scalesOf,
  seeded,
  shelfZone,
  softFilter,
  stripInputs,
} from './glass';

const pane = (material: Material, step: GlassStep, scheme: Scheme = 'dark'): Pane => ({ scheme, material, step });
const rect = { x: 120, y: 40, width: 500, height: 300 };
/** A stage at the scale of 1.25 with 1536 CSS pixels across: the copy of the wallpaper is 1920 physical pixels wide. */
const scales = scalesOf(1920, 1536);

describe('the copies of the wallpaper', () => {
  it('has the blurred one as it always was: a quarter of the stage, blurred by 10 and made more colourful by 1.6', () => {
    expect(SOFT.scale).toBe(0.25);
    expect(softFilter()).toBe('blur(10px) saturate(1.6)');
  });

  it('has the clear one at half the display, blurred by 3.2 physical pixels (1.6 in a copy of half the size) and more colourful by 1.18', () => {
    expect(CLEAR).toEqual({ shrink: 2, sigma: 3.2, saturation: 1.18 });
    expect(clearFilter()).toBe('blur(1.6px) saturate(1.18)');
    expect(clearUnder()).toBe('saturate(1.18)');
    expect(clearSize(1920, 1200)).toEqual({ width: 960, height: 600 });
    // 2.3 MB at four bytes a pixel, as the contract says for 1920 by 1200.
    expect(960 * 600 * 4).toBe(2_304_000);
    expect(clearSize(1921, 1201)).toEqual({ width: 961, height: 601 });
    expect(clearSize(0, 0)).toEqual({ width: 1, height: 1 });
  });

  it('has as many pixels of each copy for a pixel of the stage as there are: a quarter, and half of the physical ones', () => {
    expect(scalesOf(1920, 1536)).toEqual({ soft: 0.25, clear: 0.625 });
    expect(scalesOf(1536, 1536)).toEqual({ soft: 0.25, clear: 0.5 });
    expect(scalesOf(3840, 1920).clear).toBe(1);
    // A stage with no width has no scale that divides by it.
    expect(scalesOf(0, 0).clear).toBeGreaterThan(0);
  });
});

describe('the cut of a piece of glass', () => {
  it('is, for frosted glass at the standard step, what the stage always cut: the blurred copy, a quarter of the size, written as JPEG, held by nothing', () => {
    const cut = planCut(pane('frosted', 'standard'), 'panel', rect, scales)!;
    expect(cut).toEqual({
      copy: 'blurred',
      source: { x: 30, y: 10, width: 125, height: 75 },
      width: 125,
      height: 75,
      hold: null,
      type: 'image/jpeg',
    });
    // The same for the dense step, which the table does not hold either.
    expect(planCut(pane('frosted', 'dense'), 'bar', rect, scales)).toMatchObject({ copy: 'blurred', hold: null, type: 'image/jpeg' });
  });

  it('rounds the size as it always did and never makes a picture of no pixels', () => {
    const old = (length: number) => Math.max(1, Math.round(length * 0.25));
    for (const length of [1, 2, 6, 22, 27, 28, 29, 30, 33, 1536, 1537]) {
      const cut = planCut(pane('frosted', 'standard'), 'bar', { x: 0, y: 0, width: length, height: length }, scales)!;
      expect([cut.width, cut.height]).toEqual([old(length), old(length)]);
      expect(cut.width).toBeGreaterThanOrEqual(1);
    }
    expect(planCut(pane('liquid', 'standard'), 'bar', { x: 0, y: 0, width: 0, height: 0 }, scales)).toMatchObject({ width: 1, height: 1 });
  });

  it('is, for liquid glass, cut from the clear copy at half the physical pixels, held under the limit of its strength, and written as PNG', () => {
    for (const place of ['bar', 'shelf', 'panel'] as const) {
      for (const step of ['clear', 'thin', 'standard', 'dense'] as const) {
        for (const scheme of ['dark', 'light'] as const) {
          const wanted = pane('liquid', step, scheme);
          const cut = planCut(wanted, place, { ...rect, width: 300, height: 200 }, scales)!;
          expect(cut.copy, `${place} ${step} ${scheme}`).toBe('clear');
          expect(cut.type).toBe('image/png');
          // The table's limit, which the core holds its own pictures to: not a second one.
          expect(cut.hold).toEqual(holdFor(wanted, place));
          expect(cut.hold).not.toBeNull();
          expect(cut.source).toEqual({ x: 75, y: 25, width: 187.5, height: 125 });
          expect([cut.width, cut.height]).toEqual([188, 125]);
        }
      }
    }
  });

  it('has at most 40,000 pixels for liquid glass, in the shape of what it is for, and stays as it is when it has fewer', () => {
    expect(MOST_LIQUID_PIXELS).toBe(40_000);
    for (const [physical, css] of [[1920, 1536], [3840, 1920]] as const) {
      const at = scalesOf(physical, css);
      // The dock lying and upright, the Control Hub, a menu, the menu bar, and something small.
      for (const [width, height] of [[css, 144], [144, 900], [324, 640], [220, 300], [css, 30], [20, 20]] as const) {
        const cut = planCut(pane('liquid', 'standard'), 'panel', { x: 0, y: 0, width, height }, at)!;
        const [wide, high] = [width * at.clear, height * at.clear];
        const what = `${width} by ${height} on ${physical}`;
        // The same part of the copy, whatever the size of the picture that is made of it.
        expect(cut.source, what).toEqual({ x: 0, y: 0, width: wide, height: high });
        expect(cut.width * cut.height, what).toBeLessThanOrEqual(MOST_LIQUID_PIXELS);
        if (Math.round(wide) * Math.round(high) <= MOST_LIQUID_PIXELS) expect([cut.width, cut.height], what).toEqual([Math.round(wide), Math.round(high)]);
        else {
          expect(cut.width * cut.height, what).toBeGreaterThan(MOST_LIQUID_PIXELS * 0.95);
          expect(Math.abs((cut.width / cut.height) * (high / wide) - 1), what).toBeLessThan(0.03);
        }
      }
    }
    // Frosted glass is not touched by the limit.
    expect(planCut(pane('frosted', 'clear'), 'panel', { x: 0, y: 0, width: 4000, height: 3000 }, scales)).toMatchObject({ width: 1000, height: 750 });
  });

  it('holds the dark bar at the limit of the table: liquid and clear is held at 108 under a tint of 0.04', () => {
    const cut = planCut(pane('liquid', 'clear'), 'bar', rect, scales)!;
    expect(cut.hold).toEqual({ scheme: 'dark', tint: [24, 27, 34], alpha: 0.04, hold: 108 });
  });

  it('is, for frosted glass at the clear and thin steps, held and so written as PNG, as JPEG can put a pixel back over the limit', () => {
    for (const step of ['clear', 'thin'] as const) {
      const cut = planCut(pane('frosted', step), 'panel', rect, scales)!;
      expect(cut).toMatchObject({ copy: 'blurred', type: 'image/png' });
      expect(cut.hold).not.toBeNull();
    }
  });

  it('is none for solid glass, whatever the kind', () => {
    for (const material of ['liquid', 'frosted'] as const) for (const place of ['bar', 'shelf', 'panel', 'grid'] as const) expect(planCut(pane(material, 'solid'), place, rect, scales)).toBeNull();
  });

  it('is, for the App Grid and the view of all windows, the blurred copy with no limit, as it always was, whatever pane they are given', () => {
    for (const given of [pane('frosted', 'standard'), pane('frosted', 'clear'), pane('liquid', 'clear'), pane('liquid', 'dense', 'light')]) {
      expect(planCut(given, 'grid', rect, scales), JSON.stringify(given)).toEqual(judgingCut(rect, scales));
    }
    expect(judgingCut(rect, scales)).toMatchObject({ copy: 'blurred', hold: null, type: 'image/jpeg' });
  });

  it('is judged on the blurred copy for every kind: the same rectangle and size whatever pane the strip has', () => {
    const judging = judgingCut(rect, scales);
    expect(judging.source).toEqual({ x: 30, y: 10, width: 125, height: 75 });
    expect(judging.hold).toBeNull();
  });

  it('has a hold for every surface that has one in the table and none that the table does not know', () => {
    const surfaces: Surface[] = ['bar', 'shelf', 'panel'];
    for (const surface of surfaces) expect(planCut(pane('liquid', 'standard'), surface, rect, scales)!.hold).toEqual(holdFor(pane('liquid', 'standard'), surface));
  });
});

describe('the text colour', () => {
  it('is light on a dark picture and dark on a bright one, the cut being at 0.62', () => {
    expect(judged(0)).toBe('dark');
    expect(judged(0.62)).toBe('dark');
    expect(judged(0.6201)).toBe('light');
    expect(judged(1)).toBe('light');
  });
});

describe('where the strips lie', () => {
  it('has the bar across the stage at its height', () => {
    expect(barStrip(1536, 28)).toEqual({ x: 0, y: 0, width: 1536, height: 28 });
  });

  it('judges the dock on the middle half of its strip at its edge, as it always did', () => {
    const lying = { x: 0, y: 700, width: 1536, height: 100 };
    expect(shelfZone(lying, 'bottom')).toEqual({ x: 384, y: 728, width: 768, height: 66 });
    const standing = { x: 0, y: 28, width: 100, height: 772 };
    expect(shelfZone(standing, 'left')).toEqual({ x: 6, y: 221, width: 66, height: 386 });
    expect(shelfZone({ ...standing, x: 1436 }, 'right')).toEqual({ x: 1464, y: 221, width: 66, height: 386 });
  });
});

describe('what makes the strips be cut again', () => {
  const appearance = (change: Partial<Appearance> = {}) => ({ theme: 'dark' as Scheme, reduceTransparency: false, ...change });
  const keyOf = (edit: (settings: ReturnType<typeof defaultSettings>) => void = () => undefined, change: Partial<Appearance> = {}) => {
    const settings = defaultSettings();
    edit(settings);
    return JSON.stringify(stripInputs(settings, appearance(change)));
  };

  it('is the kind, the strength, the text colour, the strengths of the bar and the dock, the theme and Windows transparency', () => {
    const base = keyOf();
    const changes: [string, string][] = [
      ['kind', keyOf((s) => (s.appearance.material = 'frosted'))],
      ['strength', keyOf((s) => (s.appearance.glass = 'clear'))],
      ['text', keyOf((s) => (s.appearance.text = 'dark'))],
      ['bar strength', keyOf((s) => (s.bar.glass = 'dense'))],
      ['dock strength', keyOf((s) => (s.dock.glass = 'thin'))],
      ['theme', keyOf(undefined, { theme: 'light' })],
      ['transparency', keyOf(undefined, { reduceTransparency: true })],
    ];
    for (const [what, key] of changes) expect(key, what).not.toBe(base);
    expect(new Set([base, ...changes.map(([, key]) => key)]).size).toBe(changes.length + 1);
  });

  it('is not the accent, the motion or anything of the wallpaper, which do not change a strip', () => {
    const base = keyOf();
    expect(keyOf((s) => (s.appearance.accent = 'pink'))).toBe(base);
    expect(keyOf((s) => (s.appearance.motion = 'fewer'))).toBe(base);
    expect(keyOf((s) => (s.wallpaper.seed = 99))).toBe(base);
    expect(keyOf(undefined, { accent: '#ff0000', reduceMotion: true })).toBe(base);
  });
});

describe('a run of chance for a seed', () => {
  it('is the same for a seed, differs for the next, and stays from 0 up to but not including 1', () => {
    const [a, b, c] = [seeded(4), seeded(4), seeded(5)];
    const first = Array.from({ length: 50 }, () => a());
    expect(Array.from({ length: 50 }, () => b())).toEqual(first);
    expect(Array.from({ length: 50 }, () => c())).not.toEqual(first);
    for (const value of first) expect(value >= 0 && value < 1).toBe(true);
    // A seed that is large or not whole is taken as the number it comes to.
    expect(seeded(2.6e15)()).toBe(seeded(2.6e15)());
  });
});
