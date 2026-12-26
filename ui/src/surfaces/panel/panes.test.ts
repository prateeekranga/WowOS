// What every surface that opens promises about its glass (Panel, Menu, Newest, the window previews, Quick Preview, Search), pinned by reading its source: there is
// no DOM in these tests. The pictures that show how it looks are in the report of the builder; what is held here is what a picture cannot show: which pane the
// glass is drawn for, that it waits for its lens for no longer than 100 ms, that frosted glass opens as it did, and how long liquid glass takes to come in.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const surface = (path: string) => readFileSync(fileURLToPath(new URL(`../${path}`, import.meta.url)), 'utf8').replace(/\r/g, '');
const glass = (name: string) => readFileSync(fileURLToPath(new URL(`../../lib/glass/${name}`, import.meta.url)), 'utf8').replace(/\r/g, '');
const SHEETS = {
  Panel: surface('panel/Panel.svelte'),
  Previews: surface('previews/Previews.svelte'),
  Quick: surface('quick/Quick.svelte'),
  Search: surface('search/Search.svelte'),
};
const [menu, newest] = [surface('panel/Menu.svelte'), surface('panel/Newest.svelte')];
const liquidCss = glass('liquid.css');
const everything = { ...SHEETS, Menu: menu, Newest: newest };

describe('the glass of every surface that opens', () => {
  it('is the pane of the message that opened it, on the box, with its tints: what stands inside reads from there whether the glass is liquid', () => {
    for (const [name, source] of Object.entries(SHEETS)) {
      expect(source, name).toMatch(/data-scheme=\{pane\.scheme\}/);
      expect(source, name).toMatch(/data-material=\{pane\.material\}/);
      expect(source, name).toMatch(/data-glass=\{pane\.step\}/);
      expect(source, name).toMatch(/style=\{paneStyleText\(pane\)\}/);
      expect(source, name).toMatch(/<Liquid\s+\{pane\}/);
    }
  });

  it('takes its pane from the message, and never from the theme or from a setting that changes while it is open', () => {
    expect(SHEETS.Panel).toMatch(/const pane = \$derived\(current && paneOf\(current\)\)/);
    expect(SHEETS.Previews).toMatch(/const pane = \$derived\(current && paneOf\(current\)\)/);
    expect(SHEETS.Quick).toMatch(/const pane = \$derived\(top && paneOf\(top\.show\)\)/);
    expect(SHEETS.Search).toMatch(/pane = paneOf\(info\);/);
    for (const [name, source] of Object.entries(SHEETS)) {
      // The one reading of the setting is the choice of lenses to make ahead; the glass itself never asks it.
      const reads = [...source.matchAll(/settings\.appearance\.(\w+)/g)].map((found) => found[1]);
      expect(new Set(reads), name).toEqual(source.includes('prewarm(') ? new Set(['material']) : new Set());
      expect(source, name).not.toMatch(/prefers-color-scheme|matchMedia\('\(prefers-color/);
    }
  });

  it('draws liquid glass only with a picture: without one, or solid, the box draws what it always drew', () => {
    for (const [name, source] of Object.entries(SHEETS)) expect(source, name).toMatch(/drawsLiquid\(pane, /);
    for (const [name, source] of Object.entries(SHEETS)) {
      // Everything that is liquid in the box is under `.liquid`, and the picture is not put on the box twice.
      expect(source, name).toMatch(/style:--backdrop=\{(liquid \? undefined :|!liquid &&)/);
    }
  });

  it('is shown with its lens or, after 100 ms, without it, and the bend then does not come in later', () => {
    expect(SHEETS.Panel).toMatch(/if \(liquid\) await sheet\?\.ready\(100\);\s*if \(current\?\.token !== request\.token\) return;\s*visible = true;/);
    expect(SHEETS.Previews).toMatch(/if \(liquid\) await sheet\?\.ready\(100\);\s*if \(current\?\.token !== next\.token\) return;\s*visible = true;/);
    expect(SHEETS.Quick).toMatch(/if \(liquid && !visible\) await sheet\?\.ready\(100\);\s*if \(current\?\.show\.token !== token\) return;\s*visible = true;/);
    expect(SHEETS.Search).toMatch(/async drawn\(\) \{\s*if \(liquid\) await sheet\?\.ready\(100\);\s*\}/);
    const sheet = glass('Liquid.svelte');
    expect(sheet).toMatch(/if \(!there\) givenUp = asked;/);
    expect(sheet).toMatch(/next !== givenUp && bent/);
  });

  it('makes its lenses ahead while it is idle, and only while liquid glass is the choice', () => {
    for (const [name, source] of Object.entries(SHEETS)) {
      expect(source, name).toMatch(/if \([\w.?]*settings\.appearance\.material === 'liquid'\) \{\s*(\/\/[^\n]*\n\s*)*prewarm\(/);
    }
  });

  it('does not import liquid.css: `main.ts` does it once, for every page', () => {
    for (const [name, source] of Object.entries(everything)) expect(source, name).not.toMatch(/import [^\n]*liquid\.css/);
    expect(readFileSync(fileURLToPath(new URL('../../main.ts', import.meta.url)), 'utf8')).toMatch(/import '\.\/lib\/glass\/liquid\.css';/);
  });
});

describe('how a surface comes in on liquid glass', () => {
  const rule = (source: string, selector: string) => {
    const at = source.indexOf(selector);
    return at < 0 ? '' : source.slice(at, source.indexOf('}', at));
  };

  it('is in `@media not (forced-colors: active)` only, so that a contrast theme and frosted glass open as they did', () => {
    for (const [name, source] of Object.entries(SHEETS)) {
      const at = source.indexOf('.box.liquid {');
      expect(at, name).toBeGreaterThan(0);
      const before = source.slice(0, at);
      expect(before.lastIndexOf('@media not (forced-colors: active) {'), name).toBeGreaterThan(before.lastIndexOf('}\n\n'));
      // Nothing of the frosted rules was written over: they still say how they came in (the previews only fade).
      expect(source, name).not.toMatch(/\.box \{[^}]*--grow-from/);
    }
    expect(rule(SHEETS.Panel, '.box {\n    position: absolute;')).toMatch(/transform: scale\(0\.97\)/);
    expect(rule(SHEETS.Search, '.box {')).toMatch(/transform: scale\(0\.98\) translateY\(-4px\)/);
    expect(rule(SHEETS.Quick, '.box {')).toMatch(/transform: scale\(0\.97\)/);
  });

  it('grows from .86 of its size, with at most 2 % over, out of what opened it', () => {
    expect(liquidCss).toMatch(/--grow-from: 0\.86;/);
    const [x1, y1, x2, y2] = /--grow-ease: cubic-bezier\(([\d.,\s-]+)\)/.exec(liquidCss)![1]!.split(',').map(Number) as [number, number, number, number];
    expect([x1, x2].every((x) => x >= 0 && x <= 1)).toBe(true);
    let most = 0;
    for (let t = 0; t <= 1; t += 0.0005) most = Math.max(most, 3 * (1 - t) ** 2 * t * y1 + 3 * (1 - t) * t * t * y2 + t ** 3);
    expect(0.86 + 0.14 * most).toBeLessThanOrEqual(1.02);
    expect(0.86 + 0.14 * most).toBeGreaterThan(1);
    // The Control Hub and the menus leave from the corner or the edge that `side` and `align` give, which the frosted rules already say.
    expect(SHEETS.Panel).toMatch(/transform-origin: var\(--along\) 0;/);
    expect(SHEETS.Panel).toMatch(/\.box\[data-side='above'\] \{\s*transform-origin: var\(--along\) 100%;/);
    expect(SHEETS.Panel).toMatch(/\.box\.liquid \{[^}]*transform: scale\(var\(--grow-from\)\);/);
  });

  it('takes no longer than the frosted entrance that it replaces', () => {
    const times = (text: string) => [...text.matchAll(/(opacity|transform) (\d*\.?\d+)s/g)].map((found) => [found[1], Number(found[2])] as const);
    const longest = (text: string, kind: string) => Math.max(...times(text).filter(([name]) => name === kind).map(([, seconds]) => seconds));
    for (const [name, selectors] of [
      ['Panel', ['.box.visible {', '.box.liquid.visible {']],
      ['Search', ['.box.visible {', '.box.liquid.visible {']],
      ['Quick', ['.box.visible {', '.box.liquid.visible {']],
    ] as const) {
      const [frosted, liquid] = selectors.map((selector) => rule(SHEETS[name], selector));
      for (const kind of ['opacity', 'transform']) expect(longest(liquid!, kind), `${name} ${kind}`).toBeLessThanOrEqual(longest(frosted!, kind));
    }
    // The previews only fade, as they did: the pictures in them are Windows' own, and would not move with the box.
    expect(SHEETS.Previews).not.toMatch(/--grow-from/);
  });

  it('keeps the way a panel grows or shrinks in height and in width when its contents change, as the box did', () => {
    expect(rule(SHEETS.Panel, '.box.liquid.visible {')).toMatch(/height var\(--grow\) var\(--ease-out\),\s*width var\(--grow\) var\(--ease-out\)/);
    expect(rule(SHEETS.Panel, '.box.liquid.visible.follows {')).not.toMatch(/transform|opacity/);
  });
});

describe('the rows and keys that sit on liquid glass', () => {
  it('has the chosen row of a menu and of Search say so, only on liquid glass, so that liquid.css gives it its light', () => {
    expect(menu).toMatch(/data-chosen=\{liquid && i === active && !\(i === chosen && blinkOff\) \? '' : undefined\}/);
    expect(SHEETS.Search).toMatch(/data-chosen=\{liquid && i === chosen \? '' : undefined\}/);
    expect(liquidCss).toMatch(/\[data-material='liquid'\] \[data-chosen\] \{\s*background: var\(--accent\);\s*color: var\(--accent-fg\);/);
  });

  it('makes the keys and the field of Search pieces of glass on liquid glass only', () => {
    expect(newest).toMatch(/\{@attach liquid \? piece\(\) : undefined\}/);
    expect(SHEETS.Quick.match(/\{@attach liquid \? piece\(\) : undefined\}/g)).toHaveLength(2);
    expect(SHEETS.Previews).toMatch(/\{@attach liquid \? piece\(\) : undefined\}/);
    expect(SHEETS.Search).toMatch(/\{#if liquid\}<span class="well" \{@attach piece\(\)\}><\/span>\{\/if\}/);
  });

  it('has the fine ring on the marks that stand on glass, where it can show, and in no other place', () => {
    expect(menu).toMatch(/:global\(\[data-material='liquid'\]\) \.check,\s*:global\(\[data-glass='clear'\]\) \.check,\s*:global\(\[data-glass='thin'\]\) \.check \{\s*filter: drop-shadow\(0 0 0\.5px var\(--mark-ring\)\);/);
    expect(SHEETS.Search).toMatch(/:global\(\[data-material='liquid'\]\) \.field :global\(svg\),/);
    expect(SHEETS.Search).toMatch(/filter: drop-shadow\(0 0 0\.5px var\(--mark-ring\)\);/);
  });
});

describe('the Control Hub in its box', () => {
  it('has the width of its look, and its corners (the look sets `--radius-panel` on the box), changed in place while it is open', () => {
    expect(SHEETS.Panel).toMatch(/\.content \{\s*width: max-content;/);
    expect(SHEETS.Panel).toMatch(/\.box\.roomy \{\s*border-radius: var\(--radius-panel\);/);
    expect(SHEETS.Panel).toMatch(/content\.offsetHeight !== height \|\| content\.offsetWidth !== width/);
    expect(SHEETS.Panel).toMatch(/style:width=\{width === null \? undefined : `\$\{width\}px`\}/);
    // The picture that was cut for the narrower box is not stretched over the wider one while the new one is on its way.
    expect(SHEETS.Panel).toMatch(/wide=\{width !== null \? \(glass\[0\]\?\.wide \?\? null\) : null\}/);
  });
});
