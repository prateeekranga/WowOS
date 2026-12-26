// The index and the window must say the same: every setting of the table has a place (or has no
// row on purpose, with a reason), every place has a row on its page and every row a place, every text exists, and the words and ranges that
// a row offers are those of the table. The pages are drawn with `svelte/server`, which runs no `$effect` and needs no screen.

import { render } from 'svelte/server';
import { afterEach, describe, expect, it } from 'vitest';
import { initialState } from '../mock/data';
import { shell } from '../state.svelte';
import { t } from '../strings';
import type { AppInfo, ShellState } from '../types';
import { session } from './change.svelte';
import { component, svelteFilesBelow } from './source';
import { PAGES, pageFile, type PageId, type PageProps } from './pages';
import { allPlaces, here, noRow, noteOf, placeOf, placesOn, whyOff } from './places';
import { namesOn } from './reset';
import { places as about } from './places/about';
import { places as appearance } from './places/appearance';
import { places as bar } from './places/bar';
import { places as corners } from './places/corners';
import { places as dock } from './places/dock';
import { places as general } from './places/general';
import { places as grid } from './places/grid';
import { places as hub } from './places/hub';
import { places as search } from './places/search';
import { places as shortcuts } from './places/shortcuts';
import { places as wallpaper } from './places/wallpaper';
import { entryOf, settingsTable, wordsOf } from './table';
import type { Component } from 'svelte';

const pageModules = import.meta.glob<{ default: Component<PageProps> }>('../../surfaces/settings/pages/*.svelte', { eager: true });
const { default: Foot } = Object.values(import.meta.glob<{ default: Component<PageProps & { page: PageId }> }>('../../surfaces/settings/parts/Foot.svelte', { eager: true }))[0]!;
const pageOf = (id: PageId) => pageModules[`../../surfaces/settings/pages/${pageFile(id)}`]?.default;

const info = (over: Partial<AppInfo> = {}): AppInfo => ({
  version: '1.0.0',
  safe: false,
  mode: 'full',
  taskbar: 'hidden',
  shortcut: 'on',
  overviewShortcut: 'on',
  appShortcut: 'on',
  winKey: true,
  undo: null,
  ...over,
});

/** Every row that can be missing is there, with WowOS drawing the wallpaper (which brings Another One and Previous One) and Custom magnification (the two sliders). */
function full(): ShellState {
  const s = initialState();
  s.displays = [...s.displays, { ...s.displays[0]!, id: 'second', primary: false }];
  s.settings.dock.magnify = true;
  s.settings.dock.magnifyScale = 1.5;
  s.settings.dock.magnifyReach = 2.4;
  s.settings.wallpaper.source = 'drawn';
  return s;
}
/** The wallpaper is the slideshow of the person's own folder, which brings how often, in what order and how it fits in place of Another One and Previous One. */
function folder(): ShellState {
  const s = full();
  s.settings.wallpaper.source = 'folder';
  return s;
}
/** Each of them is missing. */
function bare(): ShellState {
  const s = initialState();
  s.displays = s.displays.slice(0, 1);
  s.settings.dock.magnify = false;
  return s;
}

/** The markup of a page as the window shows it: the page and its foot, which has a place of its own on every page with something to reset. */
function markup(id: PageId, s: ShellState, i: AppInfo): string {
  const Page = pageOf(id);
  if (!Page) throw new Error(`no page ${id}`);
  shell.s = s;
  return render(Page, { props: { s, info: i } }).body + render(Foot, { props: { page: id, s, info: i } }).body;
}

/** The names a page draws a row or a control for, from its markup. */
function drawn(id: PageId, s: ShellState, i: AppInfo): string[] {
  return [...markup(id, s, i).matchAll(/data-at="([^"]+)"/g)].map((m) => m[1]!);
}

afterEach(() => {
  shell.s = null;
});

/** Whether two names differ by one letter put in, left out or changed. */
function oneLetterApart(a: string, b: string): boolean {
  if (a === b || Math.abs(a.length - b.length) > 1) return false;
  let at = 0;
  while (at < a.length && at < b.length && a[at] === b[at]) at++;
  if (a.length === b.length) return a.slice(at + 1) === b.slice(at + 1);
  const [long, short] = a.length > b.length ? [a, b] : [b, a];
  return long.slice(at + 1) === short.slice(at);
}

describe('the table and the index', () => {
  const placed = new Set(allPlaces().map(([name]) => name));

  it('has a place for every setting, unless the setting has no row for a reason', () => {
    for (const entry of settingsTable) {
      const where = [placed.has(entry.name) ? 'place' : '', entry.name in noRow ? 'no row' : ''].filter(Boolean);
      expect(where, `${entry.name} must have a place or be in noRow, and not both`).toHaveLength(1);
    }
  });

  it('gives a reason in plain words for each setting that has no row, and names only settings of the table', () => {
    for (const [name, why] of Object.entries(noRow)) {
      expect(entryOf(name), name).toBeDefined();
      expect(why.length, name).toBeGreaterThan(30);
    }
  });

  it('keeps each name in one places file only: a name written twice would silently replace the first', () => {
    const files = [about, appearance, bar, corners, dock, general, grid, hub, search, shortcuts, wallpaper];
    const resets = allPlaces().filter(([name]) => name.endsWith('.reset'));
    expect(files.reduce((sum, one) => sum + Object.keys(one).length, 0) + resets.length).toBe(allPlaces().length);
  });

  it('has a place for Reset This Page on each page with a setting that a reset puts back, and on no other', () => {
    const wanted = PAGES.filter((page) => namesOn(page.id).length > 0).map((page) => `${page.id}.reset`);
    expect(wanted.length).toBeGreaterThan(5);
    expect(allPlaces().map(([name]) => name).filter((name) => name.endsWith('.reset'))).toEqual(wanted);
    // It is no setting, so a reset never names it to the core.
    for (const page of PAGES) expect(namesOn(page.id), page.id).not.toContain(`${page.id}.reset`);
  });

  it('has a page for the place of every row, and the page is one of the list', () => {
    for (const [name, place] of allPlaces()) expect(PAGES.map((page) => page.id), name).toContain(place.page);
  });

  it('names a row with letters, digits and dots, as open_settings lets one through', () => {
    for (const [name] of allPlaces()) expect(name).toMatch(/^[A-Za-z][A-Za-z0-9]*(\.[A-Za-z0-9]+)+$/);
  });

  it('sees a mistaken spelling of a name, and not a name of its own', () => {
    expect(oneLetterApart('dock.sise', 'dock.size')).toBe(true);
    expect(oneLetterApart('dock.siz', 'dock.size')).toBe(true);
    expect(oneLetterApart('dock.sizee', 'dock.size')).toBe(true);
    expect(oneLetterApart('wallpaper.restore', 'wallpaper.design')).toBe(false);
    expect(oneLetterApart('dock.size', 'dock.size')).toBe(false);
  });

  it('keeps a row that is no setting of the table out of the table: its name is no setting and not one letter from one, which would be a typo', () => {
    // Any area may have rows of its own that are no setting (a button, a line of Windows' own): `wallpaper.restore`, `hub.status`. What a name must
    // not be is a mistaken spelling of a setting, which would silently draw a row that writes nothing.
    const settings = settingsTable.map((entry) => entry.name);
    for (const [name] of allPlaces()) {
      if (entryOf(name) !== undefined) continue;
      expect(
        settings.filter((own) => oneLetterApart(name, own)),
        `${name} is no setting of the table, but is one letter from`,
      ).toEqual([]);
    }
  });
});

describe('every text a place needs exists', () => {
  const states = (['left', 'bottom', 'right'] as const).map((position) => {
    const s = full();
    s.settings.dock.position = position;
    return s;
  });

  it('has a title, a note and a list of other words, and a name for each word', () => {
    for (const [name, place] of allPlaces()) {
      for (const key of [place.title, place.also, ...Object.values(place.choices ?? {}), ...states.map((s) => noteOf(place, s))]) {
        if (key === undefined) continue;
        expect(t(key), `${name}: ${key}`).not.toBe(key);
        expect(t(key).trim().length, `${name}: ${key}`).toBeGreaterThan(1);
      }
    }
  });

  it('has the note of the taskbar that is kept, which says nothing of the 20 seconds that are behind the person', () => {
    const kept = full();
    kept.settings.general.inPlace = true;
    const place = placeOf('general.inPlace')!;
    expect(noteOf(place, kept)).toBe('settings.inPlace.noteKept');
    expect(noteOf(place, full())).toBe('settings.inPlace.note');
    expect(t('settings.inPlace.noteKept')).not.toMatch(/20 seconds/);
    expect(t('settings.inPlace.note')).toMatch(/20 seconds/);
  });

  it('says of the Windows key, in the note of a plain start, only what is switched on, and where the taskbar is found again', () => {
    for (const winKey of [true, false]) {
      const s = full();
      Object.assign(s.settings.search, { winKey });
      const note = t(noteOf(placeOf('general.hideTaskbar')!, s)!);
      expect(note.includes('the Windows key opens Search')).toBe(winKey);
      expect(note).toContain('The taskbar comes back when you switch this off or quit. To see it for a moment, use the menu at the top left.');
      expect(note).not.toContain('20 seconds');
    }
  });

  it('says of the Windows key, beside the taskbar, only what is switched on', () => {
    for (const [winKey, inPlace] of [[true, true], [true, false], [false, true], [false, false]] as const) {
      const s = full();
      Object.assign(s.settings.general, { inPlace });
      Object.assign(s.settings.search, { winKey });
      const note = t(noteOf(placeOf('general.inPlace')!, s)!);
      expect(note.includes('the Windows key opens Search')).toBe(winKey);
      expect(note.includes('20 seconds')).toBe(!inPlace);
      expect(note).toContain('The taskbar comes back when you switch this off or quit.');
    }
  });

  it('has the texts the parts speak with, which belong to no row', () => {
    for (const key of ['move', 'hint', 'moved', 'shown', 'hidden'] as const) {
      expect(t(`settings.arrange.${key}`)).not.toBe(`settings.arrange.${key}`);
    }
  });
});

describe('words and ranges come from the table', () => {
  it('offers, in a row of words, the words of the table and no others', () => {
    for (const [name, place] of allPlaces()) {
      if (!place.choices) continue;
      const entry = entryOf(name);
      // One word of several (a look), or a list that the person puts together of them (what the Control Hub shows).
      expect(['word', 'list'], name).toContain(entry?.type);
      expect(Object.keys(place.choices).sort(), name).toEqual([...wordsOf(name)].sort());
    }
  });

  it('draws a slider inside the range the core accepts', () => {
    const pages = svelteFilesBelow('surfaces/settings/pages');
    let seen = 0;
    for (const path of pages) {
      for (const m of component(path).markup.matchAll(/<Slide at="([^"]+)"([^>]*)>/g)) {
        const entry = entryOf(m[1]!);
        expect(entry, m[1]).toBeDefined();
        const min = /min=\{([\d.]+)\}/.exec(m[2]!)?.[1];
        const max = /max=\{([\d.]+)\}/.exec(m[2]!)?.[1];
        if (min !== undefined) expect(Number(min), `${m[1]} min`).toBeGreaterThanOrEqual(entry!.min ?? -Infinity);
        if (max !== undefined) expect(Number(max), `${m[1]} max`).toBeLessThanOrEqual(entry!.max ?? Infinity);
        seen++;
      }
    }
    expect(seen).toBeGreaterThanOrEqual(3);
  });

  it('writes no range or word of the table into a place or a page', () => {
    for (const path of svelteFilesBelow('surfaces/settings/pages')) {
      // A bound given to Slide is allowed (a page may offer less); a whole `words={[...]}` is the page's choice and is checked against the table.
      for (const m of component(path).markup.matchAll(/<(\w+) at="([^"]+)"[^>]*words=\{\[([^\]]*)\]\}/g)) {
        const given = [...m[3]!.matchAll(/'([^']+)'/g)].map((word) => word[1]!);
        for (const word of given) expect(wordsOf(m[2]!), `${m[2]}: ${word}`).toContain(word);
      }
    }
  });
});

describe('the pages and the places say the same', () => {
  const written = PAGES.filter((page) => pageOf(page.id) !== undefined).map((page) => page.id);

  it('has a page for each place, and a place for each page that is drawn (a page with no place has no tab)', () => {
    for (const page of PAGES) {
      if (placesOn(page.id).length > 0) expect(written, page.id).toContain(page.id);
    }
    expect(written).toEqual(expect.arrayContaining(['general', 'appearance', 'bar', 'dock', 'grid', 'search', 'corners', 'shortcuts', 'about']));
  });

  const states = [
    { name: 'every optional row there', s: full, i: () => info() },
    { name: 'every optional row away', s: bare, i: () => info({ mode: 'safe', safe: true }) },
    { name: 'a start beside the taskbar, which has the switch with a trial', s: full, i: () => info({ mode: 'beside', taskbar: 'shown' }) },
    { name: 'the slideshow of the person\'s own folder on the desktop', s: folder, i: () => info() },
  ];
  for (const state of states) {
    it(`draws exactly the rows of the places of its page, with ${state.name}`, () => {
      for (const id of written) {
        const s = state.s();
        const i = state.i();
        const rows = drawn(id, s, i);
        const wanted = placesOn(id).filter((name) => here(name, s, i));
        expect(new Set(rows), id).toEqual(new Set(wanted));
        // A row is drawn once: its name would otherwise be on the page twice (the id of its words too).
        expect(rows.length, id).toBe(new Set(rows).size);
      }
    });
  }

  it('has one switch for the taskbar in each start that touches it, and none in safe mode: never both, never neither', () => {
    const rows = (mode: AppInfo['mode']) => drawn('general', full(), info({ mode, safe: mode === 'safe' })).filter((name) => /^general\.(hideTaskbar|inPlace)$/.test(name));
    expect(rows('full')).toEqual(['general.hideTaskbar']);
    expect(rows('beside')).toEqual(['general.inPlace']);
    expect(rows('safe')).toEqual([]);
    // Both are called the same, which a person who looks for it by name finds in whichever start they are in.
    expect(t(placeOf('general.inPlace')!.title)).toBe(t(placeOf('general.hideTaskbar')!.title));
  });

  it('draws a row whose place has a note with that note, and gives each row its title', () => {
    for (const id of written) {
      const s = full();
      shell.s = s;
      const body = markup(id, s, info());
      for (const name of placesOn(id)) {
        const place = placeOf(name)!;
        if (!here(name, s, info())) continue;
        expect(body, `${id}: ${name}`).toContain(t(place.title).replace(/&/g, '&amp;'));
        const note = noteOf(place, s);
        if (note) expect(body, `${id}: ${name} note`).toContain(t(note).replace(/&/g, '&amp;'));
      }
    }
  });
});

describe('the Windows key on the Search page', () => {
  const asideAbout = (i: AppInfo) => markup('search', full(), i).includes(t('settings.winKey.needsTaskbar'));

  it('says that it opens Start while the taskbar is showing, in either start, and says it no longer while the taskbar is away', () => {
    const leftAlone = (i: AppInfo) => markup('search', full(), i).includes(t('settings.winKey.leftAlone'));
    for (const mode of ['beside', 'full'] as const) {
      for (const taskbar of ['shown', 'for-now'] as const) expect([asideAbout(info({ mode, taskbar })), leftAlone(info({ mode, taskbar }))], `${mode}, ${taskbar}`).toEqual([true, false]);
      // Left alone for a reason, it is not told to switch on what is on already.
      expect([asideAbout(info({ mode, taskbar: 'ghost' })), leftAlone(info({ mode, taskbar: 'ghost' }))], mode).toEqual([false, true]);
    }
    expect(leftAlone(info({ mode: 'full', taskbar: 'hidden' }))).toBe(false);
    // The taskbar away for the 20 seconds of the trial, or kept away: the key opens Search.
    expect(asideAbout(info({ mode: 'beside', taskbar: 'hidden', trialLeft: 12 }))).toBe(false);
    expect(asideAbout(info({ mode: 'beside', taskbar: 'hidden' }))).toBe(false);
  });

  it('says nothing of it in safe mode, which has no such switch, and has the switch in the other two starts', () => {
    expect(asideAbout(info({ mode: 'safe', safe: true, taskbar: 'shown' }))).toBe(false);
    for (const mode of ['beside', 'full'] as const) expect(markup('search', full(), info({ mode })), mode).toContain('data-at="search.winKey"');
    expect(markup('search', full(), info({ mode: 'safe', safe: true }))).not.toContain('data-at="search.winKey"');
  });
});

describe('what the pages promise of the Windows taskbar while WowOS has taken its place', () => {
  const version = (i: AppInfo) =>
    /data-at="about\.version"[^>]*>([\s\S]*?)<\/p>/.exec(markup('about', full(), i))?.[1]?.replace(/<[^>]*>|<!--[\s\S]*?-->/g, '').replace(/\s+/g, ' ').trim();

  it('says on the About page that WowOS is beside the taskbar only while the taskbar is there', () => {
    expect(version(info({ mode: 'beside', taskbar: 'shown' }))).toBe(`Version 1.0.0 · ${t('settings.beside')}`);
    // Left alone for a reason it is there, so the words stay.
    expect(version(info({ mode: 'beside', taskbar: 'not-at-bottom' }))).toContain(t('settings.beside'));
    // Away for the 20 seconds of the trial, and kept away.
    expect(version(info({ mode: 'beside', taskbar: 'hidden', trialLeft: 9 }))).toBe('Version 1.0.0');
    expect(version(info({ mode: 'beside', taskbar: 'hidden', trialLeft: null }))).toBe('Version 1.0.0');
    expect(version(info({ mode: 'safe', safe: true, taskbar: 'shown' }))).toBe(`Version 1.0.0 · ${t('settings.safe')}`);
    // A plain start is beside it too while that is switched off, and where it was left alone.
    expect(version(info({ mode: 'full', taskbar: 'hidden' }))).toBe('Version 1.0.0');
    for (const taskbar of ['shown', 'for-now', 'unwatched'] as const) expect(version(info({ mode: 'full', taskbar })), taskbar).toBe(`Version 1.0.0 · ${t('settings.beside')}`);
  });

  it('does not say in the note of the sign-in row, which stands above the switch that takes the taskbar away, how WowOS starts', () => {
    expect(t('settings.startAtLogin.note')).not.toMatch(/beside|normal mode|usual mode|taskbar/i);
    const kept = full();
    kept.settings.general.inPlace = true;
    for (const [s, i] of [
      [kept, info({ mode: 'beside', taskbar: 'hidden', trialLeft: null })],
      [full(), info({ mode: 'beside', taskbar: 'hidden', trialLeft: 17 })],
    ] as const) {
      const body = markup('general', s, i);
      expect(body).toContain(t('settings.startAtLogin.note'));
      expect(body).not.toMatch(/beside|normal mode/i);
    }
  });
});

describe('a row that cannot be used now says why', () => {
  /** For each row that can be dimmed: what puts the usual state into it, and what takes it out. */
  const dimmedBy: Record<string, { dim: (s: ShellState) => void; use: (s: ShellState) => void }> = {
    'dock.edgeGap': { dim: (s) => (s.settings.dock.shelf = 'edge'), use: (s) => (s.settings.dock.shelf = 'free') },
    'dock.roundness': { dim: (s) => (s.settings.dock.shelf = 'none'), use: (s) => (s.settings.dock.shelf = 'free') },
    'dock.showDelay': { dim: (s) => (s.settings.dock.autoHide = 'never'), use: (s) => (s.settings.dock.autoHide = 'always') },
    'dock.hideDelay': { dim: (s) => (s.settings.dock.autoHide = 'never'), use: (s) => (s.settings.dock.autoHide = 'covered') },
    'dock.markColor': { dim: (s) => (s.settings.dock.showRunningDots = false), use: (s) => (s.settings.dock.showRunningDots = true) },
    'bar.batteryPercent': { dim: (s) => (s.settings.bar.items = ['hub']), use: (s) => (s.settings.bar.items = ['battery', 'hub']) },
    'bar.clockForm': { dim: (s) => (s.settings.bar.clockDate = false), use: (s) => (s.settings.bar.clockDate = true) },
    'bar.clockStacked': { dim: (s) => (s.settings.bar.height = 22), use: (s) => ((s.settings.bar.height = 28), (s.settings.bar.clockDate = true)) },
    'search.webEngine': { dim: (s) => (s.settings.search.web = false), use: (s) => (s.settings.search.web = true) },
    'search.webAddress': {
      dim: (s) => ((s.settings.search.webEngine = 'own'), (s.settings.search.web = false)),
      use: (s) => ((s.settings.search.webEngine = 'own'), (s.settings.search.web = true)),
    },
    'search.forget': { dim: (s) => (s.settings.search.learn = false), use: (s) => (s.settings.search.learn = true) },
    'search.start': { dim: (s) => (s.settings.search.learn = false), use: (s) => (s.settings.search.learn = true) },
    'appGrid.darkness': { dim: (s) => (s.settings.appGrid.background = 'plain'), use: (s) => (s.settings.appGrid.background = 'wallpaper') },
    // Only asked of a person with several displays, and not meant for a folder, which Windows shows by itself. (The rows that are for the drawn pictures
    // or for the folder are not dimmed: they are not there until their source is, and Find leads to the row that brings it.)
    'wallpaper.displays': {
      dim: (s) => ((s.displays = [...s.displays, { ...s.displays[0]!, id: 'second', primary: false }]), (s.settings.wallpaper.source = 'folder')),
      use: (s) => (s.settings.wallpaper.source = 'drawn'),
    },
  };

  it('is a row of the list below, and each row of the list is one that can be dimmed', () => {
    const can = allPlaces().filter(([, place]) => place.off !== undefined).map(([name]) => name);
    expect(can.sort()).toEqual(Object.keys(dimmedBy).sort());
  });

  for (const [name, how] of Object.entries(dimmedBy)) {
    it(`gives a reason for ${name} while it is dimmed, in words, drawn on its page, and none once it can be used`, () => {
      const place = placeOf(name)!;
      const dimmed = initialState();
      how.dim(dimmed);
      const key = whyOff(place, dimmed);
      expect(key, name).toBeDefined();
      expect(t(key!), name).not.toBe(key);
      expect(t(key!).length, name).toBeGreaterThan(25);
      // A reason that only says no leaves a person stuck: it names what to switch on, choose or turn on (but for several displays on a folder, where
      // Windows does it all by itself and there is nothing to do).
      if (name !== 'wallpaper.displays') expect(t(key!), name).toMatch(/\b(Choose|Switch|Turn|Show|Make)\b/);
      // The reason is the note of the row while it lasts, and the row is still drawn (finding it would else lead nowhere).
      expect(noteOf(place, dimmed), name).toBe(key);
      expect(here(name, dimmed, info()), name).toBe(true);
      expect(markup(place.page, dimmed, info())).toContain(t(key!).replace(/&/g, '&amp;').replace(/"/g, '&quot;'));
      const free = initialState();
      how.use(free);
      expect(whyOff(place, free), name).toBeUndefined();
      expect(markup(place.page, free, info())).not.toContain(t(key!).replace(/&/g, '&amp;').replace(/"/g, '&quot;'));
    });
  }
});

describe('the pages speak to assistive technology', () => {
  /** Every state a page has a different row or note for: the rows there or away, the taskbar left alone, a shortcut taken, safe mode. */
  const states: { name: string; s: () => ShellState; i: () => AppInfo }[] = [
    { name: 'every optional row there', s: full, i: () => info() },
    { name: 'every optional row away', s: bare, i: () => info({ mode: 'safe', safe: true }) },
    {
      name: 'the taskbar left alone, and the shortcuts taken',
      s: () => {
        const s = full();
        s.settings.general.hideTaskbar = true;
        return s;
      },
      i: () => info({ taskbar: 'ghost', shortcut: 'taken', overviewShortcut: 'taken', appShortcut: 'taken' }),
    },
    // Beside the taskbar: the question of the trial takes the place of the row's note, so nothing may point at that note while it is up.
    { name: 'beside the taskbar, with the question of the trial up', s: full, i: () => info({ mode: 'beside', taskbar: 'hidden', trialLeft: 17 }) },
    {
      name: 'beside the taskbar, with it kept away',
      s: () => {
        const s = full();
        s.settings.general.inPlace = true;
        return s;
      },
      i: () => info({ mode: 'beside', taskbar: 'hidden', trialLeft: null }),
    },
    { name: 'beside the taskbar, with a trial that was turned down', s: full, i: () => info({ mode: 'beside', taskbar: 'not-at-bottom', trialLeft: null }) },
  ];
  const html = (id: PageId, s: ShellState, i: AppInfo) => {
    shell.s = s;
    return render(pageOf(id)!, { props: { s, info: i } }).body;
  };
  const written = PAGES.filter((page) => pageOf(page.id) !== undefined).map((page) => page.id);

  for (const state of states) {
    it(`points only at texts that are on the page, with ${state.name}`, () => {
      for (const id of written) {
        const body = html(id, state.s(), state.i());
        const ids = new Set([...body.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]!));
        const pointed = [...body.matchAll(/aria-(?:labelledby|describedby)="([^"]*)"/g)].flatMap((m) => m[1]!.split(/\s+/).filter(Boolean));
        for (const target of pointed) expect(ids.has(target), `${id}: points at "${target}", which is not on the page`).toBe(true);
      }
    });
  }

  it('names the title of each row so that what points at it finds it (a button that only says Open, a group of words)', () => {
    const body = html('general', full(), info());
    expect(body).toContain('id="row-general-windowsSettings"');
    expect(body).toContain('aria-labelledby="row-general-windowsSettings-do row-general-windowsSettings"');
    expect(html('dock', full(), info())).toContain('id="row-dock-position"');
  });

  const containers: [PageId, string][] = [
    ['general', 'taskbar-status'],
    ['search', 'shortcut-status'],
    ['shortcuts', 'overview-status'],
  ];

  it('has the status containers on the page whether or not they hold anything, which is what lets what is put into them be announced', () => {
    for (const [id, container] of containers) {
      for (const state of states) {
        // In safe mode the taskbar is not touched: the row has no switch, so there is nothing for its container to say about.
        if (container === 'taskbar-status' && state.i().safe) continue;
        expect(html(id, state.s(), state.i()), `${id} with ${state.name}`).toContain(`id="${container}" role="status"`);
      }
    }
  });

  /** What a status container holds, as the words a screen reader says. */
  const said = (body: string, container: string) =>
    new RegExp(`id="${container}" role="status">([\\s\\S]*?)</div>`).exec(body)?.[1]?.replace(/<[^>]*>|<!--[\s\S]*?-->/g, '').trim();

  it('says the question of the taskbar\'s trial aloud through the container that stood there, and gives the buttons the question as their description', () => {
    const asking = html('general', full(), info({ mode: 'beside', taskbar: 'hidden', trialLeft: 17 }));
    expect(said(asking, 'taskbar-status')).toBe(t('settings.inPlace.question'));
    // What is seen is not read a second time where it stands.
    expect(asking).toMatch(/class="ask[^"]*" aria-hidden="true"/);
    expect(asking).toMatch(/aria-describedby="taskbar-status"[^>]*>\s*(<!---->)?\s*Put It Back/);
    expect(said(html('general', full(), info({ mode: 'beside', taskbar: 'shown' })), 'taskbar-status')).toBe('');
  });

  it('keeps the reason of a trial that was turned down in the container, whatever the switch says, and nothing when the taskbar was not asked for', () => {
    // The switch of a plain start (`general.hideTaskbar`) is on in the settings as they come and says nothing beside the taskbar: off or on, the reason stands.
    const off = full();
    off.settings.general.hideTaskbar = false;
    for (const settings of [full(), off]) {
      for (const taskbar of ['not-at-bottom', 'no-taskbar', 'no-record', 'no-guard', 'unwatched', 'auto-hide', 'ghost'] as const) {
        const reason = said(html('general', settings, info({ mode: 'beside', taskbar })), 'taskbar-status');
        const label = `${taskbar} with the switch of a plain start ${settings.settings.general.hideTaskbar ? 'on' : 'off'}`;
        expect(reason?.length, label).toBeGreaterThan(20);
      }
    }
    expect(said(html('general', full(), info({ mode: 'beside', taskbar: 'hidden' })), 'taskbar-status')).toBe('');
    // Shown for now from the logo menu, the switch stays on: the line says why the taskbar is there all the same, and that it goes again.
    for (const mode of ['full', 'beside'] as const) expect(said(html('general', full(), info({ mode, taskbar: 'for-now' })), 'taskbar-status'), mode).toContain(t('settings.taskbar.forNow'));
    expect(said(html('general', off, info({ mode: 'full', taskbar: 'ghost' })), 'taskbar-status'), 'a plain start says it only while its setting asks').toBe('');
  });

  it('takes the reason away while the person tries again, so that the same one is announced again when it comes again', () => {
    const reason = () => said(html('general', full(), info({ mode: 'beside', taskbar: 'not-at-bottom' })), 'taskbar-status');
    const first = reason();
    expect(first?.length).toBeGreaterThan(20);
    session.starting = true;
    try {
      expect(reason()).toBe('');
    } finally {
      session.starting = false;
    }
    expect(reason()).toBe(first);
  });

  it('puts the reason into the container when there is one: the taskbar that was left alone, a shortcut that is taken', () => {
    const left = full();
    left.settings.general.hideTaskbar = true;
    const body = html('general', left, info({ taskbar: 'ghost' }));
    expect(/id="taskbar-status" role="status">([\s\S]*?)<\/div>/.exec(body)?.[1]?.replace(/<[^>]*>|<!--[\s\S]*?-->/g, '').trim().length).toBeGreaterThan(20);
    const quiet = html('general', full(), info());
    expect(/id="taskbar-status" role="status">([\s\S]*?)<\/div>/.exec(quiet)?.[1]?.replace(/<[^>]*>|<!--[\s\S]*?-->/g, '').trim()).toBe('');
    const taken = html('search', full(), info({ shortcut: 'taken' }));
    expect(/id="shortcut-status" role="status">([\s\S]*?)<\/div>/.exec(taken)?.[1]?.replace(/<[^>]*>|<!--[\s\S]*?-->/g, '').trim().length).toBeGreaterThan(20);
  });
});
