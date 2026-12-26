import { createHash } from 'node:crypto';
import { describe, expect, it } from 'vitest';
import { defaultSettings } from '../../lib/mock/data';
import { chosenSet, mockDesigns } from '../../lib/mock/wallpaper';
import type { Scheme, Settings } from '../../lib/types';
import { paintWallpaper } from './wallpaper';

/** The settings of a picture that WowOS draws: the usual ones with what a test says. */
const drawn = (over: Partial<Settings['wallpaper']>): Settings['wallpaper'] => ({ ...defaultSettings().wallpaper, source: 'drawn', ...over });

/**
 * A canvas context that writes down every call and every property that is set, in order, so that two drawings can be told apart by what they ask of the
 * canvas. Numbers are written to six places, so that nothing but a change of the drawing changes the log.
 */
function recording(): { ctx: CanvasRenderingContext2D; log: string[] } {
  const log: string[] = [];
  const text = (value: unknown): string => {
    if (typeof value === 'number') return value.toFixed(6);
    if (typeof value === 'string') return value;
    // A picture made by the drawing itself: what is in it is what is asked.
    if (typeof value === 'object' && value !== null && 'data' in value && value.data instanceof Uint8ClampedArray) {
      return `image:${createHash('sha1').update(value.data).digest('hex')}`;
    }
    return `[${Object.prototype.toString.call(value)}]`;
  };
  const gradient = (kind: string, args: number[]) => {
    const name = `${kind}(${args.map(text).join(',')})`;
    return { addColorStop: (at: number, colour: string) => log.push(`${name}.stop(${text(at)},${colour})`), name };
  };
  const target: Record<string, unknown> = {};
  const ctx = new Proxy(target, {
    get(_, key: string) {
      if (key in target) return target[key];
      if (key === 'createLinearGradient' || key === 'createRadialGradient') return (...args: number[]) => gradient(key, args);
      if (key === 'createImageData') return (w: number, h: number) => ({ data: new Uint8ClampedArray(w * h * 4), width: w, height: h });
      return (...args: unknown[]) => void log.push(`${key}(${args.map(text).join(',')})`);
    },
    set(_, key: string, value: unknown) {
      target[key] = value;
      log.push(`${key}=${typeof value === 'object' && value !== null && 'name' in value ? String((value as { name: string }).name) : text(value)}`);
      return true;
    },
  });
  return { ctx: ctx as unknown as CanvasRenderingContext2D, log };
}

const fingerprint = (log: string[]) => createHash('sha1').update(log.join('\n')).digest('hex');
const draw = (scheme: Scheme, chosen?: Parameters<typeof paintWallpaper>[4]) => {
  const { ctx, log } = recording();
  paintWallpaper(ctx, 1920, 1200, scheme, chosen);
  return log;
};

describe("the stand-in's own picture", () => {
  // What it asked of the canvas before there were designs, taken from the file as it was. A change of the drawing changes the fingerprint: if that is
  // meant, it is a change of what every page of the stage has been seen on, and the pictures before and after are to be compared again.
  it.each([
    ['dark', '5ba82370798ca0f56605b85af18cea023a0f5ff7'],
    ['light', '279aa75cd87d4ebfdae3a24d6b0e44d4d32c596d'],
  ] as const)('is what it always was when no design is chosen, %s', (scheme, expected) => {
    const log = draw(scheme);
    expect(log.length).toBeGreaterThan(40);
    expect(fingerprint(log)).toBe(expected);
  });
});

describe('a chosen design', () => {
  const sets = (['haze', 'ridges', 'silk', 'paper'] as const).flatMap((design) =>
    (['light', 'dark'] as const).map((scheme) => [design, scheme] as const),
  );

  it.each(sets)('draws %s in its own colours, %s, and differs from the stand-in picture and from the other designs', (design, scheme) => {
    const wallpaper = drawn({ design, palette: 'blue', scheme, seed: 7 });
    const chosen = chosenSet(wallpaper, 'dark')!;
    const log = draw(scheme, chosen);
    expect(log.length).toBeGreaterThan(5);
    expect(fingerprint(log)).not.toBe(fingerprint(draw(scheme)));
    for (const other of ['haze', 'ridges', 'silk', 'paper'] as const) {
      if (other === design) continue;
      const set = chosenSet({ ...wallpaper, design: other }, 'dark')!;
      expect(fingerprint(draw(scheme, set)), `${design} against ${other}`).not.toBe(fingerprint(log));
    }
  });

  it('asks the canvas for colours it can read and for numbers that are numbers, in every design and set, light and dark', () => {
    const colour = /^(#[0-9a-f]{6}|rgb\(\d{1,3} \d{1,3} \d{1,3}( \/ [\d.]+)?\)|transparent)$/;
    for (const { id, palettes } of mockDesigns(true)) {
      for (const { id: palette } of palettes) {
        for (const scheme of ['light', 'dark'] as const) {
          const log = draw(scheme, chosenSet(drawn({ design: id, palette, scheme, seed: 11 }), 'dark')!);
          const where = `${id} ${palette} ${scheme}`;
          expect(log.join('\n'), where).not.toMatch(/NaN|Infinity|undefined/);
          for (const line of log) {
            const given = /^(?:fillStyle|shadowColor)=(.*)$/.exec(line)?.[1] ?? /\.stop\([^,]*,(.*)\)$/.exec(line)?.[1];
            if (given && !given.startsWith('createLinearGradient') && !given.startsWith('createRadialGradient')) expect(given, `${where}: ${line}`).toMatch(colour);
          }
        }
      }
    }
  });

  it('is the same picture every time for a seed, and another for the next seed', () => {
    for (const design of ['haze', 'ridges', 'silk', 'paper', 'ribbons', 'night', 'shallows', 'sands'] as const) {
      const at = (seed: number) => fingerprint(draw('dark', chosenSet(drawn({ design, palette: design === 'sands' ? 'sand' : 'blue', scheme: 'dark', seed }), 'dark')!));
      expect(at(5), design).toBe(at(5));
      expect(at(5), design).not.toBe(at(6));
    }
  });

  it('uses only the colours of its set (and mixes of them), never a colour of the stand-in picture', () => {
    for (const { id, palettes } of mockDesigns(true)) {
      const set = palettes[0]!;
      const chosen = chosenSet(drawn({ design: id, palette: set.id, scheme: 'light', seed: 3 }), 'dark')!;
      expect(chosen.colours).toEqual(set.light);
      const log = draw('light', chosen).join('\n');
      // The stand-in picture's own sky is not in a drawing of a design.
      expect(log, id).not.toContain('#bfe0ff');
    }
  });
});
