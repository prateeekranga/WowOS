import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { BRIGHT, DARK, MADE, MOST_SHAPES, PITCH, SOFTNESS, SQUARE, fillOf, paintMade, wallAsked, wallUrl, type Made, type Painter } from './glass-walls';

/** A painter that writes down what it is asked and keeps the rectangles with the colour they were filled with. */
function recording() {
  const rects: { x: number; y: number; width: number; height: number; fill: string }[] = [];
  const calls: string[] = [];
  const stops: [number, string][] = [];
  let fillStyle: unknown = '';
  const painter = {
    get fillStyle() {
      return fillStyle as string;
    },
    set fillStyle(value) {
      fillStyle = value;
    },
    fillRect: (x: number, y: number, width: number, height: number) => rects.push({ x, y, width, height, fill: typeof fillStyle === 'string' ? fillStyle : 'gradient' }),
    beginPath: () => calls.push('beginPath'),
    moveTo: () => calls.push('moveTo'),
    lineTo: () => calls.push('lineTo'),
    closePath: () => calls.push('closePath'),
    fill: () => calls.push(`fill ${typeof fillStyle === 'string' ? fillStyle : 'gradient'}`),
    arc: () => calls.push('arc'),
    createLinearGradient: () => ({ addColorStop: (at: number, colour: string) => stops.push([at, colour]) }),
  } as unknown as Painter;
  return { painter, rects, calls, stops };
}
const draw = (made: Made, width = 400, height = 300) => {
  const out = recording();
  paintMade(out.painter, made, width, height);
  return out;
};

describe('what ?wall= asks for', () => {
  it('is nothing without the word, and the stage keeps its own drawing', () => {
    expect(wallAsked('')).toBeNull();
    expect(wallAsked('?material=frosted')).toBeNull();
  });

  it('is a made picture for each of its seven words', () => {
    expect(MADE).toEqual(['white', 'black', 'checks', 'busy', 'bright', 'dark', 'lines']);
    for (const made of MADE) expect(wallAsked(`?wall=${made}`)).toEqual({ made });
  });

  it('is a picture of the painter for any other word of letters, digits and dashes, alone or among other words of the address', () => {
    expect(wallAsked('?wall=ridges-rose-dark-3')).toEqual({ picture: 'ridges-rose-dark-3' });
    expect(wallAsked('?glass=clear&wall=paper-blue-light-2&material=liquid')).toEqual({ picture: 'paper-blue-light-2' });
    expect(wallAsked('?wall=Silk-Graphite-Dark-2')).toEqual({ picture: 'Silk-Graphite-Dark-2' });
    expect(wallUrl('ridges-rose-dark-3')).toBe('/walls/ridges-rose-dark-3.jpg');
  });

  it('is nothing for a word that could reach beyond the folder of the pictures, or has no letters at all', () => {
    for (const word of ['', '..', '../x', 'a/b', 'a\\b', 'a.b', 'a b', 'a%2fb', 'a'.repeat(65), 'wall;x', '..%2f..%2fx']) {
      expect(wallAsked(`?wall=${encodeURIComponent(word)}`), JSON.stringify(word)).toBeNull();
    }
    expect(wallAsked('?wall=a%2Fb')).toBeNull();
  });

  // The folder is the builders' own, not part of the program: a checkout without it has nothing to ask.
  const folder = fileURLToPath(new URL('../../../../research/live-tools/walls/', import.meta.url));
  it.skipIf(!existsSync(folder))('names every picture that the painter has made for the shared server (the words in the folder are all taken)', () => {
    const names = readdirSync(folder).filter((name) => name.endsWith('.jpg'));
    expect(names.length).toBeGreaterThan(10);
    for (const name of names) expect(wallAsked(`?wall=${name.replace(/\.jpg$/, '')}`), name).toEqual({ picture: name.replace(/\.jpg$/, '') });
    // Nothing in the folder has the name of a made one, which would never be reached.
    for (const name of names) expect(MADE as readonly string[]).not.toContain(name.replace(/\.jpg$/, ''));
  });
});

describe('a picture of the painter, laid as fill', () => {
  it('covers the surface and is cut in the middle: a wide picture loses its sides, a tall one its top and bottom', () => {
    expect(fillOf({ width: 2000, height: 1000 }, 1000, 1000)).toEqual({ sx: 500, sy: 0, sw: 1000, sh: 1000, dx: 0, dy: 0, dw: 1000, dh: 1000 });
    expect(fillOf({ width: 1000, height: 2000 }, 1000, 1000)).toEqual({ sx: 0, sy: 500, sw: 1000, sh: 1000, dx: 0, dy: 0, dw: 1000, dh: 1000 });
  });

  it('is the whole picture when it has the shape of the surface, however large either is', () => {
    expect(fillOf({ width: 1920, height: 1200 }, 960, 600)).toEqual({ sx: 0, sy: 0, sw: 1920, sh: 1200, dx: 0, dy: 0, dw: 960, dh: 600 });
    expect(fillOf({ width: 960, height: 600 }, 3840, 2400)).toEqual({ sx: 0, sy: 0, sw: 960, sh: 600, dx: 0, dy: 0, dw: 3840, dh: 2400 });
  });

  it('never takes more than the picture has, or less than it needs, at any shape', () => {
    for (const [pw, ph, w, h] of [[1920, 1200, 1536, 960], [1920, 1200, 1280, 1024], [1920, 1200, 3840, 800], [1920, 1200, 500, 2000]] as const) {
      const { sx, sy, sw, sh } = fillOf({ width: pw, height: ph }, w, h);
      expect(sx).toBeGreaterThanOrEqual(0);
      expect(sy).toBeGreaterThanOrEqual(0);
      expect(sx + sw).toBeLessThanOrEqual(pw + 1e-9);
      expect(sy + sh).toBeLessThanOrEqual(ph + 1e-9);
      expect(sw / sh).toBeCloseTo(w / h, 9);
      // One side is the whole picture's.
      expect(Math.min(Math.abs(sw - pw), Math.abs(sh - ph))).toBeLessThan(1e-6);
    }
  });
});

describe('the made pictures', () => {
  it('is white and black: one rectangle over everything', () => {
    expect(draw('white').rects).toEqual([{ x: 0, y: 0, width: 400, height: 300, fill: 'rgb(255 255 255)' }]);
    expect(draw('black').rects).toEqual([{ x: 0, y: 0, width: 400, height: 300, fill: 'rgb(0 0 0)' }]);
  });

  it('is a flat grey of 235 and of 25 with a soft gradient of a few levels across', () => {
    for (const [made, level] of [['bright', BRIGHT], ['dark', DARK]] as const) {
      const { rects, stops } = draw(made);
      expect(level).toBe(made === 'bright' ? 235 : 25);
      expect(rects).toEqual([{ x: 0, y: 0, width: 400, height: 300, fill: 'gradient' }]);
      expect(stops).toEqual([[0, `rgb(${level - SOFTNESS} ${level - SOFTNESS} ${level - SOFTNESS})`], [1, `rgb(${level + SOFTNESS} ${level + SOFTNESS} ${level + SOFTNESS})`]]);
      expect(SOFTNESS).toBeGreaterThan(0);
      expect(SOFTNESS).toBeLessThan(16);
    }
  });

  it('is checks: squares of 24 pixels, black and white, with hard edges that fall on whole pixels', () => {
    expect(SQUARE).toBe(24);
    const { rects } = draw('checks', 100, 60);
    const [ground, ...black] = rects;
    expect(ground).toEqual({ x: 0, y: 0, width: 100, height: 60, fill: 'rgb(255 255 255)' });
    for (const one of black) {
      expect(one.fill).toBe('rgb(0 0 0)');
      expect([one.width, one.height]).toEqual([24, 24]);
      expect(Number.isInteger(one.x) && Number.isInteger(one.y)).toBe(true);
      // A black square is at a square of the board where column and row make an even number, and never next to another black one.
      expect(((one.x / 24) + (one.y / 24)) % 2).toBe(0);
    }
    // 100 by 60 has 5 columns and 3 rows of squares (the last of each cut off by the edge): 8 of the 15 are black.
    expect(black.length).toBe(8);
  });

  it('is lines: black ones a pixel wide and white ones two, upright and lying, over mid grey', () => {
    const { rects } = draw('lines', 140, 70);
    expect(rects[0]).toEqual({ x: 0, y: 0, width: 140, height: 70, fill: 'rgb(128 128 128)' });
    const lines = rects.slice(1);
    const kind = (fill: string, thick: number, upright: boolean) =>
      lines.filter((one) => one.fill === fill && (upright ? one.width === thick && one.height === 70 : one.height === thick && one.width === 140));
    expect(kind('rgb(0 0 0)', 1, true).map((one) => one.x)).toEqual(Array.from({ length: 140 / PITCH }, (_, at) => at * PITCH));
    expect(kind('rgb(0 0 0)', 1, false).map((one) => one.y)).toEqual(Array.from({ length: 70 / PITCH }, (_, at) => at * PITCH));
    expect(kind('rgb(255 255 255)', 2, true).length).toBe(140 / PITCH);
    expect(kind('rgb(255 255 255)', 2, false).length).toBe(Math.ceil((70 - 6) / PITCH));
    expect(lines.length).toBe(kind('rgb(0 0 0)', 1, true).length + kind('rgb(0 0 0)', 1, false).length + kind('rgb(255 255 255)', 2, true).length + kind('rgb(255 255 255)', 2, false).length);
  });

  it('is busy: many small shapes of both colours, the same picture each time, and never more than a ceiling', () => {
    const a = draw('busy');
    const b = draw('busy');
    expect(a.rects).toEqual(b.rects);
    expect(a.calls).toEqual(b.calls);
    const fills = new Set([...a.rects.map((one) => one.fill), ...a.calls.filter((call) => call.startsWith('fill ')).map((call) => call.slice(5))]);
    expect(fills).toEqual(new Set(['rgb(255 255 255)', 'rgb(0 0 0)']));
    expect(a.rects.length + a.calls.filter((call) => call === 'arc').length + a.calls.filter((call) => call === 'closePath').length).toBeGreaterThan(1000);
    // A very large display has no more shapes than the ceiling, which the drawing takes about a second for at worst.
    const large = draw('busy', 7680, 4320);
    expect(large.rects.length + large.calls.filter((call) => call === 'beginPath').length).toBeLessThanOrEqual(MOST_SHAPES + 1);
  });
});

describe('what stays out of the program', () => {
  it('is imported by the stage and by nothing else, and not by any test of a page', () => {
    const root = fileURLToPath(new URL('../../', import.meta.url));
    const sources = readdirSync(root, { recursive: true, encoding: 'utf8' })
      .map((path) => path.replaceAll('\\', '/'))
      .filter((path) => /\.(ts|svelte)$/.test(path) && !path.endsWith('.test.ts'));
    const users = sources.filter((path) => /from '[^']*\/glass-walls'|from '\.\/glass-walls'/.test(readFileSync(`${root}${path}`, 'utf8')));
    expect(users.sort()).toEqual(['surfaces/stage/Stage.svelte']);
  });
});
