// The tables of texts: the one every surface has (`en.ts`, with `en/hub.ts` in it) and the eight that only the Settings window loads
// (`en/settings.ts`, `appearance.ts`, `wallpaper.ts`, `dock.ts`, `bar.ts`, `grid.ts`, `search.ts`, `styles.ts`). A key is in one table only, every text says something, and no surface but Settings
// asks for a key that only Settings carries (it would show the key itself, and every other window would also bundle the words).

import { describe, expect, it } from 'vitest';
import { codeFilesBelow, sourceOf } from '../settings/source';
import { entryOf } from '../settings/table';
import { t, type StringKey } from '.';
import { en } from './en';
import { appearanceEn } from './en/appearance';
import { barEn } from './en/bar';
import { dockEn } from './en/dock';
import { gridEn } from './en/grid';
import { hubEn } from './en/hub';
import { searchEn } from './en/search';
import { settingsEn } from './en/settings';
import { stylesEn } from './en/styles';
import { wallpaperEn } from './en/wallpaper';
import './settings';

const settingsTables = {
  settings: settingsEn,
  appearance: appearanceEn,
  wallpaper: wallpaperEn,
  dock: dockEn,
  bar: barEn,
  grid: gridEn,
  search: searchEn,
  styles: stylesEn,
} as Record<string, Record<string, string>>;
const only = Object.assign({}, ...Object.values(settingsTables)) as Readonly<Record<string, string>>;
const common = en as Readonly<Record<string, string>>;

describe('the tables', () => {
  it('have no key in two of them', () => {
    const tables = { en: common, ...settingsTables };
    const seen = new Map<string, string>();
    for (const [name, table] of Object.entries(tables)) {
      for (const key of Object.keys(table)) {
        expect(seen.get(key), `${key} is in ${seen.get(key)} and in ${name}`).toBeUndefined();
        seen.set(key, name);
      }
    }
    expect(Object.keys(only).length).toBeGreaterThan(100);
  });

  it('say something in every key', () => {
    for (const [key, text] of [...Object.entries(common), ...Object.entries(only)]) {
      expect(text.trim().length, key).toBeGreaterThan(0);
    }
  });

  it('never put "liquid" and "glass" side by side, which is the name another maker gives its own look', () => {
    const together = /liquid[\s\W_]*glass|glass[\s\W_]*liquid/i;
    expect(['Liquid Glass', 'liquid-glass', 'glass: liquid'].every((text) => together.test(text))).toBe(true);
    for (const [key, text] of [...Object.entries(common), ...Object.entries(only)]) expect(text, key).not.toMatch(together);
  });

  it('keep the Control Hub words that both windows need in the common table', () => {
    for (const key of Object.keys(hubEn)) expect(common[key], key).toBe((hubEn as Record<string, string>)[key]);
  });

  it('are all found by t once the Settings window has added its own', () => {
    for (const key of Object.keys(only)) expect(t(key as StringKey), key).toBe(only[key]);
    for (const key of ['settings.startAtLogin.safe', 'settings.startAtLogin.buildOutput', 'settings.startAtLogin.registry'] as const) {
      // The words for a refusal that any window may have to say are in the common table.
      expect(common[key], key).toBeDefined();
    }
  });
});

describe('the words only Settings has', () => {
  // The window, the index it reads, the tables and the tests of these. Everything else is a surface or a library that every window may use.
  const mine = (path: string) => path.startsWith('surfaces/settings/') || path.startsWith('lib/settings/') || path.startsWith('lib/strings/');
  const others = [...codeFilesBelow('lib'), ...codeFilesBelow('surfaces'), 'main.ts'].filter((path) => !mine(path));

  it('are asked for by no other file', () => {
    expect(others).toContain('surfaces/dock/Dock.svelte');
    expect(others).toContain('surfaces/bar/Bar.svelte');
    expect(others).toContain('lib/setting-error.ts');
    const keys = Object.keys(only);
    for (const path of others) {
      const text = sourceOf(path);
      for (const key of keys) {
        // A whole key in quotes of any of the three kinds.
        const used = text.includes(`'${key}'`) || text.includes(`"${key}"`) || text.includes(`\`${key}\``);
        // A key that is also the name of a setting is found where the setting is named (`'wallpaper.design'` in a stand-in): the text needs another key.
        const hint = used && entryOf(key) !== undefined ? ' (the key is also the name of a setting: give the text a key that is no setting\'s name)' : '';
        expect(used, `${path} uses ${key}, which only Settings carries${hint}`).toBe(false);
      }
      // Any other literal that looks like a key of Settings must be a key the common table has.
      for (const m of text.matchAll(/['"`]((?:settings|corners|keys)\.\w[\w.]*)['"`]/g)) {
        expect(common[m[1]!], `${path} has the text ${m[0]}, which is no key every window has`).toBeDefined();
      }
    }
  });
});
