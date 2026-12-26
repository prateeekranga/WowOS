import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { initialState } from '../mock/data';
import type { AppInfo } from '../types';
import { LEAST_TEXT, loadFinder, MOST_SETTINGS } from './own';
import { searchParts, type SearchContext } from './sources';
import { whatOf } from './used';

const info: AppInfo = {
  version: '1.0.0',
  safe: false,
  mode: 'full',
  taskbar: 'hidden',
  shortcut: 'on',
  overviewShortcut: 'on',
  appShortcut: 'on',
  winKey: true,
  undo: null,
};

describe('the settings that answer a text', () => {
  it('are found by the index of the Settings window, with the page and the words of the row', async () => {
    const find = await loadFinder();
    const found = find('clock seconds', initialState(), info);
    expect(found[0]).toMatchObject({ name: 'bar.clockSeconds', page: 'Menu Bar' });
    expect(found[0]!.title.length).toBeGreaterThan(3);
  });

  it('find the symbols of the menu bar by the words a person has for them', async () => {
    const find = await loadFinder();
    for (const words of ['menu bar icons', 'hide battery']) {
      const found = find(words, initialState(), info);
      expect(found.map((row) => row.page), words).toContain('Menu Bar');
    }
    expect(find('menu bar icons', initialState(), info).map((row) => row.name)).toContain('bar.items');
  });

  it('are at most three, none for a text under three characters, and none for what nothing knows', async () => {
    const find = await loadFinder();
    expect(find('size', initialState(), info).length).toBeLessThanOrEqual(MOST_SETTINGS);
    expect(find('si', initialState(), info)).toEqual([]);
    expect(find('  ab ', initialState(), info)).toEqual([]);
    expect(LEAST_TEXT).toBe(3);
    expect(find('qwzxvplmk', initialState(), info)).toEqual([]);
  });

  it('leave out the foot of each page and a row that only a word of its note fits', async () => {
    const find = await loadFinder();
    expect(find('reset page', initialState(), info).map((one) => one.name).filter((name) => name.endsWith('.reset'))).toEqual([]);
    // "pointer" is a word of notes ("Rest the pointer on ...") but of no title or other words of those rows.
    for (const one of find('pointer', initialState(), info)) expect(one.name).not.toMatch(/^general\./);
  });

  it('lead to the switch that hides the Windows taskbar, to the one that this start has: with a trial beside the taskbar, and none in safe mode', async () => {
    const find = await loadFinder();
    const found = (text: string, mode: AppInfo['mode']) => find(text, initialState(), { ...info, mode, safe: mode === 'safe', taskbar: 'shown' });
    for (const text of ['taskbar', 'hide the windows taskbar', 'hide taskbar', 'hide task bar', 'remove taskbar', 'replace start menu']) {
      expect(found(text, 'full')[0], text).toEqual({ name: 'general.hideTaskbar', title: 'Hide the Windows taskbar', page: 'General' });
      expect(found(text, 'beside')[0], text).toEqual({ name: 'general.inPlace', title: 'Hide the Windows taskbar', page: 'General' });
      expect(found(text, 'safe').map((one) => one.name), text).not.toContain('general.inPlace');
    }
    // It opens Settings at its row, below the page of Windows that has the plain name.
    const context: SearchContext = { apps: [], dock: [], engine: 'bing', theme: 'dark', locale: 'en-US', settings: found('taskbar', 'beside') };
    const rows = searchParts('taskbar', context, 8).head;
    expect(rows.map((row) => row.key)).toContain('own:general.inPlace');
    expect(rows.find((row) => row.key === 'own:general.inPlace')!.run).toEqual({ do: 'action', id: 'settings:general.inPlace' });
  });
});

describe('the index of settings', () => {
  it('is only ever loaded by an import() of its own, so that the window of Search does not carry it until text is typed', () => {
    const own = readFileSync(fileURLToPath(new URL('./own.ts', import.meta.url)), 'utf8');
    expect(own).toContain("import('../settings/find')");
    expect(own).not.toMatch(/^import .* from '\.\.\/settings\//m);
    const sources = readFileSync(fileURLToPath(new URL('./sources.ts', import.meta.url)), 'utf8');
    expect(sources).not.toMatch(/from '\.\.\/settings\//);
  });
});

describe('the rows of settings in a list', () => {
  const base = (over: Partial<SearchContext> = {}): SearchContext => ({ apps: [], dock: [], engine: 'bing', theme: 'dark', locale: 'en-US', ...over });
  const own = [
    { name: 'bar.clockSeconds', title: 'Show seconds', page: 'Menu Bar' },
    { name: 'dock.size', title: 'Icon size', page: 'Dock' },
  ];

  it('open Settings at their row, say where they are, and are never learned', () => {
    const { head } = searchParts('clock seconds', base({ settings: own }), 8);
    // The page of the Menu Bar is found by "clock" too, and comes with them.
    const settings = head.filter((row) => row.key.includes('.'));
    expect(settings.map((row) => row.key)).toEqual(['own:bar.clockSeconds', 'own:dock.size']);
    expect(settings[0]).toMatchObject({ kind: 'setting', title: 'Menu Bar: Show seconds', run: { do: 'action', id: 'settings:bar.clockSeconds' } });
    for (const row of head) expect(whatOf(row)).toBeNull();
  });

  it('stand below what matched by name, and above the web', () => {
    const { head, tail } = searchParts('notes', base({ apps: [{ id: 'notes', name: 'Notes' }], settings: own }), 8);
    expect(head[0]!.key).toBe('app:notes');
    expect(head.slice(1).map((row) => row.key)).toContain('own:dock.size');
    expect(tail.map((row) => row.key)).toEqual(['web']);
  });

  it('are not offered for a text under three characters, and are never switched off with the kinds', () => {
    expect(searchParts('cl', base({ settings: own }), 8).head.filter((row) => row.key.startsWith('own:bar.'))).toEqual([]);
    const off = { windows: false, pages: false, actions: false, answers: false, web: false };
    expect(searchParts('clock', base({ settings: own, kinds: off }), 8).head.map((row) => row.key)).toContain('own:bar.clockSeconds');
  });

  it('keep the best one its place when the list is full of rows that matched by name, and take no more than is left', () => {
    const apps = Array.from({ length: 9 }, (_, i) => ({ id: `note${i}`, name: `Note ${i}` }));
    // Six rows in all, of which the web row is one.
    const full = searchParts('note', base({ apps, settings: own }), 6).head;
    expect(full).toHaveLength(5);
    expect(full.at(-1)!.key).toBe('own:bar.clockSeconds');
    expect(full.filter((row) => row.key.startsWith('own:'))).toHaveLength(1);
    const room = searchParts('note', base({ apps: apps.slice(0, 2), settings: own }), 6).head;
    expect(room.map((row) => row.key)).toEqual(['app:note0', 'app:note1', 'own:bar.clockSeconds', 'own:dock.size']);
  });
});
