// The functions of `mock/settings.ts` that the stand-in core is made of, one by one: the address of one's own engine, the steps of the numbers, what
// is kept in the journal, and the file that a person saves settings in. The cases for the address are written once, in `web_address_cases.json`,
// and the real core is held to the same file by `settings.rs`.

import { describe, expect, it } from 'vitest';
import cases from '../../../../crates/wowos-shell/src/web_address_cases.json';
import { defaultSettings } from './data';
import {
  MOST_FILE_BYTES,
  MOST_WEB_ADDRESS,
  NO_FOLDER,
  REFUSED_WEB_ADDRESS,
  applySetting,
  fileText,
  parseFile,
  record,
  settingsTable,
  steppedTo,
  takeFile,
  tidy,
  valueOf,
  webAddressFits,
  whatOfWord,
  withoutFolder,
  type Journal,
} from './settings';

const withHue = (hue: number) => {
  const settings = defaultSettings();
  applySetting(settings, 'wallpaper.hue', hue);
  return settings.wallpaper.hue;
};

describe('the address of the person\'s own web engine', () => {
  it('is judged as every case of the shared file says', () => {
    expect(cases.length).toBeGreaterThanOrEqual(40);
    for (const { text, fits, why } of cases as { text: string; fits: boolean; why: string }[]) {
      expect(webAddressFits(text), `${JSON.stringify(text)}: ${why}`).toBe(fits);
    }
  });

  it('has the longest length that the core has, counted in characters and not in bytes', () => {
    expect(MOST_WEB_ADDRESS).toBe(500);
    const filler = (count: number) => 'é'.repeat(count);
    // The host must be plain letters, so the length goes into the query: "https://a.bc/?q=%s&" is 19 characters, and each é is one.
    const padded = (count: number) => `https://a.bc/?q=%s&${'x'.repeat(count)}`;
    expect(webAddressFits(padded(500 - 19))).toBe(true);
    expect(webAddressFits(padded(500 - 19 + 1))).toBe(false);
    expect(webAddressFits(`https://a.bc/?q=%s&${filler(500 - 19)}`)).toBe(true);
  });

  it('is refused when a change would alter it, with a code, and is never kept as it stands', () => {
    const settings = defaultSettings();
    expect(() => applySetting(settings, 'search.webAddress', 'http://example.com/?q=%s')).toThrow(REFUSED_WEB_ADDRESS);
    expect(() => applySetting(settings, 'search.webAddress', 7)).toThrow('search.webAddress: invalid type: integer `7`, expected a string');
    expect(settings.search.webAddress).toBe('');
    // Spaces around a good one are only trimmed.
    applySetting(settings, 'search.webAddress', '  https://example.com/?q=%s \n');
    expect(settings.search.webAddress).toBe('https://example.com/?q=%s');
    // What was held is no reason to refuse the same again, nor to keep a bad one that a file left: tidying makes it none.
    settings.search.webAddress = 'javascript:alert(1)';
    tidy(settings);
    expect(settings.search.webAddress).toBe('');
    applySetting(settings, 'search.webAddress', '');
    expect(settings.search.webAddress).toBe('');
  });
});

describe('the steps of the numbers', () => {
  it('rounds halves away from zero, as the core does, and not upwards as Math.round does', () => {
    expect([5, -5, 14, -14, 15, -15, 1000, -1000, 0, -4, 4].map(withHue)).toEqual([10, -10, 10, -10, 20, -20, 180, -180, 0, 0, 0]);
    expect(Object.is(withHue(-4), 0), 'a zero is the plain one').toBe(true);
    expect(steppedTo(-0.5, 1)).toBe(-1);
    expect(steppedTo(0.125, 0.25)).toBe(0.25);
    expect(steppedTo(-0.125, 0.25)).toBe(-0.25);
    expect(steppedTo(1.13, 0.25)).toBe(1.25);
    expect(steppedTo(2.65, 0.1)).toBe(2.7);
  });

  it('keeps a number inside its range first and on its step after, and a count that may be nothing at nothing', () => {
    const settings = defaultSettings();
    for (const [name, asked, taken] of [
      ['dock.spacing', 9, 3],
      ['dock.spacing', 1.13, 1.25],
      ['dock.spacing', 0.12, 0],
      ['dock.magnifyReach', 0.2, 1],
      ['dock.magnifyReach', 2.64, 2.6],
      ['dock.magnifyReach', 2.65, 2.7],
      ['appGrid.columns', 0, 0],
      ['appGrid.columns', 3, 4],
      ['appGrid.columns', 11, 10],
      ['appGrid.rows', 1, 2],
      ['appGrid.rows', 8, 7],
      ['search.rows', 5, 6],
      ['search.rows', 13, 12],
      ['dock.hideDelay', 0, 100],
      ['dock.hideDelay', 9999, 5000],
      ['dock.showDelay', 2000, 1500],
      ['dock.edgeGap', 99, 32],
      ['dock.roundness', 99, 50],
      ['bar.spacing', 3, 8],
    ] as const) {
      applySetting(settings, name, asked);
      expect(valueOf(settings, name), `${name} ${asked}`).toBe(taken);
    }
  });
});

describe('what is kept in the journal', () => {
  const before = defaultSettings();
  const after = (change: (settings: ReturnType<typeof defaultSettings>) => void) => {
    const next = structuredClone(before);
    change(next);
    return next;
  };

  it('is what each named setting was and became, and nothing that no reset reaches', () => {
    const next = after((settings) => {
      settings.dock.size = 60;
      settings.search.learn = true;
      settings.dock.pins = ['x'];
    });
    const kept = record(before, next, 'style', ['dock.size', 'search.learn', 'dock.pins', 'dock.nothing', 'dock.size'], null);
    expect(kept).toEqual({ what: 'style', steps: [{ name: 'dock.size', was: 48, became: 60 }] });
  });

  it('leaves what was held when the change made nothing different', () => {
    const held: Journal = { what: 'reset', steps: [{ name: 'bar.height', was: 30, became: 28 }] };
    expect(record(before, structuredClone(before), 'style', ['dock.size'], held)).toBe(held);
  });

  it('keeps the first earlier value of styles that are tried one after the other, and nothing of the rest', () => {
    const first = after((settings) => (settings.dock.size = 60));
    const one = record(before, first, 'style', ['dock.size'], null)!;
    const second = after((settings) => {
      settings.dock.size = 72;
      settings.bar.height = 30;
    });
    const two = record(first, second, 'style', ['dock.size', 'bar.height'], one)!;
    expect(two.steps).toEqual([
      { name: 'dock.size', was: 48, became: 72 },
      { name: 'bar.height', was: 28, became: 30 },
    ]);
    // A style that brings back what there was before the first leaves nothing to take back for it.
    const third = after((settings) => (settings.bar.height = 30));
    expect(record(second, third, 'style', ['dock.size', 'bar.height'], two)).toEqual({ what: 'style', steps: [{ name: 'bar.height', was: 28, became: 30 }] });
    const back = structuredClone(before);
    expect(record(second, back, 'style', ['dock.size', 'bar.height'], two)).toBeNull();
    // Anything but a style takes the place of what was held.
    expect(record(first, second, 'file', ['bar.height'], one)).toEqual({ what: 'file', steps: [{ name: 'bar.height', was: 28, became: 30 }] });
  });

  it('is asked for by the word style and by no other', () => {
    expect([whatOfWord(undefined), whatOfWord(null), whatOfWord('style')]).toEqual([null, null, 'style']);
    for (const wrong of ['reset', 'file', 'Style', '', 3]) expect(() => whatOfWord(wrong), String(wrong)).toThrow('undo is style, or it is not said');
  });
});

describe('the switch to the pictures of a folder', () => {
  it('is refused with a code while none was chosen, and only for a switch', () => {
    const [windows, folder] = [defaultSettings(), defaultSettings()];
    folder.wallpaper.source = 'folder';
    expect(() => withoutFolder(windows, folder, () => false)).toThrow(NO_FOLDER);
    expect(() => withoutFolder(windows, folder, () => true)).not.toThrow();
    // Already there, or going away from it, asks nothing.
    expect(() => withoutFolder(folder, folder, () => false)).not.toThrow();
    expect(() => withoutFolder(folder, windows, () => false)).not.toThrow();
    expect(NO_FOLDER).toBe('wallpaper:no-folder');
  });
});

describe('a settings file', () => {
  it('holds every setting that travels and none of those that do not (six of this computer, and the whole of the wallpaper), and says what it is', () => {
    const file = JSON.parse(fileText(defaultSettings())) as { wowos: string; version: number; settings: Record<string, Record<string, unknown>> };
    expect([file.wowos, file.version]).toEqual(['settings', 1]);
    const stay = settingsTable.filter((entry) => entry.carry === false).map((entry) => entry.name).sort();
    const mine = ['dock.pins', 'general.hideTaskbar', 'general.inPlace', 'general.startAtLogin', 'search.learn', 'search.webAddress'];
    // The picture on the desktop is this computer's: a file from another one, or from a friend, never changes it.
    const wallpaper = settingsTable.map((entry) => entry.name).filter((name) => name.startsWith('wallpaper.'));
    expect(wallpaper.length).toBeGreaterThan(5);
    expect(stay).toEqual([...mine, ...wallpaper].sort());
    for (const name of stay.filter((one) => !one.startsWith('wallpaper.'))) {
      const [group, key] = name.split('.');
      expect(file.settings[group!], name).not.toHaveProperty(key!);
    }
    // Not even the empty group.
    expect(file.settings).not.toHaveProperty('wallpaper');
    const travel = settingsTable.filter((entry) => entry.carry !== false);
    expect(travel.length).toBe(settingsTable.length - stay.length);
    expect(file.settings.dock).toHaveProperty('items.files', 'start');
    expect(file.settings.bar).toHaveProperty('clock24h', null);
  });

  it('is read back whole: what the file holds is what is taken, the same settings come out', () => {
    const chosen = defaultSettings();
    for (const [name, value] of [['dock.size', 72], ['appearance.accent', 'violet'], ['dock.items.today', 'start'], ['bar.clock24h', true]] as const) {
      applySetting(chosen, name, value);
    }
    const taken = takeFile(defaultSettings(), parseFile(fileText(chosen)));
    expect(taken.left).toBe(0);
    expect(taken.names.length).toBe(settingsTable.filter((entry) => entry.carry !== false).length);
    expect(taken.settings).toEqual(chosen);
  });

  it('is taken name by name in the order of the table: what does not fit is left out and the rest comes', () => {
    const file = {
      bar: { height: 31, nothing: 1, spacing: 'wide' },
      dock: { pins: ['stolen'], size: 64, items: { today: 'start', files: 'sideways' }, position: 'left' },
      search: { webAddress: 'https://example.com/?q=%s', learn: true, shortcut: 'Ctrl+C', webEngine: 'own' },
      general: { startAtLogin: true, hideTaskbar: false },
      wallpaper: { source: 'folder', hue: 14 },
      appGrid: { columns: 3 },
      extra: { group: { deep: 1 } },
    };
    const current = defaultSettings();
    const taken = takeFile(current, file);
    expect(taken.names).toEqual(['bar.height', 'dock.size', 'dock.position', 'dock.items.today', 'search.webEngine', 'appGrid.columns']);
    // Of the eighteen values that the file holds six came. Left: not a number of the kind (`bar.spacing`), no setting (`bar.nothing`, `extra`), a word
    // that there is not (`dock.items.files`), a chord that cannot be taken, five that do not travel (the pins, both of `general`, the address and
    // `search.learn`) and the two of the wallpaper, which no file changes.
    expect(taken.left).toBe(12);
    expect(taken.settings.dock.pins).toEqual(current.dock.pins);
    expect(taken.settings).toMatchObject({
      bar: { height: 31, spacing: 14 },
      dock: { size: 64, position: 'left', items: { today: 'start', files: 'start' } },
      search: { webAddress: '', learn: false, shortcut: 'Alt+Space', webEngine: 'own' },
      general: { startAtLogin: false, hideTaskbar: true },
      wallpaper: { source: 'windows', hue: 0 },
      appGrid: { columns: 4 },
    });
    // Not the folder of pictures either, whatever the person chose here.
    expect(takeFile(current, file).names).not.toContain('wallpaper.source');
    expect(current, 'the settings that were given are not changed').toEqual(defaultSettings());
  });

  it('is turned down with the code of what is wrong with it, in the order the core looks', () => {
    const text = (value: unknown) => JSON.stringify(value);
    const good = { wowos: 'settings', version: 1, settings: { dock: { size: 50 } } };
    expect(parseFile(text(good))).toEqual({ dock: { size: 50 } });
    expect(parseFile(text({ ...good, version: 0 }))).toEqual({ dock: { size: 50 } });
    for (const [what, wrong, code] of [
      ['nothing', '', 'file:not-ours'],
      ['not JSON', 'wowos settings', 'file:not-ours'],
      ['a list', '[]', 'file:not-ours'],
      ['a number', '7', 'file:not-ours'],
      ['another kind of file', text({ ...good, wowos: 'wallpaper' }), 'file:not-ours'],
      ['no kind', text({ version: 1, settings: {} }), 'file:not-ours'],
      ['no version', text({ wowos: 'settings', settings: {} }), 'file:not-ours'],
      ['a version that is no number', text({ ...good, version: '1' }), 'file:not-ours'],
      ['no settings', text({ wowos: 'settings', version: 1 }), 'file:not-ours'],
      ['settings that are a list', text({ ...good, settings: [] }), 'file:not-ours'],
      ['a later version', text({ ...good, version: 2 }), 'file:newer'],
      ['a later version of another kind', text({ wowos: 'x', version: 9, settings: {} }), 'file:not-ours'],
    ] as const) {
      expect(() => parseFile(wrong), what).toThrow(code);
    }
    expect(MOST_FILE_BYTES).toBe(4 * 1024 * 1024);
    const big = text({ ...good, pad: 'x'.repeat(MOST_FILE_BYTES) });
    expect(() => parseFile(big)).toThrow('file:too-large');
    // The size is counted in bytes: a text of two-byte letters that is half as long in characters is as large.
    expect(() => parseFile(`${text(good).slice(0, -1)},"pad":"${'é'.repeat(MOST_FILE_BYTES / 2)}"}`)).toThrow('file:too-large');
  });
});
