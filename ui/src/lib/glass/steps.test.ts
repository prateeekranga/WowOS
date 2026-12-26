import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { parseColour } from '../contrast';
import type { GlassStep, Material, Pane, Scheme } from '../types';
import { drawsLiquid, holdOf, paneOf, paneStyle, paneStyleText, tintCss, tintOf, type Surface } from './steps';

const css = readFileSync(fileURLToPath(new URL('../../app.css', import.meta.url)), 'utf8').replace(/\/\*[\s\S]*?\*\//g, '');

/** The custom properties of the top-level rule whose selector is exactly `selector`. */
function block(selector: string): Record<string, string> {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const m = new RegExp(`^${escaped}\\s*\\{([^}]*)\\}`, 'm').exec(css);
  if (!m) throw new Error(`app.css has no rule for ${selector}`);
  const tokens: Record<string, string> = {};
  for (const d of m[1]!.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) tokens[d[1]!] = d[2]!.trim();
  return tokens;
}

const schemes: Scheme[] = ['dark', 'light'];
const materials: Material[] = ['frosted', 'liquid'];
const surfaces: Surface[] = ['bar', 'shelf', 'panel'];
const steps: GlassStep[] = ['clear', 'thin', 'standard', 'dense'];
const pane = (scheme: Scheme, material: Material, step: GlassStep): Pane => ({ scheme, material, step });

describe('the tints of frosted standard glass', () => {
  // The values in app.css are the ones that count until the first message is there; once it is, the table does. So they must be the same.
  for (const scheme of schemes) {
    it(`are the three tints of app.css in the ${scheme} scheme, to the number`, () => {
      const tokens = block(`[data-scheme='${scheme}']`);
      const style = paneStyle(pane(scheme, 'frosted', 'standard'));
      for (const name of ['--bar-tint', '--glass-tint', '--panel-tint']) {
        const written = parseColour(tokens[name]!);
        const made = parseColour(style[name]!);
        expect(written, `${name} in app.css`).not.toBeNull();
        expect(made, `${name} from the table`).toEqual(written);
      }
    });
  }

  it('are never held, so that today\'s glass stays what it is', () => {
    for (const scheme of schemes) for (const surface of surfaces) expect(holdOf(pane(scheme, 'frosted', 'standard'), surface)).toBeNull();
  });
});

describe('tintOf and holdOf', () => {
  it('know every step of both kinds of glass on every surface', () => {
    for (const material of materials)
      for (const scheme of schemes)
        for (const surface of surfaces)
          for (const step of steps) {
            const tint = tintOf(pane(scheme, material, step), surface);
            expect(tint, `${material} ${scheme} ${surface} ${step}`).not.toBeNull();
            expect(tint!.alpha).toBeGreaterThan(0);
            expect(tint!.alpha).toBeLessThan(1);
            const hold = holdOf(pane(scheme, material, step), surface);
            if (hold !== null) expect(hold).toBeGreaterThan(0);
            if (hold !== null) expect(hold).toBeLessThan(255);
          }
  });

  it('make the tint stronger with every step', () => {
    for (const material of materials)
      for (const scheme of schemes)
        for (const surface of surfaces) {
          const alphas = steps.map((step) => tintOf(pane(scheme, material, step), surface)!.alpha);
          expect(alphas, `${material} ${scheme} ${surface}`).toEqual([...alphas].sort((a, b) => a - b));
          expect(new Set(alphas).size).toBe(alphas.length);
        }
  });

  it('give solid glass no tint and no hold: the surface draws its solid colour', () => {
    for (const material of materials)
      for (const scheme of schemes)
        for (const surface of surfaces) {
          expect(tintOf(pane(scheme, material, 'solid'), surface)).toBeNull();
          expect(holdOf(pane(scheme, material, 'solid'), surface)).toBeNull();
        }
    expect(paneStyle(pane('dark', 'liquid', 'solid'))).toEqual({});
    expect(paneStyleText(pane('light', 'frosted', 'solid'))).toBe('');
  });

  it('answer a pane it does not know with nothing, and do not throw', () => {
    const bad = { scheme: 'blue', material: 'wet', step: 'huge' } as unknown as Pane;
    expect(tintOf(bad, 'bar')).toBeNull();
    expect(holdOf(bad, 'panel')).toBeNull();
    expect(paneStyle(bad)).toEqual({});
    expect(tintOf(pane('dark', 'liquid', 'clear'), 'menu' as Surface)).toBeNull();
  });

  it('make liquid glass no denser than frosted glass of the same step', () => {
    for (const scheme of schemes)
      for (const surface of surfaces)
        for (const step of steps) {
          const liquid = tintOf(pane(scheme, 'liquid', step), surface)!.alpha;
          const frosted = tintOf(pane(scheme, 'frosted', step), surface)!.alpha;
          expect(liquid, `${scheme} ${surface} ${step}`).toBeLessThanOrEqual(frosted);
        }
  });

  it('hold the clearest liquid glass at the greys of the plan', () => {
    expect(holdOf(pane('dark', 'liquid', 'clear'), 'bar')).toBe(108);
    expect(holdOf(pane('dark', 'liquid', 'standard'), 'shelf')).toBe(142);
    expect(holdOf(pane('light', 'liquid', 'dense'), 'panel')).toBe(200);
    expect(tintOf(pane('light', 'liquid', 'clear'), 'panel')).toEqual({ rgb: [248, 249, 252], alpha: 0.24 });
  });
});

describe('paneStyle', () => {
  it('names the three tokens and writes them as app.css does', () => {
    expect(paneStyle(pane('dark', 'frosted', 'standard'))).toEqual({
      '--bar-tint': 'rgb(24 27 34 / 0.64)',
      '--glass-tint': 'rgb(24 27 34 / 0.44)',
      '--panel-tint': 'rgb(34 37 45 / 0.84)',
    });
    expect(paneStyleText(pane('light', 'frosted', 'standard'))).toBe(
      '--bar-tint:rgb(250 251 253 / 0.5);--glass-tint:rgb(250 251 253 / 0.5);--panel-tint:rgb(248 249 252 / 0.76)',
    );
  });

  it('carries the tint of the step that was asked for', () => {
    expect(paneStyle(pane('dark', 'liquid', 'clear'))['--panel-tint']).toBe(tintCss({ rgb: [34, 37, 45], alpha: 0.2 }));
    expect(paneStyle(pane('light', 'liquid', 'dense'))['--bar-tint']).toBe('rgb(250 251 253 / 0.5)');
  });
});

describe('paneOf and drawsLiquid', () => {
  it('take the three fields of a message that carries the pane flat, and nothing else of it', () => {
    const message = { token: 7, scheme: 'light', material: 'liquid', step: 'thin', side: 'below' } as const;
    expect(paneOf(message)).toEqual({ scheme: 'light', material: 'liquid', step: 'thin' });
  });

  it('draw liquid glass for liquid with a picture, at every step but solid, and nothing else', () => {
    const picture = 'data:image/png;base64,AAAA';
    for (const scheme of schemes) {
      for (const step of steps) {
        expect(drawsLiquid(pane(scheme, 'liquid', step), picture), `liquid ${step}`).toBe(true);
        expect(drawsLiquid(pane(scheme, 'frosted', step), picture), `frosted ${step}`).toBe(false);
        expect(drawsLiquid(pane(scheme, 'liquid', step), null), `no picture ${step}`).toBe(false);
      }
      expect(drawsLiquid(pane(scheme, 'liquid', 'solid'), picture)).toBe(false);
    }
  });
});
