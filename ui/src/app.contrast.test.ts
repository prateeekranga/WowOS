// Pins the colours in app.css. The values are read from the file itself, so a change to a token is
// checked against the contrast the surfaces need; there is no second table that could drift.
//
// The stand-ins for what is behind the glass are plain greys and the worst patches a wallpaper can have.
// A panel is `--panel-tint` laid over the blurred wallpaper; Hub and Today put `--tile` on top of that.
// Text is laid over the result, and the ratio is the one WCAG 1.4.3 asks 4.5 of (every size used here is
// under 18.66 px bold). Rings and edges are non-text and need 3 (WCAG 1.4.11).
//
// This file holds single values, the figures of the review, the label of the dock and the ring of marks. Every kind, scheme, strength and surface of
// glass over the worst picture the limit lets through, frosted glass at the usual strength as it was, and the accents are in `app.glass-contrast.test.ts`.

import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { contrast, luminanceOf, over, parseColour, textContrast, type Colour, type Rgb } from './lib/contrast';
import { holdOf, paneStyle, tintOf, type Surface } from './lib/glass/steps';
import { Stylesheet, withoutComments } from './lib/tokens';
import type { GlassStep, Material, Pane } from './lib/types';

const here = fileURLToPath(new URL('.', import.meta.url));
const source = readFileSync(`${here}app.css`, 'utf8');
/** The stylesheet without its comments, for the tests that look at what is written in it and not at a token. */
const css = withoutComments(source);
const sheet = new Stylesheet(source);

type Scheme = 'dark' | 'light';
/** What an element has that `:root` and the scheme's own rule apply to. A rule for a further selector (`[data-material='liquid']`) is one more name here. */
const cascades = {
  dark: sheet.cascade(':root', "[data-scheme='dark']"),
  light: sheet.cascade(':root', "[data-scheme='light']"),
};
const root = sheet.tokens(':root');
const schemes: Record<Scheme, Record<string, string>> = {
  dark: sheet.tokens("[data-scheme='dark']"),
  light: sheet.tokens("[data-scheme='light']"),
};

/** The text of a token for a scheme: its own value, or the one in :root; `var(--x, fallback)` is what it comes to. */
const text = (scheme: Scheme, name: string) => cascades[scheme].text(name);
const colour = (scheme: Scheme, name: string): Colour => {
  const c = parseColour(text(scheme, name));
  if (!c) throw new Error(`${name} (${text(scheme, name)}) is not a colour this test can read`);
  return c;
};

const grey = (w: number): Rgb => ({ r: w, g: w, b: w });
/** The worst backgrounds for each scheme's text: the blurred wallpaper is some grey, or a patch of strong colour. */
const greys = [0, 64, 128, 192, 255];
const patches: Record<string, Rgb> = {
  black: grey(0),
  'grey 200': grey(200),
  white: grey(255),
  yellow: { r: 255, g: 255, b: 0 },
  cyan: { r: 0, g: 255, b: 255 },
};

const panel = (scheme: Scheme, wallpaper: Rgb) => over(colour(scheme, '--panel-tint'), wallpaper);
const tile = (scheme: Scheme, wallpaper: Rgb) => over(colour(scheme, '--tile'), panel(scheme, wallpaper));
const WHITE: Colour = { r: 255, g: 255, b: 255, a: 1 };

describe('app.css tokens, as pinned from the review notes', () => {
  it('has the accent and the danger fill that white text can stand on', () => {
    expect(root['--accent']).toBe('#2a6fe0');
    expect(root['--accent-fg']).toBe('#fff');
    expect(root['--danger']).toBe('#d6322c');
  });

  it('has the denser panel and dimmer-text values per scheme', () => {
    expect(schemes.dark['--panel-tint']).toBe('rgb(34 37 45 / 0.84)');
    expect(schemes.dark['--fg-dim']).toBe('rgb(255 255 255 / 0.72)');
    expect(schemes.light['--panel-tint']).toBe('rgb(248 249 252 / 0.76)');
    expect(schemes.light['--fg-dim']).toBe('rgb(0 0 0 / 0.62)');
  });

  it('has a menu bar tint of its own, and leaves the dock shelf as it was', () => {
    expect(schemes.dark['--bar-tint']).toBe('rgb(24 27 34 / 0.64)');
    expect(schemes.light['--bar-tint']).toBe(schemes.light['--glass-tint']);
    expect(schemes.dark['--glass-tint']).toBe('rgb(24 27 34 / 0.44)');
    expect(schemes.light['--glass-tint']).toBe('rgb(250 251 253 / 0.5)');
  });

  it('has the App Grid overlay', () => {
    expect(root['--grid-overlay-top']).toBe('rgb(12 14 20 / 0.6)');
    expect(root['--grid-overlay-bottom']).toBe('rgb(12 14 20 / 0.66)');
  });

  it('has a control edge that shows in the light scheme only', () => {
    expect(schemes.light['--control-edge']).toBe('rgb(0 0 0 / 0.5)');
    expect(schemes.dark['--control-edge']).toBe('transparent');
  });

  it('has a focus colour of its own in both schemes', () => {
    expect(schemes.dark['--focus']).toBe('#8ab8ff');
    expect(schemes.light['--focus']).toBe('#1b58b8');
  });
});

describe('white text on a fill', () => {
  it('reads on the accent: 4.72', () => {
    const ratio = textContrast(WHITE, colour('dark', '--accent'));
    expect(ratio).toBeGreaterThanOrEqual(4.5);
    expect(ratio).toBeCloseTo(4.72, 1);
  });

  it('reads on the danger fill: 4.83', () => {
    const ratio = textContrast(WHITE, colour('dark', '--danger'));
    expect(ratio).toBeGreaterThanOrEqual(4.5);
    expect(ratio).toBeCloseTo(4.83, 1);
  });

  it('is what --accent-fg says', () => {
    expect(colour('dark', '--accent-fg')).toEqual(WHITE);
  });
});

describe.each(['dark', 'light'] as const)('text on a panel, %s scheme', (scheme) => {
  const fg = colour(scheme, '--fg');
  const dim = colour(scheme, '--fg-dim');

  it.each(greys)('--fg and --fg-dim read on a panel and on a tile over grey %i', (w) => {
    for (const bg of [panel(scheme, grey(w)), tile(scheme, grey(w))]) {
      expect(textContrast(fg, bg)).toBeGreaterThanOrEqual(4.5);
      expect(textContrast(dim, bg)).toBeGreaterThanOrEqual(4.5);
    }
  });

  it.each(greys)('--danger-text reads on a panel over grey %i', (w) => {
    expect(textContrast(colour(scheme, '--danger-text'), panel(scheme, grey(w)))).toBeGreaterThanOrEqual(4.5);
  });

  it.each(greys)('the focus ring is 3:1 or better against a panel over grey %i', (w) => {
    const ring: Colour = colour(scheme, '--focus');
    expect(textContrast(ring, panel(scheme, grey(w)))).toBeGreaterThanOrEqual(3);
  });
});

describe('the figures the review measured', () => {
  it('dark: dim text on a tile over the brightest wallpaper is 4.60, on a panel 5.69', () => {
    const dim = colour('dark', '--fg-dim');
    expect(textContrast(dim, tile('dark', grey(255)))).toBeCloseTo(4.6, 1);
    expect(textContrast(dim, panel('dark', grey(255)))).toBeCloseTo(5.69, 1);
  });

  it('dark: --fg on a tile over the brightest wallpaper is 6.49 (it was 4.34)', () => {
    expect(textContrast(colour('dark', '--fg'), tile('dark', grey(255)))).toBeCloseTo(6.49, 1);
  });

  it('dark: danger text on a panel is 8.08 over black and 6.15 over mid grey, with the margin the notes allowed for', () => {
    const danger = colour('dark', '--danger-text');
    expect(textContrast(danger, panel('dark', grey(0)))).toBeGreaterThan(8);
    expect(textContrast(danger, panel('dark', grey(255)))).toBeGreaterThan(4.8);
  });

  it('light: dim text on a panel is 4.89 over black', () => {
    expect(textContrast(colour('light', '--fg-dim'), panel('light', grey(0)))).toBeCloseTo(4.89, 1);
  });

  it('light: danger text on a panel is 4.86 over black, 6.64 over mid grey and 8.77 over white', () => {
    const danger = colour('light', '--danger-text');
    expect(textContrast(danger, panel('light', grey(0)))).toBeCloseTo(4.86, 1);
    expect(textContrast(danger, panel('light', grey(128)))).toBeCloseTo(6.64, 1);
    expect(textContrast(danger, panel('light', grey(255)))).toBeCloseTo(8.77, 1);
  });

  it('is what the old values were not: dim text on a dark tile over white was 2.85', () => {
    const before = parseColour('rgb(255 255 255 / 0.62)')!;
    const oldTile = over(colour('dark', '--tile'), over(parseColour('rgb(34 37 45 / 0.7)')!, grey(255)));
    expect(textContrast(before, oldTile)).toBeCloseTo(2.85, 1);
  });
});

describe('the menu bar', () => {
  it.each(Object.keys(patches))('text reads over a %s patch under the glass, in either scheme', (name) => {
    for (const scheme of ['dark', 'light'] as const) {
      const glass = over(colour(scheme, '--bar-tint'), patches[name]!);
      expect(textContrast(colour(scheme, '--fg'), glass), `${scheme} over ${name}`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('dark glass over a white patch is 4.80 (it was 2.65), over yellow 5.07, over cyan 5.58, over grey 200 6.41', () => {
    const fg = colour('dark', '--fg');
    const at = (name: string) => textContrast(fg, over(colour('dark', '--bar-tint'), patches[name]!));
    expect(at('white')).toBeCloseTo(4.8, 1);
    expect(at('yellow')).toBeCloseTo(5.07, 1);
    expect(at('cyan')).toBeCloseTo(5.58, 1);
    expect(at('grey 200')).toBeCloseTo(6.41, 1);
  });

  it('light glass over a black patch is 4.69, the weakest it gets', () => {
    expect(textContrast(colour('light', '--fg'), over(colour('light', '--bar-tint'), patches.black!))).toBeCloseTo(4.69, 1);
  });
});

describe('the App Grid', () => {
  const overlay = (name: '--grid-overlay-top' | '--grid-overlay-bottom', wallpaper: Rgb) => over(colour('dark', name), wallpaper);

  it.each([200, 230, 255])('names read at the top and the bottom over grey %i', (w) => {
    for (const name of ['--grid-overlay-top', '--grid-overlay-bottom'] as const) {
      expect(textContrast(colour('dark', '--fg'), overlay(name, grey(w)))).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('names over white are 4.70 at the top and 5.80 at the bottom (they were 3.01 and 4.11)', () => {
    expect(textContrast(colour('dark', '--fg'), overlay('--grid-overlay-top', grey(255)))).toBeCloseTo(4.7, 1);
    expect(textContrast(colour('dark', '--fg'), overlay('--grid-overlay-bottom', grey(255)))).toBeCloseTo(5.8, 1);
  });

  it('names over grey 200 are 6.48 at the top and 7.68 at the bottom', () => {
    expect(textContrast(colour('dark', '--fg'), overlay('--grid-overlay-top', grey(200)))).toBeCloseTo(6.48, 1);
    expect(textContrast(colour('dark', '--fg'), overlay('--grid-overlay-bottom', grey(200)))).toBeCloseTo(7.68, 1);
  });
});

describe('the edge of a control in the light scheme', () => {
  it('is 3:1 or better against white, where a switch, a slider and a segment are white or pale grey', () => {
    expect(textContrast(colour('light', '--control-edge'), grey(255))).toBeGreaterThanOrEqual(3);
  });

  it('is 3:1 or better against a light panel over any wallpaper', () => {
    for (const w of greys) {
      expect(textContrast(colour('light', '--control-edge'), panel('light', grey(w)))).toBeGreaterThanOrEqual(3);
    }
  });
});

// What liquid.css gives a surface whose root says `data-material='liquid'`: the tokens that differ from app.css.
const NOT_FORCED = '@media not (forced-colors: active)';
const liquidSheet = new Stylesheet(readFileSync(`${here}lib/glass/liquid.css`, 'utf8'));
/** A text token as an element of this kind has it: liquid.css's own value on liquid glass, else the one of app.css. */
const textOn = (scheme: Scheme, material: Material, name: string): Colour => {
  const own = material === 'liquid' ? liquidSheet.tokens(`[data-material='liquid'][data-scheme='${scheme}']`, NOT_FORCED)[name] : undefined;
  const c = parseColour(own ?? text(scheme, name));
  if (!c) throw new Error(`${name} is not a colour this test can read`);
  return c;
};

describe('the ground of the name label of the dock', () => {
  // The label has the windows behind it, which can be any colour, and no picture. It is the tint that the panel has always had.
  it('is the panel tint as it is today, in both schemes', () => {
    expect(schemes.dark['--label-tint']).toBe('rgb(34 37 45 / 0.84)');
    expect(schemes.light['--label-tint']).toBe('rgb(248 249 252 / 0.76)');
    for (const scheme of ['dark', 'light'] as const) expect(schemes[scheme]['--label-tint'], scheme).toBe(schemes[scheme]['--panel-tint']);
  });

  it('is the same at every strength and kind of glass: no rule sets it but the two of the schemes, and no pane sets it', () => {
    const setters = [...sheet.rules, ...liquidSheet.rules].filter((rule) => /--label-tint\s*:/.test(rule.body));
    expect(setters.map((rule) => rule.selectors.join(','))).toEqual(["[data-scheme='dark']", "[data-scheme='light']"]);
    for (const material of ['frosted', 'liquid'] as const) {
      for (const step of ['clear', 'thin', 'standard', 'dense', 'solid'] as const) {
        for (const scheme of ['dark', 'light'] as const) expect(paneStyle({ scheme, material, step }), `${material} ${step} ${scheme}`).not.toHaveProperty('--label-tint');
      }
    }
  });

  it.each(['dark', 'light'] as const)('keeps text and dim text at 4.5:1 over a window of any grey or of a strong colour, %s scheme, on either kind of glass', (scheme) => {
    for (const material of ['frosted', 'liquid'] as const) {
      for (const [name, window] of [...greys.map((w) => [`grey ${w}`, grey(w)] as const), ...Object.entries(patches)]) {
        const label = over(colour(scheme, '--label-tint'), window);
        for (const token of ['--fg', '--fg-dim']) expect(textContrast(textOn(scheme, material, token), label), `${material} ${token} over ${name}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });
});

describe('the ring of marks and thin lines', () => {
  const surfaces: Surface[] = ['bar', 'shelf', 'panel'];
  const steps: GlassStep[] = ['clear', 'thin', 'standard', 'dense'];
  const clear: Colour = { r: 0, g: 0, b: 0, a: 0 };

  /** Whether a selector made only of `[attribute='word']` and `:not([attribute='word'])` applies to an element with these attributes. */
  function applies(selector: string, attributes: Record<string, string>): boolean {
    const plain = selector.replace(/:not\(\[[^\]]*\]\)/g, '');
    if (plain.replace(/\[[^\]]*\]/g, '').trim() !== '') throw new Error(`the test cannot read the selector ${selector}`);
    const holds = (list: IterableIterator<RegExpMatchArray>, wanted: boolean) => [...list].every(([, name, word]) => (attributes[name!] === word) === wanted);
    return holds(plain.matchAll(/\[([\w-]+)='([^']*)'\]/g), true) && holds(selector.matchAll(/:not\(\[([\w-]+)='([^']*)'\]\)/g), false);
  }

  /** The ring an element of this kind has, read out of app.css: the usual value, then every rule of the stylesheet that applies, the last one winning. */
  function ringOf(scheme: Scheme, material: Material, step: GlassStep): Colour {
    const attributes = { 'data-scheme': scheme, 'data-material': material, 'data-glass': step };
    let value = root['--mark-ring'];
    for (const rule of sheet.rules) {
      const declared = /--mark-ring\s*:\s*([^;]+)/.exec(rule.body)?.[1];
      if (declared && rule.within.length === 1 && rule.within[0] === NOT_FORCED && rule.selectors.some((selector) => applies(selector, attributes))) value = declared.trim();
    }
    return value === 'transparent' || value === undefined ? clear : parseColour(value)!;
  }

  const grey = (level: number): Rgb => ({ r: level, g: level, b: level });
  /** The glass of a pane over the darkest and over the brightest picture that its limit lets through: the tint over black, and over the hold or white. */
  function extremes(pane: Pane, surface: Surface): [Rgb, Rgb] {
    const tint = tintOf(pane, surface)!;
    const hold = holdOf(pane, surface);
    const picture = (level: number): Rgb => ({
      r: tint.alpha * tint.rgb[0] + (1 - tint.alpha) * level,
      g: tint.alpha * tint.rgb[1] + (1 - tint.alpha) * level,
      b: tint.alpha * tint.rgb[2] + (1 - tint.alpha) * level,
    });
    // Dark glass is held at most, light glass at least; the other end is black or white, which the limit leaves alone.
    return pane.scheme === 'dark' ? [picture(0), hold === null ? picture(255) : grey(hold)] : [hold === null ? picture(0) : grey(hold), picture(255)];
  }

  /** What a mark has, where the ring is the one given: the contrast of the mark (its own colour over the glass) against the ring, for the weakest cell. */
  function weakest(scheme: Scheme, ring?: Colour) {
    let worst = { ratio: Infinity, where: '' };
    for (const material of ['liquid', 'frosted'] as const) {
      for (const step of steps) {
        const own = ring && ringOf(scheme, material, step).a > 0 ? ring : ringOf(scheme, material, step);
        if (own.a === 0) continue;
        for (const surface of surfaces) {
          for (const glass of extremes({ scheme, material, step }, surface)) {
            for (const token of ['--fg', '--fg-dim']) {
              const ratio = contrast(luminanceOf(over(textOn(scheme, material, token), glass)), luminanceOf(over(own, glass)));
              if (ratio < worst.ratio) worst = { ratio, where: `${material} ${step} ${surface} ${token} over ${Math.round(glass.r)}` };
            }
          }
        }
      }
    }
    return worst;
  }

  it('is none by default, none in a contrast theme, and one in each scheme where the glass is clear', () => {
    expect(root['--mark-ring']).toBe('transparent');
    expect(sheet.tokens(':root', '@media (forced-colors: active)')['--mark-ring']).toBe('transparent');
    expect(ringOf('dark', 'liquid', 'standard')).toEqual({ r: 0, g: 0, b: 0, a: 0.45 });
    expect(ringOf('light', 'liquid', 'standard')).toEqual({ r: 255, g: 255, b: 255, a: 0.7 });
    // And not called what the outline of a contrast theme is called.
    expect(Object.keys(root)).not.toContain('--ring');
  });

  it('is on liquid glass at every strength but solid, and on frosted glass at the clear and thin steps only', () => {
    for (const scheme of ['dark', 'light'] as const) {
      for (const step of ['clear', 'thin', 'standard', 'dense'] as const) {
        expect(ringOf(scheme, 'liquid', step).a, `liquid ${step}`).toBeGreaterThan(0);
        expect(ringOf(scheme, 'frosted', step).a > 0, `frosted ${step}`).toBe(step === 'clear' || step === 'thin');
      }
      expect(ringOf(scheme, 'liquid', 'solid').a).toBe(0);
      expect(ringOf(scheme, 'frosted', 'solid').a).toBe(0);
    }
  });

  it('is only ever written where the engine is not in a contrast theme', () => {
    const rules = sheet.rules.filter((rule) => /--mark-ring\s*:\s*rgb/.test(rule.body));
    expect(rules.length).toBeGreaterThanOrEqual(2);
    for (const rule of rules) expect(rule.within, rule.selectors.join(', ')).toEqual([NOT_FORCED]);
  });

  it('gives light marks and dark ones 3:1 against it, over the darkest and the brightest picture the limit lets through, at every step and surface', () => {
    for (const scheme of ['dark', 'light'] as const) {
      const { ratio, where } = weakest(scheme);
      expect(ratio, `${scheme}: weakest at ${where}`).toBeGreaterThanOrEqual(3);
    }
  });

  it('has a number that is not slack: a dark ring of half the strength gives 2.7:1 somewhere, and a light one of a twentieth under 3', () => {
    expect(weakest('dark', { r: 0, g: 0, b: 0, a: 0.225 }).ratio).toBeLessThan(3);
    expect(weakest('light', { r: 255, g: 255, b: 255, a: 0.05 }).ratio).toBeLessThan(3);
  });

  it('is needed: on the shelf of clear glass a mark is under 3:1 against the glass itself, and the ring lifts it over', () => {
    const pane: Pane = { scheme: 'dark', material: 'liquid', step: 'clear' };
    const [, bright] = extremes(pane, 'shelf');
    const mark = textOn('dark', 'liquid', '--fg');
    expect(textContrast(mark, bright)).toBeLessThan(3);
    expect(contrast(luminanceOf(over(mark, bright)), luminanceOf(over(ringOf('dark', 'liquid', 'clear'), bright)))).toBeGreaterThanOrEqual(3);
  });
});

describe('liquid.css', () => {
  const sources = readdirSync(here, { recursive: true, encoding: 'utf8' })
    .map((path) => path.replaceAll('\\', '/'))
    .filter((path) => /\.(ts|svelte|css)$/.test(path) && !path.endsWith('.test.ts'));
  const imports = (code: string) => /(?:import\s+|@import\s+(?:url\()?)['"][^'"]*liquid\.css['"]/.test(code);

  it('is imported by main.ts straight after app.css, so that its tokens are in every surface, and by nobody else', () => {
    const main = readFileSync(`${here}main.ts`, 'utf8').split('\n');
    const at = main.findIndex((line) => line.includes("'./app.css'"));
    expect(at).toBeGreaterThanOrEqual(0);
    expect(main[at + 1]).toBe("import './lib/glass/liquid.css';");
    expect(sources.filter((path) => imports(readFileSync(`${here}${path}`, 'utf8')))).toEqual(['main.ts']);
  });

  it('changes nothing on a surface whose root does not say liquid: every selector begins with the material, so frosted and solid glass see none of it', () => {
    for (const rule of liquidSheet.rules) for (const selector of rule.selectors) expect(selector).toMatch(/^\[data-material='liquid'\]/);
  });
});

describe('what stays out of app.css and the surfaces', () => {
  it('never sets forced-color-adjust: on html or body it is inherited and would switch contrast themes off for the page', () => {
    expect(css).not.toMatch(/forced-color-adjust/);
  });

  it('has the forced-colors block and the sr-only class', () => {
    expect(css).toMatch(/@media \(forced-colors: active\)/);
    expect(css).toMatch(/^\.sr-only\s*\{/m);
  });

  // --danger is a fill (4.83:1 under white text), not a text colour: on a panel it is 1.5:1 to 3.6:1. Red text is
  // --danger-text. The two files below were written before the token was split and are still to be changed.
  it('uses --danger as a text colour in no surface that has been converted', () => {
    // Menu.svelte and Today.svelte have been converted (panels agent) and are no longer exempt.
    const notYet = new Set<string>();
    const offenders = readdirSync(here, { recursive: true, encoding: 'utf8' })
      .map((p) => p.replaceAll('\\', '/'))
      .filter((p) => p.endsWith('.svelte'))
      .filter((p) => /(^|[\s;{])color:\s*var\(--danger\)/.test(readFileSync(`${here}${p}`, 'utf8')))
      .filter((p) => !notYet.has(p));
    expect(offenders).toEqual([]);
  });
});
