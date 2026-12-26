// What "Reset This Page" sends and when it is not needed, and what the line that offers to take it back says. The stand-in core keeps the
// core's rules (`lib/mock/settings.ts`: a name that is no setting or that a reset leaves alone refuses the whole batch), so that a page that
// sends such a name fails here, and not in the program.

import { describe, expect, it } from 'vitest';
import { defaultSettings } from '../mock/data';
import { applySetting, resetSettings, undoSettings, valueOf } from '../mock/settings';
import { t } from '../strings';
import { settingsEn } from '../strings/en/settings';
import type { Settings } from '../types';
import { CHORDS } from './chords';
import { PAGES, type PageId } from './pages';
import { asItComes, namesOn, pageOfAll, pageOfSetting, putsWallpaperBack, wasReset } from './reset';
import { entryOf, settingsTable } from './table';

const ids = PAGES.map((page) => page.id);

/** Something else than the usual value of a setting, which the stand-in takes. */
function awayFrom(name: string): unknown {
  const entry = entryOf(name)!;
  switch (entry.type) {
    case 'yes':
      return !entry.default;
    case 'clock':
      return true;
    case 'whole':
    case 'number':
      return entry.default === entry.min ? entry.max : entry.min;
    case 'word':
      return entry.words!.find((word) => word !== entry.default);
    case 'list':
      return (entry.default as string[]).length > 1 ? [(entry.default as string[])[0]] : [entry.words![0]];
    case 'chord':
      return CHORDS[name as keyof typeof CHORDS][1];
    case 'text':
      // The one text of the table is the address of a web search, which the stand-in takes only in the form the core takes.
      return 'https://example.org/find?q=%s';
    default:
      throw new Error(`${name} is a ${entry.type}`);
  }
}

/** The usual settings with each of these put to something else. */
function awayWith(names: readonly string[]): Settings {
  const settings = defaultSettings();
  for (const name of names) applySetting(settings, name, awayFrom(name));
  return settings;
}

describe('the names a page sends', () => {
  it('are the settings of the table that have a place on it, and none that a reset leaves alone', () => {
    // The order is that of the places file; what matters is which names.
    const lists = Object.fromEntries(ids.map((id) => [id, new Set(namesOn(id))]));
    const dock = [...'size magnify magnifyScale magnifyReach shelf edgeGap roundness spacing position autoHide showDelay hideDelay display'.split(' ')];
    dock.push(...'minimizeOnClick showRunningDots mark markColor previews severalWindows middleClick newestFiles glass'.split(' '));
    dock.push(...['files', 'grid', 'today', 'downloads', 'bin'].map((item) => `items.${item}`));
    expect(lists.dock).toEqual(new Set(dock.map((name) => `dock.${name}`)));
    const bar = 'look height standardMenus displays items batteryPercent spacing clockDate clockForm clockStacked clockSeconds clock24h logo logoOpens glass';
    expect(lists.bar).toEqual(new Set(bar.split(' ').map((name) => `bar.${name}`)));
    // `learn` is left alone by a reset (the core would delete what it learned), and so is nothing else.
    const search = 'winKey shortcut look size place rows windows pages actions answers files web webEngine webAddress start';
    expect(lists.search).toEqual(new Set(search.split(' ').map((name) => `search.${name}`)));
    const grid = 'frame size columns rows names background darkness dock page';
    expect(lists.grid).toEqual(new Set(grid.split(' ').map((name) => `appGrid.${name}`)));
    expect(lists.corners).toEqual(new Set(['corners.topLeft', 'corners.topRight', 'corners.bottomLeft', 'corners.bottomRight']));
    expect(lists.shortcuts).toEqual(new Set(['general.quickPreview', 'overview.shortcut', 'overview.appShortcut', 'overview.appSwitcher']));
  });

  it('are none for General and About, whose only settings (sign-in, the taskbar) a reset leaves alone, so they have no Reset', () => {
    expect(namesOn('general')).toEqual([]);
    expect(namesOn('about')).toEqual([]);
  });

  it('never include a name that is no setting, which would make the core refuse the whole batch, nor one marked reset: false', () => {
    for (const id of ids) {
      for (const name of namesOn(id)) {
        expect(entryOf(name), `${id}: ${name} is no setting`).toBeDefined();
        expect(entryOf(name)!.reset, `${id}: ${name}`).not.toBe(false);
      }
    }
    const all = ids.flatMap((id) => namesOn(id));
    for (const name of ['dock.pins', 'general.startAtLogin', 'general.hideTaskbar', 'general.inPlace', 'windows.theme', 'windows.accent', 'dock.folders', 'general.quit', 'about.logs']) {
      expect(all, name).not.toContain(name);
    }
  });

  it('are taken by the stand-in, which refuses what the core refuses, for every page: a reset of all of them is one batch that goes through', () => {
    for (const id of ids) {
      const names = namesOn(id);
      if (names.length === 0) continue;
      expect(() => resetSettings(defaultSettings(), names), id).not.toThrow();
      expect(names.length, id).toBeLessThanOrEqual(64);
    }
    // And the stand-in does refuse the names that must never be sent, so that the test above says something.
    expect(() => resetSettings(defaultSettings(), ['windows.theme'])).toThrow();
    expect(() => resetSettings(defaultSettings(), ['dock.pins'])).toThrow();
    expect(() => resetSettings(defaultSettings(), ['dock.folders'])).toThrow();
  });

  it('are each once, and each setting that a reset may touch is on one page', () => {
    const all = ids.flatMap((id) => namesOn(id));
    expect(new Set(all).size).toBe(all.length);
    for (const entry of settingsTable) {
      if (entry.reset === false) continue;
      expect(all, `${entry.name} is on no page that can reset it`).toContain(entry.name);
    }
  });

  it('are the settings of the page Wallpaper and the seed that has no row, which Another One writes and a reset puts back with the rest', () => {
    expect(namesOn('wallpaper')).toContain('wallpaper.seed');
    expect(pageOfSetting('wallpaper.seed')).toBe('wallpaper');
  });
});

describe('when a reset is not needed', () => {
  it('is when every one of the settings is as it comes, on every page', () => {
    for (const id of ids) expect(asItComes(namesOn(id), defaultSettings()), id).toBe(true);
  });

  it('is not when any one of them is something else: every setting of every page, one at a time', () => {
    for (const id of ids) {
      for (const name of namesOn(id)) {
        expect(asItComes(namesOn(id), awayWith([name])), `${id}: ${name}`).toBe(false);
      }
    }
  });

  it('does not count what is on another page, nor what a reset leaves alone', () => {
    const settings = awayWith(['dock.size']);
    expect(asItComes(namesOn('bar'), settings)).toBe(true);
    expect(asItComes(namesOn('dock'), settings)).toBe(false);
    settings.general.hideTaskbar = true;
    settings.general.inPlace = true;
    settings.general.startAtLogin = true;
    expect(asItComes(namesOn('general'), settings)).toBe(true);
  });

  it('knows a list that is in another order, or has one less, for another', () => {
    const settings = defaultSettings();
    (settings as unknown as { hub: { modules: string[] } }).hub.modules.reverse();
    expect(asItComes(['hub.modules'], settings)).toBe(false);
  });

  it('takes a setting that the core does not send for what it comes as', () => {
    const settings = defaultSettings();
    delete (settings.search as unknown as Record<string, unknown>).files;
    expect(asItComes(namesOn('search'), settings)).toBe(true);
  });

  it('knows the clock that follows Windows (nothing chosen) from one that was chosen', () => {
    expect(asItComes(['bar.clock24h'], defaultSettings())).toBe(true);
    expect(asItComes(['bar.clock24h'], awayWith(['bar.clock24h']))).toBe(false);
  });
});

describe('a reset and its undo against the stand-in', () => {
  it('puts each page back as it comes, and Undo gives it back as it was', () => {
    for (const id of ids) {
      const names = namesOn(id);
      if (names.length === 0) continue;
      const before = awayWith(names);
      const { settings, steps } = resetSettings(before, names);
      expect(asItComes(names, settings), id).toBe(true);
      for (const name of names) expect(JSON.stringify(valueOf(settings, name)), `${id}: ${name}`).toBe(JSON.stringify(entryOf(name)!.default));
      // What the line offers to take back is this page and no other.
      expect(steps.length, id).toBeGreaterThan(0);
      const taken = steps.map((step) => step.name);
      expect(taken.every((name) => names.includes(name)), id).toBe(true);
      expect(pageOfAll(taken), id).toBe(id);
      // Undo: each setting has what it had, and a reset leaves nothing to reset.
      const back = undoSettings(settings, { what: 'reset', steps });
      for (const name of names) expect(JSON.stringify(valueOf(back, name)), `${id}: ${name}`).toBe(JSON.stringify(valueOf(before, name)));
      expect(asItComes(names, back), id).toBe(false);
    }
  });

  it('puts back only what is on the page, so that what the person set elsewhere stays', () => {
    const before = awayWith(['dock.size', 'bar.height']);
    const { settings } = resetSettings(before, namesOn('dock'));
    expect(settings.dock.size).toBe(entryOf('dock.size')!.default);
    expect(settings.bar.height).toBe(valueOf(before, 'bar.height'));
  });

  it('changes nothing, and leaves no journal, when every setting is as it comes (which is why the button is off)', () => {
    expect(resetSettings(defaultSettings(), namesOn('dock')).steps).toEqual([]);
  });
});

describe('the line that offers to take a reset back', () => {
  it('names the page when the names are all of one page, and says so in general when they are not, or when there is no page', () => {
    expect(wasReset(['dock.size', 'dock.magnify'])).toBe('settings.wasReset.dock');
    expect(wasReset(['bar.glass'])).toBe('settings.wasReset.bar');
    expect(wasReset(['wallpaper.seed'])).toBe('settings.wasReset.wallpaper');
    expect(wasReset(['dock.size', 'bar.height'])).toBe('settings.wasReset.some');
    expect(wasReset(['nothing.here'])).toBe('settings.wasReset.some');
    expect(wasReset([])).toBe('settings.wasReset.some');
    expect(pageOfAll(['dock.size', 'dock.glass'])).toBe('dock');
  });

  it('says what a style or a settings file was when that is what can be taken back, whichever settings it moved', () => {
    expect(wasReset(['dock.size', 'dock.magnify'], 'style')).toBe('settings.style.was');
    expect(wasReset(['bar.height'], 'file')).toBe('settings.file.was');
    expect(wasReset(['dock.size', 'dock.magnify'], 'reset')).toBe('settings.wasReset.dock');
    expect(t('settings.style.was')).toBe('A style was applied.');
    expect(t('settings.file.was')).toBe('A settings file was loaded.');
  });

  it('has a sentence for every page that has a Reset, which begins with the name of the page as its tab says it', () => {
    for (const page of PAGES) {
      if (page.id === 'general' || page.id === 'about') continue;
      const key = `settings.wasReset.${page.id}` as keyof typeof settingsEn;
      expect(settingsEn[key], page.id).toBeDefined();
      expect(t(key), page.id).toMatch(new RegExp(`^${t(page.label)} (was|were) reset\\.$`));
    }
    expect(t('settings.wasReset.some')).toBe('Settings were reset.');
  });

  it('has no sentence for a page that is not one: the keys are the pages, and the one for the rest', () => {
    const said = Object.keys(settingsEn).filter((key) => key.startsWith('settings.wasReset.'));
    const pages: PageId[] = ids.filter((id) => id !== 'general' && id !== 'about');
    expect(said.sort()).toEqual([...pages.map((id) => `settings.wasReset.${id}`), 'settings.wasReset.some'].sort());
  });
});

describe('the wallpaper that a reset puts back', () => {
  it('is said beside the button of the page Wallpaper while WowOS draws the wallpaper, and not while it leaves it alone', () => {
    const names = namesOn('wallpaper');
    const settings = defaultSettings();
    expect(putsWallpaperBack(names, settings)).toBe(false);
    settings.wallpaper.source = 'drawn';
    expect(putsWallpaperBack(names, settings)).toBe(true);
  });

  it('is said on no other page', () => {
    const settings = defaultSettings();
    settings.wallpaper.source = 'drawn';
    for (const id of ids) {
      if (id !== 'wallpaper') expect(putsWallpaperBack(namesOn(id), settings), id).toBe(false);
    }
  });

  it('has words that say what is put back and nothing the program does not do', () => {
    expect(t('settings.reset.wallpaper')).toBe('Also puts back the wallpaper you had before, unless you have chosen another one since.');
  });
});
