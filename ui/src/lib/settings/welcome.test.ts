import { describe, expect, it } from 'vitest';
import { initialState } from '../mock/data';
import type { AppInfo, ShellState, ShortcutState } from '../types';
import { LAST, STANDS, STEPS, TITLES, WELCOME, after, before, keysOf, stepFrom, tooSoon, waysOf } from './welcome';

describe('the steps', () => {
  it('are four, and each has a heading of its own', () => {
    expect(STEPS).toEqual([1, 2, 3, 4]);
    expect(LAST).toBe(4);
    expect(new Set(Object.values(TITLES)).size).toBe(4);
    expect(Object.keys(TITLES).map(Number)).toEqual([...STEPS]);
  });

  it('go on and back one at a time, and stop at the ends', () => {
    expect(STEPS.map(after)).toEqual([2, 3, 4, 4]);
    expect(STEPS.map(before)).toEqual([1, 1, 2, 3]);
  });

  it('is asked for by the word welcome, which is no name of a page or a row', () => {
    expect(WELCOME).toBe('welcome');
  });
});

describe('a press right after a step has come', () => {
  it('is too soon for as long as a double click takes, and counts from then on', () => {
    expect(tooSoon(5000, 5000)).toBe(true);
    expect(tooSoon(5000, 5000 + STANDS - 1)).toBe(true);
    expect(tooSoon(5000, 5000 + STANDS)).toBe(false);
    // Two presses of a mouse are seldom more than 0.3 seconds apart; more than half a second would feel like a button that does not work.
    expect(STANDS).toBeGreaterThanOrEqual(300);
    expect(STANDS).toBeLessThanOrEqual(500);
  });

  it('is too soon for the second click of a double click, also when the step has stood long enough, and not for a single one or a key', () => {
    const later = 5000 + 2 * STANDS;
    expect([2, 3].map((clicks) => tooSoon(5000, later, clicks))).toEqual([true, true]);
    // A key that presses the button that has the keyboard is a click with the number 0.
    expect([0, 1].map((clicks) => tooSoon(5000, later, clicks))).toEqual([false, false]);
    expect(tooSoon(5000, 5000 + STANDS - 1, 1)).toBe(true);
  });
});

describe('the step that an address asks for', () => {
  it('is the one named, from the address of the stand-in in a browser', () => {
    expect(stepFrom('?surface=settings&section=welcome&step=3')).toBe(3);
    expect(stepFrom('?step=4')).toBe(4);
    expect(stepFrom('?step=1')).toBe(1);
  });

  it('is the first for an address with no step, or one that is none of the four', () => {
    const others = ['', '?surface=settings&section=welcome', '?step=', '?step=0', '?step=5', '?step=2.5', '?step=-1', '?step=two', '?step=3x'];
    for (const search of others) expect(stepFrom(search), search).toBe(1);
  });
});

describe('the keys of a shortcut', () => {
  it('are drawn one by one, with the arrows as they are on the keys', () => {
    expect(keysOf('Alt+Space')).toEqual(['Alt', 'Space']);
    expect(keysOf('Win+Ctrl+Up')).toEqual(['Win', 'Ctrl', '↑']);
    expect(keysOf('Win+Ctrl+down')).toEqual(['Win', 'Ctrl', '↓']);
  });

  it('are none for a shortcut of none', () => {
    expect(keysOf('')).toEqual([]);
  });
});

describe('the five places of the third step', () => {
  const info = (shortcut: ShortcutState, overviewShortcut: ShortcutState): AppInfo => ({
    version: '0.2.0',
    safe: false,
    mode: 'full',
    taskbar: 'hidden',
    shortcut,
    overviewShortcut,
    appShortcut: 'on',
    winKey: false,
    saveFailed: false,
    undo: null,
  });
  const ways = (s: ShellState, about: AppInfo | null) => Object.fromEntries(waysOf(s, about).map((way) => [way.id, way]));

  it('are Search, the App Grid, Quick Preview, All Windows and the Control Hub, in this order', () => {
    expect(waysOf(initialState(), info('on', 'on')).map((way) => way.id)).toEqual(['search', 'grid', 'preview', 'windows', 'hub']);
  });

  it('show the keys that are the person now: the shortcut that is set, and that the core holds', () => {
    const s = initialState();
    s.settings.search.shortcut = 'Ctrl+Space';
    s.settings.overview.shortcut = 'Win+Ctrl+Left';
    const one = ways(s, info('on', 'on'));
    expect(one.search!.keys).toEqual(['Ctrl', 'Space']);
    expect(one.windows!.keys).toEqual(['Win', 'Ctrl', '←']);
    expect(one.preview!.keys).toEqual(['Space']);
  });

  it('show no key that another program holds, that is not valid, that is switched off, or that is not known yet', () => {
    for (const state of ['taken', 'invalid', 'off'] as const) {
      const one = ways(initialState(), info(state, state));
      expect(one.search!.keys, state).toEqual([]);
      expect(one.windows!.keys, state).toEqual([]);
    }
    const unknown = ways(initialState(), null);
    expect(unknown.search!.keys).toEqual([]);
    expect(unknown.windows!.keys).toEqual([]);
  });

  it('show the Windows key for Search while it opens it and the shortcut is another program\'s, and the shortcut where there is one', () => {
    const key = (shortcut: ShortcutState) => ways(initialState(), { ...info(shortcut, 'on'), winKey: true }).search!.keys;
    expect(key('taken')).toEqual(['Win']);
    expect(key('off')).toEqual(['Win']);
    expect(key('on')).toEqual(['Alt', 'Space']);
  });

  it('judge each shortcut by itself', () => {
    const one = ways(initialState(), info('taken', 'on'));
    expect(one.search!.keys).toEqual([]);
    expect(one.windows!.keys).not.toEqual([]);
  });

  it('show no key for a shortcut of none, even when the core says on', () => {
    const s = initialState();
    s.settings.search.shortcut = '';
    expect(ways(s, info('on', 'on')).search!.keys).toEqual([]);
  });

  it('show Space for Quick Preview while it is switched on; while it is off it has no key and says so', () => {
    const s = initialState();
    s.settings.general.quickPreview = false;
    expect(ways(s, null).preview).toMatchObject({ keys: [], what: 'welcome.preview.off', where: null });
    s.settings.general.quickPreview = true;
    expect(ways(s, null).preview).toMatchObject({ keys: ['Space'], what: 'welcome.preview.what', where: null });
  });

  it('say where to click, for the two that have no key and for the two whose key may be gone', () => {
    const one = ways(initialState(), info('taken', 'off'));
    expect(Object.entries(one).map(([id, way]) => [id, way.keys, way.where])).toEqual([
      ['search', [], 'welcome.inBar'],
      ['grid', [], 'welcome.inDock'],
      ['preview', ['Space'], null],
      ['windows', [], 'welcome.inMenu'],
      ['hub', [], 'welcome.inBar'],
    ]);
  });

  it('do not send anybody to a button that the person has taken out of the dock or the bar', () => {
    const s = initialState();
    s.settings.dock.items.grid = 'off';
    s.settings.bar.items = s.settings.bar.items.filter((item) => item !== 'search' && item !== 'hub');
    const one = ways(s, info('taken', 'on'));
    // The menu at the top left has the App Grid too; for the other two there is no other place to name.
    expect([one.grid!.where, one.search!.where, one.hub!.where]).toEqual(['welcome.inMenu', null, null]);
    s.settings.dock.items.grid = 'end';
    expect(ways(s, null).grid!.where).toBe('welcome.inDock');
  });
});
