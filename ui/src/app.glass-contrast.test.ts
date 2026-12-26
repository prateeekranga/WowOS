// Every kind, scheme, strength and surface of glass keeps its text readable over the worst picture the limit lets through, with the tokens that hold
// there; frosted glass at the usual strength is what it always was, to the letter; and the accent that the page chooses is safe on both schemes.
//
// `app.contrast.test.ts` pins single values and the figures of the review. This reads `glass_steps.json` (through `glass/steps.ts` and `glass/limit.ts`,
// which the core's own tests hold to the same numbers) and goes through all of it: a new step in the table, or a token that moves, fails here by name.
// Text needs 4.5:1 (WCAG 1.4.3, every size is under 18.66 px bold); a mark or the edge of a control needs 3:1 (1.4.11). Glass is the tint laid over the
// picture as the page lays it: in the numbers as written, not linearised.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { contrast, luminanceOf, over, parseColour, textContrast, type Colour, type Rgb } from './lib/contrast';
import { holdFor, holdPixel } from './lib/glass/limit';
import { paneStyle, tintOf, type Surface } from './lib/glass/steps';
import { accentFor, accentsFor, MARK_CONTRAST, START_ACCENT, TEXT_CONTRAST } from './lib/settings/accent';
import { entryOf } from './lib/settings/table';
import { Cascade, Stylesheet } from './lib/tokens';
import type { GlassStep, Material, Pane, Scheme } from './lib/types';
import table from '../../crates/wowos-shell/src/glass_steps.json';

const here = fileURLToPath(new URL('.', import.meta.url));
const app = new Stylesheet(readFileSync(`${here}app.css`, 'utf8'));
const liquid = new Stylesheet(readFileSync(`${here}lib/glass/liquid.css`, 'utf8'));
const NOT_FORCED = '@media not (forced-colors: active)';

const schemes: Scheme[] = ['dark', 'light'];
const materials: Material[] = ['frosted', 'liquid'];
const surfaces: Surface[] = ['bar', 'shelf', 'panel'];
const steps: GlassStep[] = ['clear', 'thin', 'standard', 'dense', 'solid'];

/** What an element of this kind has: `:root`, the rule of its scheme, and what liquid.css adds on liquid glass. */
function tokens(material: Material, scheme: Scheme): Cascade {
  const layers = [app.tokens(':root'), app.tokens(`[data-scheme='${scheme}']`)];
  if (material === 'liquid') layers.push(liquid.tokens(`[data-material='liquid'][data-scheme='${scheme}']`, NOT_FORCED));
  return new Cascade(layers);
}
const colour = (cascade: Cascade, name: string): Colour => {
  const c = parseColour(cascade.text(name));
  if (!c) throw new Error(`${name} (${cascade.text(name)}) is not a colour this test can read`);
  return c;
};
const rgb = (c: readonly number[]): Rgb => ({ r: c[0]!, g: c[1]!, b: c[2]! });

/**
 * The pictures to try: the corners of the colour cube and a grid through it (216), and every grey in steps of 15. The worst of them for each pair of
 * colours is a corner or a grey, which is why these are enough; the glass library's own test runs 26,000 random colours.
 */
const pictures: [number, number, number][] = [];
for (const r of [0, 51, 102, 153, 204, 255]) for (const g of [0, 51, 102, 153, 204, 255]) for (const b of [0, 51, 102, 153, 204, 255]) pictures.push([r, g, b]);
for (let level = 0; level <= 255; level += 15) pictures.push([level, level, level]);

/** The finished glass over each of the pictures, as the core and the page make it: the limit first, then the tint. Solid glass is its flat colour. */
function glassOf(pane: Pane, surface: Surface, cascade: Cascade): Rgb[] {
  if (pane.step === 'solid') return [over(colour(cascade, surface === 'panel' ? '--panel-solid' : '--glass-solid'), { r: 0, g: 0, b: 0 })];
  const tint = tintOf(pane, surface)!;
  const hold = holdFor(pane, surface);
  const tinted: Colour = { ...rgb(tint.rgb), a: tint.alpha };
  return pictures.map((picture) => over(tinted, rgb(hold ? holdPixel(hold, picture) : picture)));
}

/** The weakest contrast of a token against everything it can lie on, with `lay` (a tile, a hover, a press) over the glass when there is one. */
function weakest(text: Colour, grounds: Rgb[], lay?: Colour): { ratio: number } {
  return { ratio: Math.min(...grounds.map((ground) => textContrast(text, lay ? over(lay, ground) : ground))) };
}

describe('the table', () => {
  it('has the steps and surfaces that this test goes through: a new one has to be added here', () => {
    for (const material of materials) {
      for (const scheme of schemes) {
        expect(Object.keys(table.steps[material][scheme]).sort(), `${material} ${scheme}`).toEqual([...surfaces].sort());
        for (const surface of surfaces) {
          const listed = Object.keys(table.steps[material][scheme][surface]).sort();
          expect(listed, `${material} ${scheme} ${surface}`).toEqual(steps.filter((s) => s !== 'solid').sort());
        }
      }
    }
  });
});

/** The pairs of a token and what it lies on: the glass itself, or the glass with a tile, a hover or a press laid over it. */
const pairs = {
  fg: ['--fg', undefined],
  dim: ['--fg-dim', undefined],
  'fg on hover': ['--fg', '--hover'],
  'fg on press': ['--fg', '--press'],
  'dim on hover': ['--fg-dim', '--hover'],
  'dim on press': ['--fg-dim', '--press'],
  'fg on a tile': ['--fg', '--tile'],
  'dim on a tile': ['--fg-dim', '--tile'],
  danger: ['--danger-text', undefined],
  focus: ['--focus', undefined],
} as const;
type Pair = keyof typeof pairs;

/** The weakest ratio of each pair on one kind of glass, over every picture the limit lets through. */
function ratios(material: Material, scheme: Scheme, surface: Surface, step: GlassStep): Record<Pair, number> {
  const cascade = tokens(material, scheme);
  const grounds = glassOf({ scheme, material, step }, surface, cascade);
  return Object.fromEntries(
    Object.entries(pairs).map(([name, [token, lay]]) => [name, weakest(colour(cascade, token), grounds, lay ? colour(cascade, lay) : undefined).ratio]),
  ) as Record<Pair, number>;
}

describe.each(materials)('text on %s glass', (material) => {
  describe.each(schemes)('%s scheme', (scheme) => {
    const say = (cell: string, name: string, ratio: number, goal: number) =>
      expect(ratio, `${material} ${scheme} ${cell}: ${name}`).toBeGreaterThanOrEqual(goal);

    // The menu bar and everything that opens hold text. The dock's shelf holds none (its names are on a label of their own, `--label-tint`), only marks.
    it.each(steps)('%s: text reads on the menu bar and on a panel, over any picture the limit lets through', (step) => {
      for (const surface of ['bar', 'panel'] as const) say(`${surface} ${step}`, '--fg', ratios(material, scheme, surface, step).fg, TEXT_CONTRAST);
    });

    it.each(steps)('%s: on a panel dim text, red text and the text of tiles read, and the keyboard ring stands out', (step) => {
      const found = ratios(material, scheme, 'panel', step);
      for (const name of ['dim', 'danger', 'fg on a tile', 'dim on a tile'] as const) say(`panel ${step}`, name, found[name], TEXT_CONTRAST);
      say(`panel ${step}`, 'focus', found.focus, MARK_CONTRAST);
    });

    it.each(steps)('%s: on a panel the row that the pointer is on reads, and the one that is pressed', (step) => {
      const found = ratios(material, scheme, 'panel', step);
      say(`panel ${step}`, 'fg on hover', found['fg on hover'], TEXT_CONTRAST);
      say(`panel ${step}`, 'fg on press', found['fg on press'], TEXT_CONTRAST);
    });

    // The sheet of liquid glass has fills of its own for the bar (`Bar.svelte`): the dark ones are tokens, and light glass is lit with white under dark text.
    it.runIf(material === 'liquid' && scheme === 'dark').each(steps)('%s: a word of the menu bar reads while the pointer is on it and while its menu is open', (step) => {
      const cascade = tokens(material, scheme);
      const grounds = glassOf({ scheme, material, step }, 'bar', cascade);
      for (const fill of ['--bar-hover', '--bar-press']) say(`bar ${step}`, fill, weakest(colour(cascade, '--fg'), grounds, colour(cascade, fill)).ratio, TEXT_CONTRAST);
    });

    // Where hover and press take text below 4.5 they do today, on frosted glass at the usual strength (the bar's buttons are 3.7:1 and 3.2:1 on dark glass
    // over the brightest picture, and the ring on the bar is 2.6:1). Nothing is to be weaker than that, or than the goal where today's is above it,
    // by more than a tenth.
    it.each(steps)('%s: hover, press and the keyboard ring are no weaker than frosted glass at the usual strength has them today', (step) => {
      for (const surface of ['bar', 'panel'] as const) {
        const today = ratios('frosted', scheme, surface, 'standard');
        const found = ratios(material, scheme, surface, step);
        for (const name of ['fg on hover', 'fg on press', 'dim on hover', 'dim on press', 'focus'] as const) {
          const goal = name === 'focus' ? MARK_CONTRAST : TEXT_CONTRAST;
          say(`${surface} ${step}`, `${name} (today ${today[name].toFixed(2)})`, found[name], Math.min(goal, today[name] - 0.1));
        }
      }
    });
  });
});

describe('frosted glass at the usual strength', () => {
  // What app.css had before liquid glass came, token for token. The kind of glass that is not liquid is to stay as it was, to the letter.
  const todays: Record<Scheme, Record<string, string>> = {
    dark: {
      '--fg': 'rgb(255 255 255 / 0.94)',
      '--fg-dim': 'rgb(255 255 255 / 0.72)',
      '--fg-faint': 'rgb(255 255 255 / 0.36)',
      '--hover': 'rgb(255 255 255 / 0.13)',
      '--press': 'rgb(255 255 255 / 0.2)',
      '--separator': 'rgb(255 255 255 / 0.13)',
      '--glass-tint': 'rgb(24 27 34 / 0.44)',
      '--bar-tint': 'rgb(24 27 34 / 0.64)',
      '--glass-solid': 'rgb(32 35 42)',
      '--glass-edge': 'rgb(255 255 255 / 0.16)',
      '--glass-rim': 'rgb(0 0 0 / 0.38)',
      '--panel-tint': 'rgb(34 37 45 / 0.84)',
      '--panel-solid': 'rgb(38 41 49)',
      '--danger-text': '#ffa59f',
      '--focus': '#8ab8ff',
      '--control-edge': 'transparent',
      '--tile': 'rgb(255 255 255 / 0.09)',
      '--well': 'rgb(255 255 255 / 0.13)',
      '--text-shadow': '0 0 1px rgb(0 0 0 / 0.28), 0 1px 2px rgb(0 0 0 / 0.16)',
      '--shadow-panel': '0 0 0 0.5px rgb(0 0 0 / 0.5), 0 8px 20px rgb(0 0 0 / 0.38), 0 2px 7px rgb(0 0 0 / 0.24)',
    },
    light: {
      '--fg': 'rgb(0 0 0 / 0.88)',
      '--fg-dim': 'rgb(0 0 0 / 0.62)',
      '--fg-faint': 'rgb(0 0 0 / 0.34)',
      '--hover': 'rgb(0 0 0 / 0.08)',
      '--press': 'rgb(0 0 0 / 0.14)',
      '--separator': 'rgb(0 0 0 / 0.1)',
      '--glass-tint': 'rgb(250 251 253 / 0.5)',
      '--bar-tint': 'rgb(250 251 253 / 0.5)',
      '--glass-solid': 'rgb(240 242 246)',
      '--glass-edge': 'rgb(255 255 255 / 0.7)',
      '--glass-rim': 'rgb(0 0 0 / 0.14)',
      '--panel-tint': 'rgb(248 249 252 / 0.76)',
      '--panel-solid': 'rgb(244 245 249)',
      '--danger-text': '#8c1d18',
      '--focus': '#1b58b8',
      '--control-edge': 'rgb(0 0 0 / 0.5)',
      '--tile': 'rgb(255 255 255 / 0.6)',
      '--well': 'rgb(0 0 0 / 0.1)',
      '--text-shadow': 'none',
      '--shadow-panel': '0 0 0 0.5px rgb(0 0 0 / 0.16), 0 8px 20px rgb(0 0 0 / 0.2), 0 2px 7px rgb(0 0 0 / 0.12)',
    },
  };

  it.each(schemes)('has every token of %s glass as it was, and nothing in liquid.css reaches it', (scheme) => {
    const cascade = tokens('frosted', scheme);
    for (const [name, value] of Object.entries(todays[scheme])) expect(cascade.raw(name), `${scheme} ${name}`).toBe(value);
    // liquid.css writes only under `[data-material='liquid']`, so a root that does not say so has none of it.
    for (const rule of liquid.rules) for (const selector of rule.selectors) expect(selector).toMatch(/^\[data-material='liquid'\]/);
  });

  it.each(schemes)('is cut with the tints that app.css has (the page sets them from the table, and until it does these count), %s scheme', (scheme) => {
    const style = paneStyle({ scheme, material: 'frosted', step: 'standard' });
    const cascade = tokens('frosted', scheme);
    for (const name of ['--bar-tint', '--glass-tint', '--panel-tint']) expect(style[name], `${scheme} ${name}`).toBe(cascade.raw(name));
  });

  it.each(schemes)('is never held, and bar, shelf and panel keep the weakest text they ever had, %s scheme', (scheme) => {
    for (const surface of surfaces) {
      expect(holdFor({ scheme, material: 'frosted', step: 'standard' }, surface), `${scheme} ${surface}`).toBeNull();
      expect(holdFor({ scheme, material: 'frosted', step: 'dense' }, surface), `${scheme} ${surface}`).toBeNull();
    }
  });
});

describe('the accent that the page chooses', () => {
  const eight = Object.entries(entryOf('appearance.accent')!.colours!);

  it('is mapped by scheme in app.css, with WowOS\'s blue as what holds until the state has come', () => {
    for (const scheme of schemes) {
      const own = app.tokens(`[data-scheme='${scheme}']`);
      expect(own['--accent'], scheme).toBe(`var(--accent-${scheme}, ${START_ACCENT})`);
      expect(own['--accent-fg'], scheme).toBe(`var(--accent-fg-${scheme}, #fff)`);
    }
    expect(app.tokens(':root')['--accent']).toBe(START_ACCENT);
    expect(app.tokens(':root')['--accent-fg']).toBe('#fff');
  });

  it('is still replaced by the system colours in a contrast theme: that block comes after the mapping and has the same weight', () => {
    const text = readFileSync(`${here}app.css`, 'utf8');
    const forced = app.tokens('[data-scheme]', '@media (forced-colors: active)');
    expect(forced['--accent']).toBe('Highlight');
    expect(forced['--accent-fg']).toBe('HighlightText');
    expect(text.indexOf('@media (forced-colors: active)')).toBeGreaterThan(text.indexOf("[data-scheme='light'] {"));
  });

  it.each(schemes)('is safe for each of WowOS\'s eight, on the solid panel of %s glass, with text of 4.5:1 on it', (scheme) => {
    const cascade = tokens('frosted', scheme);
    const panel = over(colour(cascade, '--panel-solid'), { r: 0, g: 0, b: 0 });
    for (const [word, hex] of eight) {
      const found = accentFor(hex, scheme);
      const fill = parseColour(found.colour)!;
      expect(textContrast(fill, panel), `${word} on ${scheme}`).toBeGreaterThanOrEqual(MARK_CONTRAST);
      expect(contrast(found.text === '#fff' ? 1 : 0, luminanceOf(fill)), `${word} text on ${scheme}`).toBeGreaterThanOrEqual(TEXT_CONTRAST);
    }
  });

  it('is WowOS\'s blue, with white text, for a person who chose nothing', () => {
    const [word, hex] = eight[0]!;
    expect(word).toBe(entryOf('appearance.accent')!.default);
    expect(accentsFor(hex)).toEqual({ dark: { colour: START_ACCENT, text: '#fff' }, light: { colour: START_ACCENT, text: '#fff' } });
  });
});
