import { afterEach, describe, expect, it, vi } from 'vitest';

// The browser's own question is not there in a test, so it is stood in for.
const media = vi.hoisted(() => ({ current: false }));
vi.mock('svelte/motion', () => ({ prefersReducedMotion: media }));

import { shell } from './state.svelte';
import { ACCENT_TOKENS, markAccent, markStill, startTaste, still } from './taste.svelte';
import { initialState } from './mock/data';
import { accentsFor } from './settings/accent';
import { codeFilesBelow, component, sourceOf } from './settings/source';

function stateWith(reduceMotion: boolean) {
  const s = initialState();
  s.appearance.reduceMotion = reduceMotion;
  return s;
}

afterEach(() => {
  media.current = false;
  shell.s = null;
});

describe('still', () => {
  it('is false for a person who asked for nothing, and before the state has come', () => {
    expect(still()).toBe(false);
    shell.s = stateWith(false);
    expect(still()).toBe(false);
  });

  it('is true when the browser says so (Windows has animations off)', () => {
    media.current = true;
    expect(still()).toBe(true);
    shell.s = stateWith(false);
    expect(still()).toBe(true);
  });

  it('is true when the state says so (WowOS was asked for fewer, or Windows has them off)', () => {
    shell.s = stateWith(true);
    expect(still()).toBe(true);
  });
});

describe('markStill', () => {
  // `$effect` does not run in these tests, which are drawn for the server; that startTaste calls this at every change was seen in the page.
  const marks = () => {
    const seen: [string, boolean | undefined][] = [];
    return { seen, root: { toggleAttribute: (name: string, on?: boolean) => (seen.push([name, on]), Boolean(on)) } };
  };

  it('puts data-still on the root while still() is true, and takes it off when it is not', () => {
    const { seen, root } = marks();
    shell.s = stateWith(false);
    markStill(root);
    shell.s.appearance.reduceMotion = true;
    markStill(root);
    media.current = true;
    shell.s.appearance.reduceMotion = false;
    markStill(root);
    media.current = false;
    markStill(root);
    expect(seen).toEqual([
      ['data-still', false],
      ['data-still', true],
      ['data-still', true],
      ['data-still', false],
    ]);
  });
});

describe('the accent on the root', () => {
  /** A root that remembers what was written on it, in order. */
  const root = () => {
    const written: Record<string, string> = {};
    const log: string[] = [];
    return {
      written,
      log,
      root: {
        toggleAttribute: () => false,
        style: { setProperty: (name: string, value: string) => ((written[name] = value), log.push(name)) },
      } as unknown as HTMLElement,
    };
  };
  const withAccent = (accent: string) => {
    const s = initialState();
    s.appearance.accent = accent;
    return s;
  };

  it('writes the colour and its text for each scheme, as settings/accent.ts makes them', () => {
    const { root: r, written } = root();
    shell.s = withAccent('#ffb900');
    markAccent(r);
    const made = accentsFor('#ffb900');
    expect(written[ACCENT_TOKENS.dark[0]]).toBe(made.dark.colour);
    expect(written[ACCENT_TOKENS.dark[1]]).toBe(made.dark.text);
    expect(written[ACCENT_TOKENS.light[0]]).toBe(made.light.colour);
    expect(written[ACCENT_TOKENS.light[1]]).toBe(made.light.text);
    // Gold needs a darker colour on light glass and black text on dark: the two are not the same, which is the point of having two.
    expect(made.light.colour).not.toBe(made.dark.colour);
  });

  it('writes nothing before the state has come: the stylesheet has the blue that a person who chose nothing gets', () => {
    const { root: r, log } = root();
    shell.s = null;
    markAccent(r);
    expect(log).toEqual([]);
  });

  it('does not write the same colour twice to the same root, and writes the next one when it comes', () => {
    const { root: r, log, written } = root();
    shell.s = withAccent('#0e8079');
    markAccent(r);
    markAccent(r);
    expect(log).toHaveLength(4);
    shell.s = withAccent('#cf3c35');
    markAccent(r);
    expect(log).toHaveLength(8);
    expect(written[ACCENT_TOKENS.dark[0]]).toBe('#cf3c35');
  });

  it('is on the root when startTaste returns, and not only in the microtask after: a surface is mounted straight after it', () => {
    const { root: r, log } = root();
    shell.s = withAccent('#835bd2');
    const stop = startTaste(r);
    expect(log).toHaveLength(4);
    expect(new Set(log)).toEqual(new Set([...ACCENT_TOKENS.dark, ...ACCENT_TOKENS.light]));
    stop();
  });

  it('is set in main.ts before the surface is mounted, so that nothing is drawn blue first', () => {
    const main = sourceOf('main.ts');
    const connected = main.indexOf('await connectState(bridge)');
    const started = main.indexOf('startTaste();');
    const mounted = main.indexOf('mount(Surface');
    expect(connected).toBeGreaterThan(-1);
    expect(started).toBeGreaterThan(connected);
    expect(mounted).toBeGreaterThan(started);
  });
});

describe('who reads the wish for less movement', () => {
  it('is taste.svelte.ts alone: every other file asks still()', () => {
    const files = [...codeFilesBelow('lib'), ...codeFilesBelow('surfaces')];
    // Files were found at all, and the one that may read it is among them.
    expect(files).toContain('lib/taste.svelte.ts');
    expect(files.length).toBeGreaterThan(100);
    const readers = files.filter((path) => sourceOf(path).includes('prefersReducedMotion'));
    expect(readers).toEqual(['lib/taste.svelte.ts']);
  });

  it('is asked through still() by the dock and the App Grid, which are the two that played movement of their own', () => {
    expect(component('surfaces/dock/Dock.svelte').script).toContain("import { still as keepStill } from '../../lib/taste.svelte'");
    expect(component('surfaces/dock/Dock.svelte').script).toContain('keepStill()');
    expect(component('surfaces/grid/Grid.svelte').script).toContain("import { still } from '../../lib/taste.svelte'");
  });

  it('ends the movement of stylesheets for html[data-still], as the media query does', () => {
    const css = sourceOf('app.css');
    expect(css).toMatch(/html\[data-still\] \*,[^{]*\{[^}]*animation-duration: 1ms !important[^}]*transition-duration: 1ms !important/);
  });

  it('is started once for every surface', () => {
    expect(sourceOf('main.ts')).toContain('startTaste();');
  });
});
