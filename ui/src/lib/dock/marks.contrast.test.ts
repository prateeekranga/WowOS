// The marks of open apps must be seen on every ground they can have: on the glass of the shelf at each strength (over the darkest and the brightest
// picture its limit lets through), and with no shelf at all, on any picture that the dock's text colour is chosen for. A mark has the ring of the opposite
// shade, and what is asked is 3:1 between the mark and its ring (WCAG 1.4.11, non-text), which is what keeps it seen where the glass does not. The usual
// marks and their token are pinned beside the rest of the stylesheet in `app.contrast.test.ts`; this is the part that the dock adds: the accent colour as a
// mark, and no shelf.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { contrast, luminanceOf, over, parseColour, type Colour, type Rgb } from '../contrast';
import { holdOf, tintOf } from '../glass/steps';
import { accentFor } from '../settings/accent';
import { entryOf } from '../settings/table';
import { Stylesheet } from '../tokens';
import type { GlassStep, Material, Pane, Scheme } from '../types';
import { ACCENT_RING, BARE_MARK_RING, BARE_RING } from './marks';

const here = fileURLToPath(new URL('.', import.meta.url));
const sheet = new Stylesheet(readFileSync(`${here}../../app.css`, 'utf8'));
const liquid = new Stylesheet(readFileSync(`${here}../glass/liquid.css`, 'utf8'));
const NOT_FORCED = '@media not (forced-colors: active)';

const SCHEMES: readonly Scheme[] = ['dark', 'light'];
const MATERIALS: readonly Material[] = ['liquid', 'frosted'];
const STEPS: readonly GlassStep[] = ['clear', 'thin', 'standard', 'dense'];

/** The text colour of a scheme as a mark has it, on one kind of glass: liquid glass has values of its own for it. */
function fg(scheme: Scheme, material: Material): Colour {
  const own = material === 'liquid' ? liquid.tokens(`[data-material='liquid'][data-scheme='${scheme}']`, NOT_FORCED)['--fg'] : undefined;
  const value = own ?? sheet.cascade(':root', `[data-scheme='${scheme}']`).text('--fg');
  return parseColour(value)!;
}

const grey = (level: number): Rgb => ({ r: level, g: level, b: level });

/** The glass of the shelf over the darkest and over the brightest picture that its limit lets through: the tint over black, and over the hold or white. */
function extremes(pane: Pane): [Rgb, Rgb] {
  const tint = tintOf(pane, 'shelf')!;
  const hold = holdOf(pane, 'shelf');
  const picture = (level: number): Rgb => ({
    r: tint.alpha * tint.rgb[0] + (1 - tint.alpha) * level,
    g: tint.alpha * tint.rgb[1] + (1 - tint.alpha) * level,
    b: tint.alpha * tint.rgb[2] + (1 - tint.alpha) * level,
  });
  return pane.scheme === 'dark' ? [picture(0), hold === null ? picture(255) : grey(hold)] : [hold === null ? picture(0) : grey(hold), picture(255)];
}

/** The contrast of a mark of this colour with its ring, where both lie on this ground: what the eye has to tell apart at the edge of the mark. */
const markAgainstRing = (mark: Rgb, ring: Colour, ground: Rgb) => contrast(luminanceOf(over({ ...mark, a: 1 }, ground)), luminanceOf(over(ring, ground)));

/** WowOS's eight accents, and the colours Windows lets a person pick that are hardest to mark with: the palest, the darkest, and the middle ones. */
const accents: Record<string, string> = {
  ...(entryOf('appearance.accent')!.colours as Record<string, string>),
  'pale yellow': '#fff100',
  white: '#ffffff',
  black: '#000000',
  'dark blue': '#001a6e',
  'Windows blue': '#0078d4',
  'bright green': '#00cc6a',
  orange: '#f7630c',
  'pale grey': '#d1d1d1',
};

describe('a mark in the accent colour', () => {
  for (const scheme of SCHEMES) {
    it(`has 3:1 against its ring over the glass of the shelf at every strength and both kinds, ${scheme} glass, whatever the accent is`, () => {
      for (const [name, value] of Object.entries(accents)) {
        const mark = parseColour(accentFor(value, scheme).colour)!;
        for (const material of MATERIALS) {
          for (const step of STEPS) {
            for (const ground of extremes({ scheme, material, step })) {
              const ratio = markAgainstRing(mark, parseColour(ACCENT_RING[scheme])!, ground);
              expect(ratio, `${name} on ${material} ${step}`).toBeGreaterThanOrEqual(3);
            }
          }
        }
      }
    });
  }

  it('has a ring that is not slack: one a third as strong leaves some accent under 3:1 somewhere', () => {
    let worst = Infinity;
    for (const scheme of SCHEMES) {
      const ring = parseColour(ACCENT_RING[scheme])!;
      const weak = { ...ring, a: ring.a / 3 };
      for (const value of Object.values(accents)) {
        for (const step of STEPS) {
          for (const ground of extremes({ scheme, material: 'liquid', step })) worst = Math.min(worst, markAgainstRing(parseColour(accentFor(value, scheme).colour)!, weak, ground));
        }
      }
    }
    expect(worst).toBeLessThan(3);
  });
});

describe('the marks of a dock with no shelf', () => {
  // The picture of the desktop is the only ground. The core chooses the scheme of the text by the brightness of the picture under the dock, with a gap
  // between the two thresholds (`glass.rs`: light text up to 0.62, dark text from 0.54), so these are the grounds each scheme can be on.
  const range: Record<Scheme, [number, number]> = { dark: [0, Math.round(0.62 * 255)], light: [Math.round(0.54 * 255), 255] };

  for (const scheme of SCHEMES) {
    it(`gives 3:1 between the mark and the ring over every grey a ${scheme} scheme is chosen for, and the ring is the one the clearest glass has`, () => {
      const ring = parseColour(BARE_RING[scheme])!;
      const [from, to] = range[scheme];
      for (const material of MATERIALS) {
        for (let level = from; level <= to; level++) {
          expect(markAgainstRing(fg(scheme, material), ring, grey(level)), `${material} over grey ${level}`).toBeGreaterThanOrEqual(3);
        }
      }
    });
  }

  it('is the ring that app.css gives the clearest liquid glass, so that a dock without a shelf looks like one with the clearest glass', () => {
    expect(parseColour(BARE_RING.dark)).toEqual({ r: 0, g: 0, b: 0, a: 0.45 });
    expect(parseColour(BARE_RING.light)).toEqual({ r: 255, g: 255, b: 255, a: 0.7 });
  });

  it('is needed: a light mark alone is under 3:1 against the brightest grey that dark glass is chosen for, and the ring lifts it over', () => {
    // Dark marks on light glass are over 3:1 against every grey; there the ring is for the strong colours, which `app.contrast.test.ts` holds.
    const brightest = grey(range.dark[1]);
    const mark = fg('dark', 'liquid');
    expect(contrast(luminanceOf(over(mark, brightest)), luminanceOf(brightest))).toBeLessThan(3);
    expect(markAgainstRing(mark, parseColour(BARE_RING.dark)!, brightest)).toBeGreaterThanOrEqual(3);
  });
});

describe('the ring of a mark with no shelf, on a ground that is not one colour', () => {
  // One colour is not what lies under a mark: the colour of the text is chosen for the whole picture, and the picture may change from light to dark under a
  // single dot (stripes, checks, lines). So the proof is about every ground, whatever the scheme: the edge between the mark and its ring is there on all of them.
  const levels = Array.from({ length: 256 }, (_, level) => level);
  const strong: Rgb[] = ['#ff0000', '#00ff00', '#0000ff', '#ffff00', '#00ffff', '#ff00ff', '#e5243b', '#12a86b', '#ff7a00'].map((c) => parseColour(c)!);
  const grounds: Rgb[] = [...levels.map(grey), ...strong];
  const worstOf = (mark: Colour, ring: string) => Math.min(...grounds.map((ground) => markAgainstRing(over(mark, ground), parseColour(ring)!, ground)));

  for (const scheme of SCHEMES) {
    it(`is told from the mark by far more than 3:1 on every ground at all, ${scheme} scheme`, () => {
      for (const material of MATERIALS) expect(worstOf(fg(scheme, material), BARE_MARK_RING.auto[scheme]), material).toBeGreaterThanOrEqual(5);
    });

    it(`is told from a mark in the accent colour by 3:1 on every ground at all, ${scheme} scheme, whatever the accent is`, () => {
      for (const [name, value] of Object.entries(accents)) {
        const mark = { ...parseColour(accentFor(value, scheme).colour)!, a: 1 };
        expect(worstOf(mark, BARE_MARK_RING.accent[scheme]), name).toBeGreaterThanOrEqual(3);
      }
    });

    it(`is of the shade that the colour of the text is chosen for, ${scheme} scheme, so that on a plain ground of that shade there is only the dot`, () => {
      const plain = grey(scheme === 'dark' ? 0 : 255);
      expect(over(parseColour(BARE_MARK_RING.auto[scheme])!, plain)).toMatchObject(plain);
    });
  }

  it('is needed: the ring of the clearest glass leaves the mark under 3:1 somewhere', () => {
    expect(Math.min(...SCHEMES.map((scheme) => worstOf(fg(scheme, 'liquid'), BARE_RING[scheme])))).toBeLessThan(3.5);
  });
});
