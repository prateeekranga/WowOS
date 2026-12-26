// What the frame of the window draws, tried by drawing it (`svelte/server`, with `location` put in as the window of the program would have it):
// which tabs there are and which is current, the heading, the page that was asked for, and the lines that say something went wrong. What the
// frame does with the keyboard is `lib/settings/close.test.ts` and the text pins of `settings.test.ts`; there is no screen here.

import type { Component } from 'svelte';
import { render } from 'svelte/server';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState } from '../../lib/mock/data';
import { PAGES, pageFile } from '../../lib/settings/pages';
import { session } from '../../lib/settings/change.svelte';
import { placesOn } from '../../lib/settings/places';
import { shell } from '../../lib/state.svelte';
import { t } from '../../lib/strings';
import type { AppInfo, ShellState } from '../../lib/types';
import Settings from './Settings.svelte';

const written = import.meta.glob<{ default: Component }>('./pages/*.svelte', { eager: true });
/** The tabs the window should have: a page that is written and has a place. */
const expected = PAGES.filter((page) => written[`./pages/${pageFile(page.id)}`] !== undefined && placesOn(page.id).length > 0);

/** The frame drawn when the program has opened it with `search` (the part of the address the section comes in). */
function draw(search = '', change: (s: ShellState) => void = () => undefined): string {
  vi.stubGlobal('location', { search });
  shell.s = initialState();
  change(shell.s);
  return render(Settings, {}).body;
}

const tabs = (html: string) => [...html.matchAll(/<button class="tab[^"]*"([^>]*)>([\s\S]*?)<\/button>/g)].map((m) => ({ attrs: m[1]!, label: m[2]!.replace(/<[^>]*>/g, '').trim() }));
const heading = (html: string) => /<h1[^>]*>([^<]*)<\/h1>/.exec(html)?.[1];

/** What `get_info` says when the settings could not be written: the line the window shows for it. */
const failedInfo: AppInfo = {
  version: '1.0.0',
  safe: false,
  mode: 'full',
  taskbar: 'hidden',
  shortcut: 'on',
  overviewShortcut: 'on',
  appShortcut: 'on',
  winKey: true,
  undo: null,
  saveFailed: true,
};

beforeEach(() => {
  session.problem = '';
  session.info = null;
});
afterEach(() => {
  shell.s = null;
  vi.unstubAllGlobals();
});

describe('the tabs', () => {
  it('are those of the pages that are written and have a place, in the order of the list, named as the page is', () => {
    expect(expected.length).toBeGreaterThanOrEqual(8);
    expect(tabs(draw()).map((tab) => tab.label)).toEqual(expected.map((page) => t(page.label)));
  });

  it('mark the page that is shown, and only that one, as the current page', () => {
    const marked = tabs(draw('?section=dock')).filter((tab) => tab.attrs.includes('aria-current="page"'));
    expect(marked.map((tab) => tab.label)).toEqual([t('settings.dock')]);
  });
});

describe('the page that is shown', () => {
  it('is the general one when the window is opened plain, and is named by the heading', () => {
    const html = draw();
    expect(heading(html)).toBe(t('settings.general'));
    expect(html).toMatch(/<h1 tabindex="-1"/);
  });

  it('is the page that was asked for by its id, or the page of the row that was asked for by its name', () => {
    expect(heading(draw('?section=dock'))).toBe(t('settings.dock'));
    expect(heading(draw('?section=bar.clockSeconds'))).toBe(t('settings.bar'));
    expect(draw('?section=dock')).toContain('data-at="dock.size"');
  });

  it('is the general one for a word that names no page and no row, and for a page that has no tab', () => {
    expect(heading(draw('?section=nothing.here'))).toBe(t('settings.general'));
    expect(heading(draw('?section=nonsense'))).toBe(t('settings.general'));
    for (const page of PAGES.filter((one) => !expected.includes(one))) expect(heading(draw(`?section=${page.id}`)), page.id).toBe(t('settings.general'));
  });

  it('is the general one for the word welcome too, until it is loaded (which a window that cannot load it keeps), and no tab of its own', () => {
    const html = draw('?surface=settings&section=welcome');
    expect(heading(html)).toBe(t('settings.general'));
    expect(tabs(html).map((tab) => tab.label)).not.toContain(t('settings.welcome'));
  });

  it('draws nothing under the heading until the state has come', () => {
    vi.stubGlobal('location', { search: '' });
    shell.s = null;
    const html = render(Settings, {}).body;
    expect(heading(html)).toBe(t('settings.general'));
    expect(html).not.toContain('data-at=');
  });
});

describe('the field above the tabs and the foot of the page', () => {
  it('has the find field above the tabs, named, with no results standing while nothing is typed', () => {
    const html = draw();
    expect(html.indexOf('role="search"')).toBeGreaterThan(-1);
    expect(html.indexOf('role="search"')).toBeLessThan(html.indexOf('<nav'));
    expect(html).toMatch(/<input[^>]*role="combobox"[^>]*aria-label="Find a setting"/);
    expect(html).not.toContain('role="listbox"');
    expect(html).not.toContain('class="nothing');
  });

  it('keeps the line that says how many results there are on the page, empty, before anything is typed', () => {
    expect(draw()).toMatch(/<div class="sr-only[^"]*" role="status"><\/div>/);
  });

  it('has Reset This Page under a page that has settings, and none under the pages that have only what a reset leaves alone', () => {
    expect(draw('?section=dock')).toContain('Reset This Page');
    expect(draw('?section=bar')).toContain('Reset This Page');
    expect(draw('?section=corners')).toContain('Reset This Page');
    expect(draw('?section=general')).not.toContain('Reset This Page');
    expect(draw('?section=about')).not.toContain('Reset This Page');
  });

  it('has the line for Undo under every page, empty while there is nothing to take back', () => {
    for (const page of ['general', 'dock', 'about']) expect(draw(`?section=${page}`), page).toMatch(/<p class="undo[^"]*" role="status">(<!--[^>]*-->)*<\/p>/);
  });

  it('says what was reset, with Undo, under whichever page is shown, once get_info says there is something to take back', () => {
    session.info = { ...failedInfo, saveFailed: false, undo: { what: 'reset', names: ['bar.height'] } };
    for (const page of ['general', 'dock']) expect(draw(`?section=${page}`), page).toContain('Menu Bar was reset.');
  });

  it('shows the page for a word that names a row of it, with the row there (the row is lit by what runs in the window)', () => {
    const html = draw('?section=dock.size');
    expect(heading(html)).toBe(t('settings.dock'));
    expect(html).toContain('data-at="dock.size"');
  });

  it('shows a row that is there only while Custom is chosen when it is, and the row that holds it when it is not', () => {
    const custom = draw('?section=dock.magnifyScale', (s) => {
      s.settings.dock.magnifyScale = 1.5;
    });
    expect(heading(custom)).toBe(t('settings.dock'));
    expect(custom).toContain('data-at="dock.magnifyScale"');
    const preset = draw('?section=dock.magnifyScale');
    expect(heading(preset)).toBe(t('settings.dock'));
    expect(preset).not.toContain('data-at="dock.magnifyScale"');
    expect(preset).toContain('data-at="dock.magnify"');
  });
});

describe('the lines that say something went wrong', () => {
  const failed = failedInfo;

  it('are not there while nothing has gone wrong', () => {
    expect(draw()).not.toContain('role="alert"');
  });

  it('shows the refusal of the core as an alert, in its own words', () => {
    session.problem = 'The core refused that.';
    expect(draw()).toMatch(/<p class="problem[^"]*" role="alert">The core refused that\.<\/p>/);
  });

  it('shows that the settings could not be saved as an alert', () => {
    session.info = failed;
    expect(draw()).toMatch(/<p class="problem[^"]*" role="alert">[^<]*could not be saved yet/);
  });

  it('shows both when both are so', () => {
    session.info = failed;
    session.problem = 'Refused.';
    expect(draw().match(/role="alert"/g)).toHaveLength(2);
  });
});
