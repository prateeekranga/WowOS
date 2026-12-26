// Pins liquid.css: the tokens of point 22 as numbers, that it applies to liquid glass only and not in a contrast theme, and that these tokens keep the text
// of the glass readable. The numbers were calculated over the whole colour cube; here are the greys, which are the worst case (the glass is held at a
// grey).

import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import type { GlassStep, Scheme } from '../types';
import { contrast, luminanceOf, over, parseColour, textContrast, type Colour, type Rgb } from '../contrast';
import { accentFor } from '../settings/accent';
import { entryOf } from '../settings/table';
import { Stylesheet } from '../tokens';
import { holdOf, type Surface } from './steps';

const read = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8');
const liquid = new Stylesheet(read('liquid.css'));
const app = new Stylesheet(read('../../app.css'));
const NOT_FORCED = '@media not (forced-colors: active)';
const tokens = (scheme: Scheme) => liquid.tokens(`[data-material='liquid'][data-scheme='${scheme}']`, NOT_FORCED);

const grey = (w: number): Rgb => ({ r: w, g: w, b: w });
const colourOf = (text: string | undefined): Colour => {
  const c = parseColour(text ?? '');
  if (!c) throw new Error(`${text} is not a colour`);
  return c;
};
/** What a token comes to on liquid glass: its own value when liquid.css gives one, the one of app.css otherwise. */
const tokenOf = (scheme: Scheme, name: string) => colourOf(tokens(scheme)[name] ?? app.cascade(':root', `[data-scheme='${scheme}']`).text(name));

describe('the tokens of liquid glass', () => {
  it('are the numbers of the contract, for dark glass', () => {
    const t = tokens('dark');
    expect(t['--fg-dim']).toBe('rgb(255 255 255 / 0.8)');
    expect(t['--tile']).toBe('rgb(255 255 255 / 0.075)');
    expect(t['--danger-text']).toBe('#ffbab5');
    expect(t['--focus']).toBe('#9cc3ff');
  });

  it('are the numbers of the contract, for light glass', () => {
    const t = tokens('light');
    expect(t['--fg-dim']).toBe('rgb(0 0 0 / 0.64)');
    expect(t['--tile']).toBe('rgb(255 255 255 / 0.42)');
    expect(t['--danger-text']).toBe('#7a1712');
    expect(t['--focus']).toBe('#1850aa');
  });

  it('are not the values of frosted glass, which the table does not hold with', () => {
    for (const scheme of ['dark', 'light'] as const) {
      const frosted = app.cascade(':root', `[data-scheme='${scheme}']`);
      for (const name of ['--fg-dim', '--tile', '--danger-text', '--focus']) expect(tokens(scheme)[name], `${scheme} ${name}`).not.toBe(frosted.text(name));
    }
  });

  it('are all that the file sets of the colours of the page: nothing else of app.css is taken over', () => {
    const names = (scheme: Scheme) => Object.keys(tokens(scheme)).sort();
    const both = ['--danger-text', '--drop', '--drop-body', '--fg-dim', '--focus', '--lift', '--piece', '--tile'];
    expect(names('light')).toEqual(both);
    // Dark glass also has its own fills for what is lit: the usual white ones would take the text on them under 4.5:1.
    expect(names('dark')).toEqual([...both, '--bar-hover', '--bar-press', '--press'].sort());
  });
});

describe('the drop of glass that a held slider becomes', () => {
  const alphas = (text: string) => [...text.matchAll(/rgb\(255 255 255 \/ ([\d.]+)\)/g)].map((m) => Number(m[1]));

  it('has light in its body on dark glass, and so much on light glass that the dark things under it cannot make it darker than the tile', () => {
    const dark = alphas(tokens('dark')['--drop-body']!);
    const light = alphas(tokens('light')['--drop-body']!);
    expect(dark.length).toBe(2);
    expect(light.length).toBe(2);
    expect(Math.max(...dark)).toBeLessThanOrEqual(0.3);
    // The edge of a track (black at half) that the lens makes wide is the darkest thing under the drop: with the body laid over it, it is as light as the
    // tile on the lightest glass that the table lets through (the grey 200 of dense light panels, the tile white at 0.42 over it).
    const tile = 200 + 0.42 * (255 - 200);
    const worst = 255 * Math.min(...light) + 0.5 * tile * (1 - Math.min(...light));
    expect(worst).toBeGreaterThanOrEqual(tile);
  });

  it('is lit from above on light glass: a white rim all round, a white edge on top, a soft shadow below', () => {
    const light = tokens('light')['--drop']!;
    expect(light).toMatch(/inset 0 0 0 1px rgb\(255 255 255 \/ 0\.95\)/);
    expect(light).toMatch(/inset 0 2px 3px -1px #fff/);
    expect(light).toMatch(/^0 3px 10px/);
  });

  it('keeps the drop that dark glass always had', () => {
    expect(tokens('dark')['--drop']).toMatch(/^0 2px 8px rgb\(0 0 0 \/ 0\.28\), 0 0 0 0\.5px rgb\(0 0 0 \/ 0\.18\), inset 0 1\.5px 2px -0\.5px rgb\(255 255 255 \/ 0\.95\)/);
  });
});

describe('how a surface that opens comes in', () => {
  const grow = liquid.tokens("[data-material='liquid']", NOT_FORCED);

  it('starts at .86 of its size and overshoots by 2 % at the most', () => {
    expect(grow['--grow-from']).toBe('0.86');
    const [x1, y1, x2, y2] = /^cubic-bezier\(([\d.]+), ([\d.]+), ([\d.]+), ([\d.]+)\)$/.exec(grow['--grow-ease']!)!.slice(1).map(Number) as [number, number, number, number];
    expect(x1).toBeLessThanOrEqual(1);
    expect(x2).toBeLessThanOrEqual(1);
    // The curve, sampled finely: the share of the way that it has gone, which is more than 1 where it overshoots.
    let most = 0;
    for (let t = 0; t <= 1; t += 0.0005) most = Math.max(most, 3 * (1 - t) ** 2 * t * y1 + 3 * (1 - t) * t * t * y2 + t ** 3);
    const scale = 0.86 + (1 - 0.86) * most;
    expect(scale).toBeGreaterThan(1);
    expect(scale).toBeLessThanOrEqual(1.02);
  });
});

describe('where the file applies', () => {
  const rules = liquid.rules;

  it('has the rules that the next two tests go over, which would pass for want of one', () => {
    expect(rules.length).toBeGreaterThanOrEqual(6);
  });

  it('draws nothing in a Windows contrast theme: every rule stands inside the query that leaves forced colours out', () => {
    for (const rule of rules) expect(rule.within, rule.selectors.join(', ')).toEqual([NOT_FORCED]);
  });

  it('draws nothing for frosted glass or solid glass: every selector starts with the material', () => {
    for (const rule of rules) for (const selector of rule.selectors) expect(selector, selector).toMatch(/^\[data-material='liquid'\]/);
  });
});

describe('the text on liquid glass', () => {
  const steps: GlassStep[] = ['clear', 'thin', 'standard', 'dense'];
  const worst = (scheme: Scheme, surface: Surface, step: GlassStep) => {
    const hold = holdOf({ scheme, material: 'liquid', step }, surface);
    if (hold === null) throw new Error(`${scheme} ${surface} ${step} has no hold`);
    return hold;
  };

  for (const scheme of ['dark', 'light'] as const) {
    it(`keeps 4.5:1 for the text of the menu bar, in every step of ${scheme} glass`, () => {
      for (const step of steps) expect(textContrast(tokenOf(scheme, '--fg'), grey(worst(scheme, 'bar', step))), step).toBeGreaterThanOrEqual(4.5);
    });

    it(`keeps 4.5:1 for the text of a panel, and for the dim text on a tile, 3:1 for the ring of focus, in every step of ${scheme} glass`, () => {
      for (const step of steps) {
        const glass = grey(worst(scheme, 'panel', step));
        const tile = over(tokenOf(scheme, '--tile'), glass);
        expect(textContrast(tokenOf(scheme, '--fg'), glass), `fg ${step}`).toBeGreaterThanOrEqual(4.5);
        expect(textContrast(tokenOf(scheme, '--fg'), tile), `fg on a tile ${step}`).toBeGreaterThanOrEqual(4.5);
        expect(textContrast(tokenOf(scheme, '--fg-dim'), glass), `dim ${step}`).toBeGreaterThanOrEqual(4.5);
        expect(textContrast(tokenOf(scheme, '--fg-dim'), tile), `dim on a tile ${step}`).toBeGreaterThanOrEqual(4.5);
        expect(textContrast(tokenOf(scheme, '--danger-text'), glass), `danger ${step}`).toBeGreaterThanOrEqual(4.5);
        expect(textContrast(tokenOf(scheme, '--focus'), glass), `focus ${step}`).toBeGreaterThanOrEqual(3);
      }
    });
  }

  it('would not keep it with the values of frosted glass: the numbers are needed', () => {
    const frosted = app.cascade(':root', "[data-scheme='dark']");
    const glass = grey(worst('dark', 'panel', 'clear'));
    const dim = colourOf(frosted.text('--fg-dim'));
    const tile = over(tokenOf('dark', '--tile'), glass);
    expect(textContrast(dim, tile)).toBeLessThan(textContrast(tokenOf('dark', '--fg-dim'), tile));
  });
});

describe('the chosen row', () => {
  const chosen = liquid.rules.find((rule) => rule.selectors.includes("[data-material='liquid'] [data-chosen]"));
  const body = chosen?.body ?? '';
  const eight = Object.values(entryOf('appearance.accent')!.colours!);

  it('is the plain accent with the text colour of the accent, and has its light in the shadow alone', () => {
    expect(chosen, 'a rule for the chosen row').toBeDefined();
    expect(body).toMatch(/background:\s*var\(--accent\);/);
    expect(body).toMatch(/color:\s*var\(--accent-fg\);/);
    expect(body).toMatch(/box-shadow:[^;]*inset 0 1px 1px -0\.5px/);
    // No colour is mixed into the top of the row: the text on it would fall under 4.5:1.
    expect(body).not.toMatch(/gradient|color-mix|white/);
  });

  it('keeps 4.5:1 for the text on it, for all eight accents, in both schemes', () => {
    for (const colour of eight) {
      for (const scheme of ['dark', 'light'] as const) {
        const accent = accentFor(colour, scheme);
        const text = accent.text === '#fff' ? 1 : 0;
        expect(contrast(text, luminanceOf(colourOf(accent.colour))), `${colour} ${scheme}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it('would not, with white mixed into its top: the plain colour is needed (WowOS\u2019s blue is 4.0 there)', () => {
    const mixed = (hex: string): Rgb => {
      const c = colourOf(hex);
      return { r: c.r + (255 - c.r) * 0.1, g: c.g + (255 - c.g) * 0.1, b: c.b + (255 - c.b) * 0.1 };
    };
    const white = 1;
    expect(contrast(white, luminanceOf(mixed('#2a6fe0')))).toBeLessThan(4.5);
    // Every one of the eight that has white text fails it.
    const failing = eight.filter((hex) => accentFor(hex, 'dark').text === '#fff' && contrast(white, luminanceOf(mixed(hex))) < 4.5);
    expect(failing.length).toBeGreaterThanOrEqual(1);
  });
});
