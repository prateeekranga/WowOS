// What the shared controls (Switch, Slider, Range) promise, pinned by reading their source: there is no DOM in these tests, and the promises
// are about what a stylesheet says. A change that drops one of them fails here and says which. What the Settings window promises is pinned
// in `surfaces/settings/settings.test.ts`, which reads the frame, the parts and the pages of it.

import { describe, expect, it } from 'vitest';
import { fileURLToPath } from 'node:url';
import { contrast, luminanceOf, over, parseColour, type Colour, type Rgb } from '../contrast';
import { component } from '../settings/source';
import { readStylesheet } from '../tokens';

const files = {
  'Switch.svelte': component('lib/ui/Switch.svelte'),
  'Slider.svelte': component('lib/ui/Slider.svelte'),
  'Range.svelte': component('lib/ui/Range.svelte'),
};
type Name = keyof typeof files;
const names = Object.keys(files) as Name[];
const style = (name: Name) => files[name].style;
const forced = (name: Name) => files[name].forced;

describe('forced colours (Windows contrast themes)', () => {
  for (const name of names) {
    it(`${name} has a block of its own, in system colours`, () => {
      const block = forced(name);
      expect(block.length).toBeGreaterThan(100);
      expect(block).toMatch(/Highlight/);
      expect(block).toMatch(/CanvasText|ButtonText/);
    });

    it(`${name} never switches colour adjustment off for a whole page`, () => {
      // Inherited: on html, body or a root it would undo the adjustment for everything below.
      expect(style(name)).not.toMatch(/(^|\n)\s*(html|body|:root|\.window)\s*\{[^}]*forced-color-adjust/);
    });
  }

  it('every control that sets its own outline also writes its keyboard ring for forced colours', () => {
    // An outline written for the edge of a control beats the shared ring, so each has to restate it.
    for (const name of names) expect(forced(name)).toMatch(/:focus-visible\s*\{[^}]*3px solid Highlight/);
  });
});

describe('the ring that keeps a control visible in the light scheme', () => {
  it('is drawn from --control-edge, outside the shape, by every control that has an edge', () => {
    for (const name of names) expect(style(name)).toMatch(/0 0 0 1px var\(--control-edge\)/);
  });

  it('is not a colour written into a component, which would also show in the dark scheme', () => {
    for (const name of names) expect(style(name)).not.toMatch(/--control-edge\s*:/);
  });
});

describe('the accent in the controls', () => {
  it('has the knob of a switch that is on follow the text colour of the accent', () => {
    expect(style('Switch.svelte')).toMatch(/\.switch\.on \.knob\s*\{[^}]*background:\s*var\(--accent-fg\)/);
  });

  it('does not draw the keyboard ring in the accent alone, which can be as pale as gold', () => {
    expect(style('Range.svelte')).toMatch(/outline:\s*2px solid var\(--focus, var\(--accent\)\)/);
  });
});

describe('Range', () => {
  it('lets a Range give way when its row is narrower than it is', () => {
    expect(style('Range.svelte')).toMatch(/input\s*\{[^}]*width:\s*190px;[^}]*min-width:\s*0/);
  });
});

// Behaviour that lives in a component's script cannot be run without a DOM; what was found wrong is pinned by its text,
// and was also watched on the stage (see the notes of the settle pass).
describe('Range commits a drag that ends where it began', () => {
  const range = files['Range.svelte'].text;

  it('commits when the pointer comes up, since Chrome sends no change for a drag that ends on its starting value', () => {
    expect(range).toMatch(/onpointerup=\{\(e\) => \{\s*if \(moving\) commit\(/);
    expect(range).toMatch(/onpointercancel=\{\(e\) => \{\s*if \(moving\) commit\(/);
    // A change that follows the pointer is not a second report: only a thumb that moved and was not let go commits.
    expect(range).toMatch(/onchange=\{\(e\) => \{[^}]*if \(moving\) commit\(/);
    expect(range).toMatch(/function commit\(v: number\) \{\s*moving = false;/);
  });

  it('sends the value that is still in its short wait when the control goes away', () => {
    expect(range).toMatch(/if \(queued !== null\) reports\.push\(queued\);\s*reports\.flush\(\)/);
  });

  it('gives the readout a width of its own, so that the sliders of a section line up', () => {
    expect(style('Range.svelte')).toMatch(/\.value\s*\{[^}]*min-width:\s*4ch;[^}]*text-align:\s*right/);
  });
});

describe('Range tells a sample where the thumb is', () => {
  const range = files['Range.svelte'].text;

  it('reports the value at every move, also when the setting itself is written only when the thumb is let go', () => {
    // Before the `live` test, which decides about the setting and not about what is told to a sample.
    expect(range).toMatch(/draft = v;\s*moving = true;\s*onmove\?\.\(v\);/);
    expect(range.indexOf('onmove?.(v)')).toBeLessThan(range.indexOf('if (live) {'));
  });

  it('says null once the slider shows the setting\'s own value again, and not before: the sample must not jump back while the core is answering', () => {
    expect(range).toMatch(/function release\(\) \{\s*clearTimeout\(hold\);\s*if \(draft !== null\) onmove\?\.\(null\);\s*draft = null;/);
    // `commit` keeps the draft, so it does not end the sample's wait.
    expect(range).not.toMatch(/function commit\([^)]*\) \{[^}]*onmove/);
  });
});

describe('Slider in four shapes', () => {
  const slider = files['Slider.svelte'];
  const script = slider.script;
  const markup = slider.markup;

  it('says an upright one is upright to a screen reader, and no other shape says it', () => {
    expect(markup).toMatch(/aria-orientation=\{shape === 'upright' \? 'vertical' : undefined\}/);
    expect(markup).not.toMatch(/aria-orientation="/);
  });

  it('is one slider for a screen reader in every shape: a role, a name, a range, a value and the keys', () => {
    expect(markup.match(/role="slider"/g)).toHaveLength(1);
    expect(markup).toMatch(/aria-label=\{label\}/);
    expect(markup).toMatch(/aria-valuemin=\{Math\.round\(clampLevel\(min\) \* 100\)\}/);
    expect(markup).toMatch(/aria-valuenow=\{Math\.round\(shown \* 100\)\}/);
    expect(markup).toMatch(/aria-valuetext=\{t\('slider\.percent', \{ percent: Math\.round\(shown \* 100\) \}\)\}/);
    expect(markup).toMatch(/tabindex="0"/);
    // One handler for the keys, which every shape shares.
    expect(script.match(/levelAfterKey\(/g)).toHaveLength(1);
  });

  it('puts the pointer on the travel with the arithmetic of its shape, held to the floor, and nothing is done in a second way', () => {
    expect(script).toMatch(/return levelAt\(alongUp\(y \+ \(off \?\? 0\), r\.height, room\), min\)/);
    expect(script).toMatch(/spin = press \? ringPress\(dx, dy, ratio\) : ringFollow\(spin, dx, dy, r\.width\);/);
    expect(script).toMatch(/return levelAt\(spin - \(off \?\? 0\), min\)/);
    expect(script).toMatch(/return levelAt\(alongBar\(x - \(off \?\? 0\), r\.width, size\), min\)/);
    // Every shape is held, paced and let go of in the same way, which `grip.test.ts` runs.
    expect(script.match(/new Grip\(/g)).toHaveLength(1);
    expect(script.match(/setPointerCapture/g)).toHaveLength(1);
  });

  it('does nothing for the wheel of the mouse, as it never did', () => {
    expect(slider.text).not.toMatch(/onwheel|wheel/i);
  });

  it('hides the level of a ring that is at nothing, which a dash of no length with round ends would draw as a dot', () => {
    expect(markup).toMatch(/\{#if ratio > 0\}<circle class="level"/);
  });

  it('shows a drop of glass for a held knob only when the glass is liquid, in a box as large as the drop for the shapes that do not slide along x', () => {
    expect(markup.match(/<Drop /g)).toHaveLength(3);
    expect(markup.match(/\{#if liquid\}/g)).toHaveLength(3);
    // The box is moved to the knob's place, and the drop fills it: `at` 0.5 puts a drop that is as wide as its box exactly in it.
    expect(markup.match(/<Drop \{held\} at=\{0\.5\} \{size\} \/>/g)).toHaveLength(2);
    expect(markup).toMatch(/<Drop \{held\} at=\{ratio\} \{size\} \/>/);
    expect(markup.match(/class="holder"[^>]*style:width="\{wide\}px"[^>]*style:height="\{high\}px"/g)).toHaveLength(2);
  });

  it('has its lens on the drop only while it is seen: a filter that nobody sees keeps graphics memory all the same', () => {
    const drop = component('lib/glass/Drop.svelte').script;
    expect(drop).toMatch(/if \(held\) \{\s*seen = true;/);
    expect(drop).toMatch(/if \(seen\) element\.style\.backdropFilter = `url\(#\$\{l\.id\}\)`;\s*else element\.style\.removeProperty\('backdrop-filter'\);/);
  });

  it('keeps the proportions of the drop that Drop.svelte has: 34 by 24 for a track of 22', () => {
    const drop = component('lib/glass/Drop.svelte').script;
    expect(drop).toMatch(/const high = \$derived\(Math\.round\(\(size \* 24\) \/ 22\)\)/);
    expect(drop).toMatch(/const wide = \$derived\(Math\.round\(\(size \* 34\) \/ 22\)\)/);
    expect(script).toMatch(/const wide = \$derived\(Math\.round\(\(size \* 34\) \/ 22\)\)/);
    expect(script).toMatch(/const high = \$derived\(Math\.round\(\(size \* 24\) \/ 22\)\)/);
  });

  it('draws every shape for a Windows contrast theme in system colours, with the level in Highlight', () => {
    const block = forced('Slider.svelte');
    for (const part of ['.bar', '.upright', '.line .fill', '.line .knob', '.cap', '.level', '.arc', '.dial .knob']) expect(block, part).toContain(part);
    expect(block).toMatch(/\.bar \.fill \{\s*background: Highlight/);
    expect(block).toMatch(/\.line \.fill \{\s*background: Highlight/);
  });

  it('gives each shape its edge in the light scheme, the ring that --control-edge is', () => {
    for (const rule of ['\\.bar \\{', '\\.line::before \\{', '\\.upright \\{']) {
      expect(new RegExp(`${rule}[^}]*0 0 0 1px var\\(--control-edge\\)`).test(style('Slider.svelte')), rule).toBe(true);
    }
  });
});

describe('the level of a line, an upright slider and a ring can be seen on their track', () => {
  // The filled part is --fg and the track --well, which lie over a tile, which lies over the panel, which lies over the wallpaper. 3:1 is what a
  // part of a control that is no text has to keep (WCAG 1.4.11); worked out for the worst wallpapers a panel can have behind it.
  const sheet = readStylesheet(fileURLToPath(new URL('../../app.css', import.meta.url)));
  const patches: Rgb[] = [0, 64, 128, 192, 255].map((v) => ({ r: v, g: v, b: v })).concat([{ r: 255, g: 255, b: 0 }, { r: 0, g: 255, b: 255 }]);

  for (const scheme of ['dark', 'light'] as const) {
    it(`has --fg on --well at 3:1 or better in the ${scheme} scheme`, () => {
      const cascade = sheet.cascade(':root', `[data-scheme='${scheme}']`);
      const colour = (name: string): Colour => parseColour(cascade.text(name))!;
      let worst = Infinity;
      for (const wallpaper of patches) {
        const panel = over(colour('--panel-tint'), wallpaper);
        const tile = over(colour('--tile'), panel);
        const well = over(colour('--well'), tile);
        const fill = over({ ...colour('--fg') }, well);
        worst = Math.min(worst, contrast(luminanceOf(fill), luminanceOf(well)));
      }
      expect(worst).toBeGreaterThanOrEqual(3);
    });
  }
});

