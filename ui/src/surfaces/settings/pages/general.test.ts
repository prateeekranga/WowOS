// The two buttons for a settings file on the page General, drawn with `svelte/server` (no screen, no `$effect`): that each has its row in the index, that
// each asks for the one thing it is called, and that the line for what came of it is on the page before anything is put into it, so that it is announced.
// What the line says for each answer is held by `lib/settings/file.test.ts`; what the window of Windows and the page do together is seen in a browser.

import type { Component } from 'svelte';
import { render } from 'svelte/server';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState } from '../../../lib/mock/data';
import { findPlaces } from '../../../lib/settings/find';
import { placeOf, placesOn } from '../../../lib/settings/places';
import { shell } from '../../../lib/state.svelte';
import { t } from '../../../lib/strings';

type Given = Record<string, unknown>;
const buttons: Given[] = [];
const asked: string[] = [];

vi.mock('../../../lib/settings/file', async (original) => {
  const real = await original<typeof import('../../../lib/settings/file')>();
  return {
    ...real,
    saveSettings: () => (asked.push('save'), Promise.resolve({ did: 'saved' })),
    loadSettings: () => (asked.push('load'), Promise.resolve({ did: 'cancelled' })),
  };
});
vi.mock('../parts/OpenButton.svelte', () => ({ default: (_out: unknown, own: Given) => void buttons.push(own) }));

import General from './General.svelte';

function draw(): string {
  const s = initialState();
  shell.s = s;
  return render(General as unknown as Component<Record<string, unknown>>, { props: { s, info: null } }).body;
}
const button = (at: string) => buttons.findLast((one) => one.at === at)!;

beforeEach(() => {
  buttons.length = 0;
  asked.length = 0;
});
afterEach(() => {
  shell.s = null;
});

describe('the buttons for a settings file', () => {
  it('have a place in the index each, with their words, and are drawn on the page', () => {
    draw();
    for (const name of ['general.saveSettings', 'general.loadSettings']) {
      expect(placesOn('general'), name).toContain(name);
      expect(button(name), name).toBeDefined();
      expect(button(name)!.disabled, name).toBe(false);
    }
    expect(t(placeOf('general.saveSettings')!.title)).toBe('Save Settings');
    expect(t(placeOf('general.loadSettings')!.title)).toBe('Load Settings');
    expect(button('general.saveSettings')!.text).toBe('settings.file.save.button');
    expect(button('general.loadSettings')!.text).toBe('settings.file.load.button');
  });

  it('ask for the one thing each is called, and nothing else', async () => {
    draw();
    (button('general.saveSettings')!.run as () => void)();
    await Promise.resolve();
    (button('general.loadSettings')!.run as () => void)();
    await Promise.resolve();
    expect(asked).toEqual(['save', 'load']);
  });

  it('are on the page before anything has been said of them, with the line for the answer already there', () => {
    const body = draw();
    expect(body).toContain('<div role="status"><!--[-1--><!--]--></div>');
    expect(body).not.toContain(t('settings.file.saved'));
  });
});

describe('finding the buttons', () => {
  const found = (text: string) => findPlaces(text, initialState(), null).map((one) => one.name);

  it.each([
    ['save settings', 'general.saveSettings'],
    ['export settings', 'general.saveSettings'],
    ['backup', 'general.saveSettings'],
    ['load settings', 'general.loadSettings'],
    ['import settings', 'general.loadSettings'],
    ['restore from a file', 'general.loadSettings'],
  ])('answers "%s" with the row %s among the first three', (text, name) => {
    expect(found(text).slice(0, 3), text).toContain(name);
  });

  it('finds the styles by the names of the six, and the tick and Undo of the styles by what they do', () => {
    for (const word of ['clear day', 'ink', 'paper', 'quiet', 'large', 'as it comes']) expect(found(word).slice(0, 3), word).toContain('appearance.styles');
    expect(found('style').slice(0, 3)).toContain('appearance.styles');
    expect(found('also change the wallpaper').slice(0, 3)).toContain('appearance.styleWallpaper');
    expect(found('take the style back').slice(0, 3)).toContain('appearance.styleUndo');
  });
});
