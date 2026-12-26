// Where a word from outside leads: the page, and what is lit on it. The word is what `settings:<word>`, `settings://section` and `?section=` carry.

import { describe, expect, it } from 'vitest';
import { initialState } from '../mock/data';
import type { AppInfo, ShellState } from '../types';
import { lightFor, pageFor, wayTo } from './go';
import { PAGES, type PageId } from './pages';
import { allPlaces, placeOf } from './places';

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

/** Every page there is, as if all had a tab. */
const all: PageId[] = PAGES.map((page) => page.id);
/** The pages that are written today (the tabs of the window). */
const some: PageId[] = ['general', 'appearance', 'bar', 'dock', 'search', 'corners', 'shortcuts', 'about'];

/** Magnification on at sizes that are Custom (the rows of the largest size and the reach are there) or off. */
const state = (magnify: boolean): ShellState => {
  const s = initialState();
  s.settings.dock.magnify = magnify;
  s.settings.dock.magnifyScale = 1.5;
  s.settings.dock.magnifyReach = 2.4;
  return s;
};

describe('the page a word leads to', () => {
  it('is the page itself for the id of a page, and the page of the row for the name of a row', () => {
    expect(pageFor('dock', all)).toBe('dock');
    expect(pageFor('dock.size', all)).toBe('dock');
    expect(pageFor('bar.clockSeconds', all)).toBe('bar');
    expect(pageFor('shortcuts', all)).toBe('shortcuts');
    expect(pageFor('corners.topLeft', all)).toBe('corners');
  });

  it('is General for nothing, for a word that is no page and no row, and for a page that has no tab', () => {
    expect(pageFor(null, all)).toBe('general');
    expect(pageFor(undefined, all)).toBe('general');
    expect(pageFor('', all)).toBe('general');
    expect(pageFor('nothing.here', all)).toBe('general');
    expect(pageFor('dock.', all)).toBe('general');
    expect(pageFor('wallpaper', some)).toBe('general');
    expect(pageFor('wallpaper.design', some)).toBe('general');
  });

  it('is never the Object.prototype: a word like constructor leads nowhere', () => {
    expect(pageFor('constructor', all)).toBe('general');
    expect(pageFor('toString', all)).toBe('general');
    expect(lightFor('constructor', state(true), info)).toBeNull();
  });
});

describe('what is lit', () => {
  it('is the row itself for the name of a row that is shown', () => {
    expect(lightFor('dock.size', state(false), info)).toEqual({ row: 'dock.size' });
    expect(lightFor('dock.magnifyScale', state(true), info)).toEqual({ row: 'dock.magnifyScale' });
    expect(lightFor('bar.clockSeconds', state(false), info)).toEqual({ row: 'bar.clockSeconds' });
  });

  it('is nothing for a page, for a word that leads nowhere, and for no word', () => {
    expect(lightFor('dock', state(true), info)).toBeNull();
    expect(lightFor('nothing.here', state(true), info)).toBeNull();
    expect(lightFor(null, state(true), info)).toBeNull();
    expect(lightFor('', state(true), info)).toBeNull();
  });

  it('is the row that decides, for a row that is not there now: the largest size of the dock leads to the switch for magnifying', () => {
    expect(lightFor('dock.magnifyScale', state(false), info)).toEqual({ row: 'dock.magnify' });
  });

  it('is the row of Magnification too while it is on at one of its ready-made sets, which have no sliders', () => {
    const preset = initialState();
    expect([preset.settings.dock.magnify, preset.settings.dock.magnifyScale, preset.settings.dock.magnifyReach]).toEqual([true, 1.7, 2.6]);
    expect(lightFor('dock.magnifyReach', preset, info)).toEqual({ row: 'dock.magnify' });
  });

  it('is the heading of the page for a row that is not there and has no row that decides it', () => {
    const one: ShellState = initialState();
    one.displays = one.displays.slice(0, 1);
    expect(lightFor('dock.display', one, info)).toBe('heading');
    expect(lightFor('bar.displays', one, info)).toBe('heading');
    expect(lightFor('general.hideTaskbar', state(true), { ...info, mode: 'safe' })).toBe('heading');
    expect(lightFor('search.winKey', state(true), { ...info, mode: 'safe' })).toBe('heading');
    // The two switches of the taskbar are never there together: each leads to the heading in the start that has the other.
    expect(lightFor('general.inPlace', state(true), info)).toBe('heading');
    expect(lightFor('general.inPlace', state(true), { ...info, mode: 'safe' })).toBe('heading');
    expect(lightFor('general.hideTaskbar', state(true), { ...info, mode: 'beside' })).toBe('heading');
  });

  it('is the heading while the answer of get_info has not come, for a row that needs it', () => {
    expect(lightFor('general.hideTaskbar', state(true), null)).toBe('heading');
    expect(lightFor('general.inPlace', state(true), null)).toBe('heading');
  });

  it('is the row of the taskbar in the start that has it, and the Windows key row beside the taskbar too', () => {
    expect(lightFor('general.inPlace', state(true), { ...info, mode: 'beside' })).toEqual({ row: 'general.inPlace' });
    expect(lightFor('general.hideTaskbar', state(true), info)).toEqual({ row: 'general.hideTaskbar' });
    expect(lightFor('search.winKey', state(true), { ...info, mode: 'beside' })).toEqual({ row: 'search.winKey' });
  });

  it('names a row that is there and a place of the same page, for each row that has a `needs`', () => {
    for (const [name, place] of allPlaces()) {
      if (place.needs === undefined) continue;
      expect(place.when, `${name} needs a row, so it has a reason to be away`).toBeDefined();
      expect(placeOf(place.needs)?.page, `${name} needs ${place.needs}`).toBe(place.page);
      expect(placeOf(place.needs)?.needs, `${place.needs} must itself be a row that is always there`).toBeUndefined();
      expect(placeOf(place.needs)?.when, `${place.needs} must itself be a row that is always there`).toBeUndefined();
    }
  });

  it('has `needs` on the rows that come and go with another row of their page, and nowhere that it is not so', () => {
    expect(placeOf('dock.magnifyScale')?.needs).toBe('dock.magnify');
    expect(placeOf('dock.magnifyReach')?.needs).toBe('dock.magnify');
    expect(placeOf('search.webAddress')?.needs).toBe('search.webEngine');
    const that = allPlaces().filter(([, place]) => place.needs !== undefined);
    expect(that.map(([name]) => name).sort()).toEqual(
      ['dock.magnifyScale', 'dock.magnifyReach', 'search.webAddress', 'wallpaper.another', 'wallpaper.previous', 'wallpaper.every', 'wallpaper.shuffle', 'wallpaper.fit'].sort(),
    );
    for (const name of ['wallpaper.another', 'wallpaper.previous']) expect(placeOf(name)?.needs, name).toBe('wallpaper.design');
    for (const name of ['wallpaper.every', 'wallpaper.shuffle', 'wallpaper.fit']) expect(placeOf(name)?.needs, name).toBe('wallpaper.folder');
    // The row that is lit instead stands on the page of the row that is missing, or the light would lead away from it.
    for (const [name, place] of that) expect(placeOf(place.needs!)?.page, name).toBe(place.page);
  });
});

describe('the way', () => {
  it('is the page and the light together', () => {
    expect(wayTo('dock.magnifyScale', state(false), info, all)).toEqual({ page: 'dock', light: { row: 'dock.magnify' } });
    expect(wayTo('dock', state(false), info, all)).toEqual({ page: 'dock', light: null });
    expect(wayTo('bar.clockSeconds', state(false), info, all)).toEqual({ page: 'bar', light: { row: 'bar.clockSeconds' } });
  });

  it('lights nothing when the row is on a page that has no tab, since the window shows General then', () => {
    expect(wayTo('wallpaper.design', state(false), info, some)).toEqual({ page: 'general', light: null });
  });
});
