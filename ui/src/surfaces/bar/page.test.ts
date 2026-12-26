// What the menu bar promises about its glass, read from its source: a page cannot be drawn in these tests, so these are the promises that a change must not
// drop without a test saying which one. The sums themselves (what a strip draws, the held picture, the part that is bent) are in `lib/glass/strip.test.ts`.

import { describe, expect, it } from 'vitest';
import { component } from '../../lib/settings/source';

const page = component('surfaces/bar/Bar.svelte');
const clock = component('surfaces/bar/Clock.svelte');
const sheet = component('lib/glass/Liquid.svelte');

/** The rules of the stylesheet inside `@media not (forced-colors: active)` blocks, as one text. */
function notForced(css: string): string {
  const out: string[] = [];
  for (const start of css.matchAll(/@media not \(forced-colors: active\)\s*\{/g)) {
    let depth = 1;
    let i = start.index + start[0].length;
    for (; i < css.length && depth > 0; i++) depth += css[i] === '{' ? 1 : css[i] === '}' ? -1 : 0;
    out.push(css.slice(start.index + start[0].length, i - 1));
  }
  return out.join('\n');
}

describe('the bar draws what the strip says and nothing else', () => {
  it('holds the strip that came until its picture is decoded, and draws the one it holds', () => {
    expect(page.script).toContain("import { holdStrip, lookOf, tintStyle } from '../../lib/glass/strip'");
    expect(page.script).toMatch(/const stripHold = holdStrip\(firstStrip, \(strip\) => \(shown = strip\)\)/);
    expect(page.script).toContain('$effect(() => stripHold.give(glass))');
    expect(page.script).toContain('$effect(() => () => stripHold.stop())');
    expect(page.script).toContain("const look = $derived(lookOf(shown, 'bar'))");
    // Nothing of the bar's glass is read from the strip that has not been shown yet.
    expect(page.markup).not.toMatch(/glass\.(image|scheme|material|step|solid)/);
  });

  it('carries the scheme, the material, the step and the tints of that one strip on its root, so that a picture is never seen with the tint of another', () => {
    expect(page.markup).toContain('data-scheme={look.pane.scheme}');
    expect(page.markup).toContain('data-material={look.pane.material}');
    expect(page.markup).toContain('data-glass={look.pane.step}');
    expect(page.markup).toContain('style={tintStyle(look.pane)}');
  });

  it('has the sheet of liquid glass as the first thing in the bar as one strip, with the picture that it shows', () => {
    expect(page.markup).toMatch(/<div\s+class=\{\['bar'[\s\S]*?\}\s*>\s*\{#if !rounded\}<Liquid pane=\{look\.pane\} surface="bar" image=\{look\.image\} \/>\{\/if\}/);
  });

  it('draws the picture once: the sheet has it on liquid glass, and the strip variable of its own CSS is empty there', () => {
    expect(page.markup).toContain("style:--strip={look.image && !look.sheet ? `url(\"${look.image}\")` : 'none'}");
  });

  it('leaves its own picture, tint and hairline out where the sheet draws them, and only where it draws any', () => {
    const rules = notForced(page.style);
    expect(rules).toMatch(/\.bar\.sheet::before,\s*\.bar\.sheet::after\s*\{\s*display: none;\s*\}/);
    // A contrast theme draws no sheet, so the rule is not in force there, and the strip of its own block stays.
    expect(page.style.match(/\.bar\.sheet::before/g)).toHaveLength(rules.match(/\.bar\.sheet::before/g)!.length);
  });

  it('keeps the CSS of frosted glass as it was: the rules of the picture and of the tint are those that have always been there', () => {
    expect(page.style).toMatch(/\.bar::before\s*\{[^}]*background-image: var\(--strip\);[^}]*background-size: 100% 100%;/);
    expect(page.style).toMatch(/\.bar::after\s*\{[^}]*background: var\(--bar-tint\);[^}]*box-shadow: inset 0 -0\.5px 0 var\(--glass-rim\);/);
  });
});

describe('the bar on liquid glass', () => {
  const rules = notForced(page.style);

  it('lights up what the pointer is over and the menu that is open as small pieces of glass: rounder, with light along the rim, in no contrast theme', () => {
    expect(rules).toMatch(/\.bar\.sheet \.title::before,\s*\.bar\.sheet \.item::before\s*\{\s*border-radius: 11px;/);
    expect(rules).toMatch(/\.bar\.sheet button\.title:hover::before,[^{]*\{\s*background: var\(--bar-hover, var\(--hover\)\);\s*box-shadow:\s*inset 0 0 0 0\.5px rgb\(255 255 255 \/ 0\.2\)/);
    expect(rules).toMatch(/\.bar\.sheet button\.title\.open::before,[^{]*\{\s*background: var\(--bar-press, var\(--press\)\);\s*box-shadow:\s*inset 0 0 0 0\.5px rgb\(255 255 255 \/ 0\.35\)/);
  });

  it('keeps the fills of the lit pieces where the contrast test holds them (the tokens), and brightens light glass, which can only help dark text', () => {
    // The fills of hover and press are the tokens of app.css, as before; only on light glass is a white fill laid over, which lifts the ground under dark text.
    expect(page.style).toMatch(/button\.title:hover::before,\s*button\.item:hover::before\s*\{\s*background: var\(--hover\);/);
    expect(page.style).toMatch(/button\.title:active::before,\s*button\.item:active::before\s*\{\s*background: var\(--press\);/);
    for (const fill of rules.matchAll(/background: (rgb\([^)]*\))/g)) expect(fill[1]).toMatch(/^rgb\(255 255 255 \/ 0\.\d+\)$/);
    expect(rules).toContain(".bar.sheet[data-scheme='light'] button.title:hover::before");
  });

  it('lets the lit piece of light glass lie a little above it (a hair of shade round it, a soft one below), since white on nearly white glass is not seen', () => {
    expect(rules).toMatch(/button\.title:hover::before,[^{]*\{[^}]*0 0 0 0\.5px rgb\(0 0 0 \/ 0\.07\),\s*0 1px 4px rgb\(0 0 0 \/ 0\.1\);/);
    expect(rules).toMatch(/button\.title:active::before,[^{]*\{[^}]*0 0 0 0\.5px rgb\(0 0 0 \/ 0\.1\),\s*0 1px 4px rgb\(0 0 0 \/ 0\.14\);/);
    // Only light glass has it: on dark glass the pieces are light, and a shade would only dirty them.
    expect(rules.match(/rgb\(0 0 0 \/ 0\.07\)/g)).toHaveLength(1);
  });

  it('gives its symbols the fine ring of a mark, where there is a ring and nowhere else, in a colour that is not its own', () => {
    expect(rules).toMatch(/\.bar\[data-material='liquid'\]:not\(\[data-glass='solid'\]\) :global\(svg\),\s*\.bar\[data-glass='clear'\] :global\(svg\),\s*\.bar\[data-glass='thin'\] :global\(svg\)\s*\{\s*filter: drop-shadow\(0 0 0\.5px var\(--mark-ring\)\);/);
    // The same places as `--mark-ring` of app.css, and the colour is always the token.
    expect(page.style.match(/drop-shadow\(.*\);/g)).toEqual(['drop-shadow(0 0 0.5px var(--mark-ring));']);
  });
});

describe('the clock', () => {
  it('paints nothing but its own digits when it ticks: no layer, no filter, no animation, no shadow of its own', () => {
    expect(clock.style).not.toMatch(/will-change|filter|animation|transition|box-shadow|backdrop/);
    // It is the text of a span that is a child of its button, and the sheet lies under the bar's children, not over or round them.
    expect(clock.markup).toMatch(/<span class=\{\['clock', 'tabular', \{ stacked: stacked && date \}\]\}/);
  });

  it('keeps the width of its widest digits while it ticks every second, so that a narrower digit does not move the icons beside it, and only then', () => {
    expect(clock.script).toContain('const ruler = $derived(seconds ? widest(timeText, zero) : null);');
    // With the seconds off the time is the plain span that it has always been, and the bar is as it was.
    expect(clock.markup).toContain('{:else}<span>{timeText}</span>{/if}');
    expect(clock.markup).toContain('{#if ruler !== null}<span class="time"><span>{timeText}</span><span class="ruler" aria-hidden="true">{ruler}</span></span>');
    // The ruler is not drawn and not read.
    expect(clock.style).toMatch(/\.ruler\s*\{\s*visibility: hidden;/);
  });

  it('is never inside the element that has the filter: the sheet is a sibling under it', () => {
    // The filter is on `.bent`, which holds only the picture; the sheet's other parts and the bar's content are not in it.
    expect(sheet.markup).toMatch(/<div class=\{\['bent'[^>]*\}\]\} bind:this=\{bent\}>\s*<div class="pic"[^>]*><\/div>\s*<\/div>/);
  });
});

describe('the lens of the bar is made for its lowest band and not for the whole strip', () => {
  it('asks `bandOf` for the height of the lens, and the picture of the strip is plain above it', () => {
    expect(sheet.text).toContain("import { bandOf } from './strip'");
    expect(sheet.text).toContain("kind === 'bar' ? [w + 2 * bleed, bandOf(h).reach] : [w, h]");
    expect(sheet.markup).toMatch(/\{#if band\}\s*<div class="plain" style:background-image=\{pictures\}><\/div>\s*\{\/if\}/);
  });

  it('shows the bent picture over the lowest `--shown` pixels only, and takes it from a picture that is as high as the strip, aligned to its foot', () => {
    expect(sheet.style).toMatch(/\.liquid\[data-edge='bar'\] \.clip\s*\{\s*inset: auto 0 0;\s*height: var\(--shown\);/);
    expect(sheet.style).toMatch(/\.liquid\[data-edge='bar'\] \.bent\s*\{\s*inset: auto calc\(-1 \* var\(--bleed\)\) 0;\s*height: var\(--reach\);/);
    expect(sheet.style).toMatch(/\.liquid\[data-edge='bar'\] \.pic\s*\{\s*inset: 0 var\(--bleed\);\s*background-position: 0 100%;/);
    expect(sheet.text).toContain("if (kind === 'bar') return `100% ${stripHeight}px`;");
  });
});

describe('the light along the lower edge of the bar', () => {
  const rule = /\.liquid\[data-edge='bar'\] \.rim\s*\{([^}]*)\}/.exec(sheet.style)?.[1] ?? '';
  // Each band is `inset 0 -Npx 0 0 rgb(255 255 255 / a)`: N rows from the lower edge up, the first in the list lying on top.
  const bands = [...rule.matchAll(/inset 0 -(\d+)px 0 0 rgb\(255 255 255 \/ ([\d.]+)\)/g)].map((m) => ({ rows: Number(m[1]), alpha: Number(m[2]) }));

  it('is made of hard bands and not of a gradient: a gradient is dithered, and a tick of the clock changed a pixel of it far from the digits', () => {
    expect(rule).not.toMatch(/gradient/);
    expect(rule).toMatch(/background: none;/);
    expect(bands.map((b) => b.rows)).toEqual([1, 2, 3, 4, 5, 6, 7]);
  });

  it('lights the rows from the edge up with 0.32, 0.19, 0.09, 0.07, 0.05, 0.03 and 0.01 of white, as the gradient that it replaces did', () => {
    // The row `r` (1 at the edge) is under every band that is at least `r` rows high.
    const rows = [1, 2, 3, 4, 5, 6, 7].map((r) => 1 - bands.filter((b) => b.rows >= r).reduce((clear, b) => clear * (1 - b.alpha), 1));
    [0.32, 0.19, 0.09, 0.07, 0.05, 0.03, 0.01].forEach((want, i) => expect(rows[i]).toBeCloseTo(want, 3));
  });
});

describe('the bar in its two looks', () => {
  it('is the same elements in both: as one strip a piece is a box that is nothing, so that the full look is drawn as it always was', () => {
    expect(page.markup).toContain('<div class="piece left">');
    expect(page.markup).toContain('<div class="piece right">');
    expect(page.style).toMatch(/\.piece\s*\{\s*display: contents;\s*\}/);
    expect(page.markup).toContain("class={['bar', { solid: look.solid, sheet: look.sheet, rounded }]}");
  });

  it('draws nothing of its own when it is rounded, and gives each piece the glass of a strip: a picture fixed to the window, a tint and a line all round', () => {
    expect(page.style).toMatch(/\.bar\.rounded::before,\s*\.bar\.rounded::after\s*\{\s*display: none;\s*\}/);
    expect(page.style).toMatch(/\.glass::before\s*\{[^}]*background-image: var\(--strip\);[^}]*background-attachment: fixed;/);
    expect(page.style).toMatch(/\.glass::after\s*\{[^}]*background: var\(--bar-tint\);[^}]*box-shadow: inset 0 0 0 0\.5px var\(--glass-rim\);/);
    // The picture of the strip is the width of the window, so each piece shows its own part of it: the window is as large as the screen it is fixed to.
    expect(page.style).toMatch(/\.glass::before\s*\{[^}]*background-size: 100vw 100vh;/);
  });

  it('gives each piece a sheet of liquid glass with its own lens, the picture taken from the whole window, and leaves what lies between them alone', () => {
    expect(page.markup).toMatch(/<Liquid pane=\{look\.pane\} surface="bar" edge="pill" image=\{look\.image\} radius=\{pieceRadius\} frame=\{true\} shadow=\{false\} follows=\{false\} \/>/);
    expect(page.markup.match(/\{@render glassOf\(\)\}/g)).toHaveLength(2);
    // The sheet's parent is isolated, or the glass would lie behind the page.
    expect(page.style).toMatch(/\.glass\s*\{[^}]*isolation: isolate;/);
    // Neither the glass nor the gap is something to press: the bar's own buttons are as high as the strip, which is what the screen's edge hits.
    expect(page.style).toMatch(/\.title,\s*\.item\s*\{[^}]*height: 100%;/);
  });

  it('leaves out the sheet and the picture of a piece where the contrast theme or a solid fill draws them differently, as the strip does', () => {
    const rules = notForced(page.style);
    expect(rules).toMatch(/\.bar\.sheet \.glass::before,\s*\.bar\.sheet \.glass::after\s*\{\s*display: none;/);
    expect(page.style).toMatch(/\.bar\.solid \.glass::after\s*\{\s*background: var\(--solid\);/);
  });
});

describe('what the bar does when it is pressed', () => {
  it('opens the menu of the mark, or what the person chose that it opens, and shuts what else is open first', () => {
    expect(page.script).toContain("import { LOGO_GLYPH, OPENS_ACTION, OPENS_NAME } from '../../lib/bar/logo'");
    expect(page.script).toMatch(/const action = OPENS_ACTION\[cfg\.logoOpens\];\s*if \(action === null\) return press\('logo', element\);\s*if \(open !== null\) shut\(\);/);
    expect(page.script).toMatch(/\.invoke\('run_action', \{ id: action \}\)/);
    // A menu that is not opened has no popup to say, so the button does not say one.
    expect(page.markup).toContain("aria-haspopup={cfg.logoOpens === 'menu' ? 'menu' : undefined}");
  });

  it('opens the menu of the symbols for the right button anywhere, and the menu of the mark on the mark', () => {
    expect(page.markup).toContain('oncontextmenu={context}');
    expect(page.script).toMatch(/const logo = target\.closest\('\.logo'\);\s*if \(logo\) return void show\('logo'/);
    expect(page.script).toContain("void show('items'");
  });

  it('opens the Control Hub on its Today tab from the clock when the person made the day a tab, and the first page from the symbol of the hub', () => {
    expect(page.script).toContain("kind === 'today' && s.settings.hub.today === 'tab' ? ({ kind: 'hub', page: 'today' } as const) : { kind }");
    expect(page.script).toMatch(/PRESS\[id\]/);
  });

  it('leaves that hub where it hangs when its other button turns the page, and lights the button of the page that shows', () => {
    // Only while the day is a tab. Otherwise the clock has a panel of its own, which opens under the clock.
    expect(page.script).toMatch(
      /const turns = tabbed && \(open === 'status-hub' \|\| open === 'status-today'\);\s*const anchor = \(turns && hangs\) \|\| anchorOf\(element, 'below', 'end'\);\s*hangs = anchor;/,
    );
    // The core tells of a tab that was pressed in the hub; a newer press on the bar is not undone by it.
    expect(page.script).toMatch(/const follow = \(page: 'main' \| 'today'\) => \{\s*if \(turn === mine\) open = page === 'today' \? 'status-today' : 'status-hub';\s*\};/);
    expect(page.script).toContain('await openPanel(request, anchor, tabbed ? follow : undefined);');
    // A press on the button that is lit closes the hub, whichever page it was opened on.
    expect(page.script).toMatch(/if \(open === id\) \{\s*shut\(\);\s*return;/);
  });

  it('still opens the Control Hub when Search asks for it and the symbol of the hub is switched off: under the clock, which is always there', () => {
    expect(page.script).toContain("const element = kind === 'hub' ? (hubButton ?? clockButton) : clockButton;");
  });

  it('draws the symbols the person chose, in their order, with the clock last and always', () => {
    expect(page.script).toContain('shownItems(cfg.items, thereOf(s.status, held))');
    expect(page.markup).toContain('{#each items as id (id)}');
    // The clock is outside the loop and after it.
    expect(page.markup).toMatch(/\{#each items as id \(id\)\}[\s\S]*\{\/each\}\s*<button\s+bind:this=\{clockButton\}/);
  });
});
