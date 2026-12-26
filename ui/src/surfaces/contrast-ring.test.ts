// In a Windows contrast theme a button has an edge that is drawn as an outline, and that is what the ring of the keyboard is drawn as too. A rule with a class is
// stronger than the ring that every button has (`button:focus-visible` in `app.css`), so a file that gives a button an edge there has to say the ring again:
// without it a person who has only the keyboard does not see where it is. Read from the source of every surface: there is no DOM in these tests.

import { describe, expect, it } from 'vitest';
import { component, svelteFilesBelow } from '../lib/settings/source';

/** The windows of these never have the keyboard. */
const WITHOUT_KEYBOARD = /^surfaces\/(?:dock|previews|quick)\//;

/** The rules of a block of CSS without blocks in it: what they are for, and what they say. */
const rulesOf = (css: string) => [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({ selectors: m[1]!.split(',').map((one) => one.trim()), body: m[2]! }));

/** The classes of the buttons that Tab reaches, from `class="a b"` and `class={['a', { b }]}`. */
function buttonClasses(markup: string): Set<string> {
  const found = new Set<string>();
  // An arrow function in an attribute has a `>` in it: every expression in braces becomes nothing first, but for the names of classes.
  for (const [, rest] of markup.matchAll(/<(?:button|select)\b([\s\S]*?)(?=<|\{#|\{:|\{\/)/g)) {
    if (/tabindex="-1"/.test(rest!)) continue;
    const said = /\bclass=(?:"([^"]*)"|\{\[([\s\S]*?)\]\})/.exec(rest!);
    for (const name of (said?.[1] ?? said?.[2] ?? '').matchAll(/[a-z][\w-]*/gi)) found.add(name[0]);
  }
  return found;
}

/** The classes of buttons that get an edge at rest in a contrast theme and no ring there. */
function withoutRing(page: { markup: string; forced: string }): string[] {
  const rules = rulesOf(page.forced.replace(/:global\([^)]*\)\s*:global/g, '').replace(/:is\(([^)]*)\)/g, '$1'));
  const last = (selector: string) => selector.split(/[\s>+~]+/).at(-1) ?? '';
  const edged = new Set<string>();
  const ringed = new Set<string>();
  for (const { selectors, body } of rules) {
    if (!/outline(?:-width)?:/.test(body) || /outline: none/.test(body)) continue;
    for (const selector of selectors) {
      const names = [...last(selector).matchAll(/\.([a-z][\w-]*)/gi)].map((m) => m[1]!);
      if (/:focus-visible$/.test(selector)) names.forEach((name) => ringed.add(name));
      // Of two classes the second is a state, such as `.tile.chosen`: what is meant is the edge that the button always has.
      else if (names.length === 1 && !/:hover|:active|::/.test(selector)) edged.add(names[0]!);
    }
  }
  return [...buttonClasses(page.markup)].filter((name) => edged.has(name) && !ringed.has(name));
}

describe('the ring of the keyboard in a contrast theme', () => {
  const pages = svelteFilesBelow('surfaces').filter((name) => !WITHOUT_KEYBOARD.test(name));

  it('is found missing where it is, so that the test below can fail', () => {
    const markup = '<button class="pill" onclick={() => go()}>Open</button>';
    expect(withoutRing({ markup, forced: '.pill { outline: var(--ring-button); }' })).toEqual(['pill']);
    expect(withoutRing({ markup, forced: '.pill { outline: var(--ring-button); } .pill:focus-visible { outline: 3px solid Highlight; }' })).toEqual([]);
    expect(withoutRing({ markup, forced: '.pill { outline: var(--ring-button); } .pill:focus-within { outline: 3px solid Highlight; }' })).toEqual(['pill']);
    expect(withoutRing({ markup: "<button class={['pill', { on }]} aria-label={t('a')}>Open</button>", forced: '.pill { outline: 1px solid ButtonText; }' })).toEqual(['pill']);
    expect(withoutRing({ markup: '<button class="pill" tabindex="-1">Open</button>', forced: '.pill { outline: 1px solid ButtonText; }' })).toEqual([]);
  });

  it('is there for every button that has an edge of its own', () => {
    expect(pages).toContain('surfaces/panel/Newest.svelte');
    const missing = pages.flatMap((name) => withoutRing(component(name)).map((one) => `${name}: .${one}`));
    expect(missing).toEqual([]);
  });
});
