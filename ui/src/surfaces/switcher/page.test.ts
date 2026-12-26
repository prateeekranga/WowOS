// What the App Switcher's page promises, read from its source: a page cannot be drawn in these tests. How large the sheet is, where the icons go
// and which of them are in sight has tests of its own (`lib/switcher.test.ts`), and so has what the core tells the page
// (`lib/mock/core.switcher.test.ts`).

import { describe, expect, it } from 'vitest';
import { component } from '../../lib/settings/source';
import { en } from '../../lib/strings/en';

const page = component('surfaces/switcher/Switcher.svelte');
const { script, markup, style } = page;

describe('the App Switcher', () => {
  it('has a word for everything it says', () => {
    const used = [...page.text.matchAll(/'(switcher\.[a-z]+)'/g)].map((m) => m[1]!);
    expect(new Set(used)).toEqual(new Set(['switcher.label', 'switcher.app', 'switcher.attention', 'switcher.minimized']));
    for (const key of used) expect(Object.keys(en), key).toContain(key);
  });

  it('says which app is chosen through a status line that is always on the page, since the keyboard is in another program', () => {
    const line = markup.indexOf('<p class="sr-only" role="status">');
    expect(line).toBeGreaterThanOrEqual(0);
    expect(line).toBeLessThan(markup.indexOf('{#if current'));
    expect(markup).toContain("{visible && chosen ? spoken(chosen) : ''}");
  });

  it('listens for no key and takes no keyboard', () => {
    expect(page.text).not.toMatch(/keydown|keyup|keypress|\.focus\(/i);
    expect(markup).toContain('tabindex="-1"');
  });

  it('brings the chosen app into sight wherever the choice is changed', () => {
    // Every change of the choice goes through the function that moves the row as well.
    expect(script.match(/\bselected = (?!\$state)/g)).toEqual(['selected = ']);
    expect(script).toMatch(/function select\(at: number\) \{\s*selected = at;\s*if \(current && layout\) first = firstShown\(/);
    expect(script).toContain('select(next.selected);');
    expect(script).toContain('select(moved.selected);');
    // The glass, the name and the icons are all placed from the first one in sight.
    expect(markup).toContain('iconLeft(layout, selected - first)');
    expect(markup).toContain('nameLeft(layout, selected - first, nameWidth)');
    expect(markup).toContain('iconLeft(layout, place)');
    expect(style).toMatch(/\.app\.away \{\s*visibility: hidden;/);
  });

  it('does not let the glass glide for a person who asked for less movement', () => {
    expect(style).toMatch(/:global\(html\[data-still\]\) \.tile \{\s*transition: none;/);
  });
});

describe('the stage, which lends the App Switcher its keys', () => {
  it('takes a key for its File Explorer when it goes down, and not once more when it is let go', () => {
    const stage = component('surfaces/stage/Stage.svelte').script;
    expect(stage).toContain("window.addEventListener('keyup', onKey);");
    expect(stage).toContain("const key = e.type === 'keydown' ? EXPLORER_KEYS[e.key] : undefined;");
  });
});
