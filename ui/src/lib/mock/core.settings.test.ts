// The stand-in core changes, resets and takes back settings as the real core does, with the words, ranges and defaults of
// `crates/wowos-shell/src/settings_table.json`, and turns down what the real core turns down in the same sentences, so that a page that is tried
// in a browser means what it means in the program. The real core is held to the same table by its own tests (`settings.rs`, `journal.rs`).

import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { AppInfo, Settings, StatePatch } from '../types';
import { startMockCore, type MockCore } from './core';
import { defaultSettings } from './data';
import { MOST_CHANGES, MOST_RESETS, entryOf, settingsTable, valueOf } from './settings';

let core: MockCore;
let client: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();
/** Every event the core sent, in order. */
const events: { event: string; payload: unknown }[] = [];

beforeAll(() => {
  core = startMockCore();
  client = new BroadcastChannel(MOCK_CHANNEL);
  client.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'result') waiting.get(m.id)?.(m);
    else if (m.t === 'event') events.push({ event: m.event, payload: m.payload });
  };
});

afterAll(() => {
  client.close();
});

function ask(command: string, args: Record<string, unknown> = {}, from = 'settings'): Promise<unknown> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value) : reject(new Error(String(m.value)))));
    client.postMessage({ t: 'invoke', id, from, command, args } as MockMessage);
  });
}

/** What the core says when it turns a request down. */
async function rejection(command: string, args: Record<string, unknown>): Promise<string> {
  try {
    await ask(command, args);
  } catch (error) {
    return (error as Error).message;
  }
  throw new Error(`${command} was not refused`);
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const set = (path: string, value: unknown) => ask('set_setting', { path, value });
const change = (path: string, value: unknown) => ({ path, value });
const info = () => ask('get_info') as Promise<AppInfo>;
const held = (name: string) => valueOf(core.state.settings, name);
const NOT_RESET = ['dock.pins', 'general.hideTaskbar', 'general.inPlace', 'general.startAtLogin', 'search.learn'];

/**
 * What the pages are told while `run` runs: the patches that carry settings (the dock that hides itself sends others, by a clock of its own) and
 * how many times `info://changed` was sent.
 */
async function heard(run: () => Promise<unknown>): Promise<{ patches: StatePatch[]; infos: number }> {
  await wait(5);
  const mark = events.length;
  await run();
  await wait(5);
  const sent = events.slice(mark);
  return {
    patches: sent.filter((e) => e.event === 'shell://state' && 'settings' in (e.payload as object)).map((e) => e.payload as StatePatch),
    infos: sent.filter((e) => e.event === 'info://changed').length,
  };
}

/** Every setting of `settings` as the dotted name of each leaf and its value. A list is one setting. */
function leaves(settings: unknown): [string, unknown][] {
  const out: [string, unknown][] = [];
  const walk = (value: unknown, at: string) => {
    if (typeof value === 'object' && value !== null && !Array.isArray(value)) {
      for (const [key, inner] of Object.entries(value)) walk(inner, at === '' ? key : `${at}.${key}`);
    } else {
      out.push([at, value]);
    }
  };
  walk(settings, '');
  return out;
}

/** Nothing changed, nothing to take back: every setting that a page can change is at its usual value, and no reset is held. */
async function fresh() {
  Object.assign(core.choosing, { answer: 'choose', file: null, folder: null });
  await ask('undo_settings');
  for (const entry of settingsTable) {
    if (!NOT_RESET.includes(entry.name)) await set(entry.name, entry.default);
  }
}

// The table -------------------------------------------------------------------------------------------------------------------

describe('the table and the stand-in', () => {
  it('has a line for every setting of the stand-in, and a setting for every line', () => {
    const named = new Set(leaves(defaultSettings()).map(([name]) => name));
    const lines = settingsTable.map((entry) => entry.name);
    expect(new Set(lines).size, 'a name is twice in the table').toBe(lines.length);
    expect(lines.filter((name) => !named.has(name)), 'lines of the table that name no setting').toEqual([]);
    expect([...named].filter((name) => !lines.includes(name)), 'settings that the table does not name').toEqual([]);
    expect(lines.length).toBeGreaterThanOrEqual(40);
  });

  it('has the usual value of the table for every setting, but the pins, which are the stand-in computer\'s own', () => {
    for (const [name, value] of leaves(defaultSettings())) {
      if (name === 'dock.pins') continue;
      expect(value, name).toEqual(entryOf(name)!.default);
    }
    expect(entryOf('dock.pins')!.default).toEqual([]);
  });

  it('says for every line what its kind needs and holds its usual value to it', () => {
    for (const entry of settingsTable) {
      const { name, type, words, min, max, step, zero, carry } = entry;
      expect(words !== undefined && words.length > 0, `${name}: words`).toBe(type === 'word' || type === 'list');
      // A text has only its longest length.
      expect(max !== undefined, `${name}: range`).toBe(type === 'whole' || type === 'number' || type === 'text');
      expect(min !== undefined, `${name}: both ends or none`).toBe(type === 'whole' || type === 'number');
      if (step !== undefined) expect(step > 0 && (type === 'whole' || type === 'number'), `${name}: a step is for a number`).toBe(true);
      if (zero !== undefined) expect(zero && type === 'whole' && min! > 0, `${name}: a zero is for a whole number that has a least above it`).toBe(true);
      if (carry !== undefined) expect(carry, `${name}: carry is said only to say no`).toBe(false);
      if (type === 'text') expect(entry.default, name).toBe('');
      if (step !== undefined) expect(Math.abs((entry.default as number) / step - Math.round((entry.default as number) / step)), `${name}: on its step`).toBeLessThan(1e-9);
      if (zero) expect(entry.default, `${name}: nothing is its usual`).toBe(0);
      if (type === 'word') expect(words, name).toContain(entry.default);
      if (type === 'list') expect((entry.default as string[]).every((word, at, all) => words!.includes(word) && all.indexOf(word) === at), name).toBe(true);
      if (type === 'whole' || type === 'number') {
        expect(min!, name).toBeLessThan(max!);
        if (!zero) {
          expect(entry.default as number, name).toBeGreaterThanOrEqual(min!);
          expect(entry.default as number, name).toBeLessThanOrEqual(max!);
        }
      }
      if (type === 'yes') expect(typeof entry.default, name).toBe('boolean');
      if (type === 'clock') expect(entry.default, name).toBeNull();
    }
  });

  it('leaves only the pins, what starts at sign-in, the taskbar and what Search learned out of a reset', () => {
    expect(settingsTable.filter((entry) => entry.reset === false).map((entry) => entry.name).sort()).toEqual(NOT_RESET);
  });

  it('has the eight colours of the accent beside its words', () => {
    const accent = entryOf('appearance.accent')!;
    const own = accent.words!.filter((word) => word !== 'windows' && word !== 'wallpaper').sort();
    expect(Object.keys(accent.colours ?? {}).sort()).toEqual(own);
    expect(own).toHaveLength(8);
    for (const colour of Object.values(accent.colours!)) expect(colour).toMatch(/^#[0-9a-f]{6}$/);
    expect(settingsTable.filter((entry) => entry.name !== 'appearance.accent' && entry.colours !== undefined)).toEqual([]);
  });

  it('starts with the blue of the table as the accent, as the core does before Windows has been asked', () => {
    const blue = entryOf('appearance.accent')!.colours!.blue;
    expect(blue).toBe('#2a6fe0');
    expect([core.state.appearance.accent, core.state.appearance.windowsAccent]).toEqual([blue, blue]);
  });
});

// One change ------------------------------------------------------------------------------------------------------------------

describe('one change', () => {
  beforeEach(fresh);

  it('takes every word of every setting that is one of some words, and turns down any other word with the words of the real core', async () => {
    // The pictures of a folder are a word of the source only after a folder was chosen.
    core.choosing.folder = 'Pictures';
    try {
      for (const entry of settingsTable.filter((line) => line.type === 'word')) {
        for (const word of entry.words!) {
          await set(entry.name, word);
          expect(held(entry.name), entry.name).toBe(word);
        }
        const words = entry.words!;
        const listed = words.length <= 2 ? words.map((word) => `\`${word}\``).join(' or ') : `one of ${words.map((word) => `\`${word}\``).join(', ')}`;
        const before = held(entry.name);
        for (const wrong of ['zzz-no-such-word', '', words[0]!.toUpperCase()]) {
          const said = await rejection('set_setting', { path: entry.name, value: wrong });
          expect(said, entry.name).toBe(`${entry.name}: unknown variant \`${wrong}\`, expected ${listed}`);
        }
        for (const wrong of [5, true, null, ['x'], {}]) {
          const said = await rejection('set_setting', { path: entry.name, value: wrong });
          expect(said.startsWith(`${entry.name}: invalid `), `${entry.name}: ${said}`).toBe(true);
        }
        expect(held(entry.name), `${entry.name} is as it was`).toBe(before);
      }
    } finally {
      core.choosing.folder = null;
    }
  });

  it('says what the real core says (the same sentences are in the tests of settings.rs)', async () => {
    const cases: [string, unknown, string][] = [
      ['appearance.glass', 'opaque', 'unknown variant `opaque`, expected one of `clear`, `thin`, `standard`, `dense`, `solid`'],
      ['appearance.material', 'matte', 'unknown variant `matte`, expected `liquid` or `frosted`'],
      ['appearance.text', 5, 'invalid type: integer `5`, expected string or map'],
      ['appearance.text', true, 'invalid type: boolean `true`, expected string or map'],
      ['appearance.text', null, 'invalid type: null, expected string or map'],
      ['appearance.text', ['x'], 'invalid type: sequence, expected string or map'],
      ['appearance.text', {}, 'invalid value: map, expected map with a single key'],
      ['general.quickPreview', 'yes', 'invalid type: string "yes", expected a boolean'],
      ['general.quickPreview', 1, 'invalid type: integer `1`, expected a boolean'],
      ['general.quickPreview', null, 'invalid type: null, expected a boolean'],
      ['bar.clock24h', '24', 'invalid type: string "24", expected a boolean'],
      ['dock.size', 'big', 'invalid type: string "big", expected u32'],
      ['dock.size', 1.5, 'invalid type: floating point `1.5`, expected u32'],
      ['dock.size', -1, 'invalid value: integer `-1`, expected u32'],
      ['dock.size', 5_000_000_000, 'invalid value: integer `5000000000`, expected u32'],
      ['dock.size', null, 'invalid type: null, expected u32'],
      ['dock.magnifyScale', 'x', 'invalid type: string "x", expected f64'],
      ['search.shortcut', 5, 'invalid type: integer `5`, expected a string'],
      ['hub.modules', 'sound', 'invalid type: string "sound", expected a sequence'],
      ['hub.modules', [1], 'invalid type: integer `1`, expected a string'],
      ['hub.modules', null, 'invalid type: null, expected a sequence'],
      ['dock.pins', {}, 'invalid type: map, expected a sequence'],
    ];
    for (const [path, value, sentence] of cases) {
      expect(await rejection('set_setting', { path, value }), `${path} ${JSON.stringify(value)}`).toBe(`${path}: ${sentence}`);
    }
    expect(await rejection('set_setting', { path: 'dock', value: 5 })).toBe('dock is a group of settings, not one setting');
    expect(await rejection('set_setting', { path: 'dock.nothing', value: 5 })).toBe('no setting named dock.nothing');
    expect(await rejection('set_setting', { path: 'dock.pins.99', value: 'a' })).toBe('no setting named dock.pins.99');
    expect(await rejection('set_setting', { path: 'search.shortcut', value: 'Ctrl+C' })).toBe('"Ctrl+C" cannot be the shortcut for Search');
  });

  it('brings a number inside its range and turns down what is not a number of the kind', async () => {
    for (const entry of settingsTable.filter((line) => line.type === 'whole' || line.type === 'number')) {
      const { name, min, max } = entry as { name: string; min: number; max: number };
      // A whole number that has no sign is the core's `u32`, and one that goes below zero its `i32`.
      const signed = min < 0;
      for (const [asked, taken] of [[min, min], [max, max], [max + 1, max], [max * 1000, max], [min - 1, min]] as const) {
        // Below nothing a number that has no sign is no number of the kind, and is turned down (below).
        if (asked < 0 && entry.type === 'whole' && !signed) continue;
        await set(name, asked);
        expect(held(name), `${name} ${asked}`).toBe(taken);
      }
      const before = held(name);
      for (const wrong of ['big', true, null, [1], {}]) {
        await expect(ask('set_setting', { path: name, value: wrong }), name).rejects.toThrow(/invalid type/);
      }
      if (entry.type === 'whole') {
        for (const wrong of signed ? [1.5, -3_000_000_000, 5_000_000_000] : [1.5, -1, 5_000_000_000]) {
          await expect(ask('set_setting', { path: name, value: wrong }), `${name} ${wrong}`).rejects.toThrow(/invalid/);
        }
      }
      expect(held(name), `${name} is as it was`).toBe(before);
    }
    await set('wallpaper.seed', 0);
    expect(held('wallpaper.seed')).toBe(1);
    await set('dock.magnifyScale', 9);
    expect(held('dock.magnifyScale')).toBe(2.2);
  });

  it('says of a number below zero that it is an i32, and of one that has no sign that it is a u32', async () => {
    expect(await rejection('set_setting', { path: 'wallpaper.hue', value: 1.5 })).toBe('wallpaper.hue: invalid type: floating point `1.5`, expected i32');
    expect(await rejection('set_setting', { path: 'wallpaper.hue', value: 5_000_000_000 })).toBe(
      'wallpaper.hue: invalid value: integer `5000000000`, expected i32',
    );
    expect(await rejection('set_setting', { path: 'dock.edgeGap', value: -1 })).toBe('dock.edgeGap: invalid value: integer `-1`, expected u32');
  });

  it('keeps a list to its known words, each once, in the person\'s order, and lets it be empty', async () => {
    for (const name of ['hub.modules', 'hub.switches']) {
      const words = entryOf(name)!.words!;
      await set(name, [...words].reverse());
      expect(held(name), `${name}: the order is the person's`).toEqual([...words].reverse());
      await set(name, [words[1], 'zzz', words[0], words[1], '', words[0]!.toUpperCase()]);
      expect(held(name)).toEqual([words[1], words[0]]);
      await set(name, []);
      expect(held(name)).toEqual([]);
      await set(name, ['zzz']);
      expect(held(name)).toEqual([]);
    }
  });

  it('judges a path by the setting it names and not by how it is spelled, as the real core does', async () => {
    // `settings::apply` turns the dots of a path into the slashes of a pointer, so a page that wrote slashes would be understood.
    expect(await rejection('set_setting', { path: 'search/shortcut', value: 'Ctrl+C' })).toBe('"Ctrl+C" cannot be the shortcut for Search');
    expect(await rejection('set_setting', { path: 'dock/size', value: 'big' })).toBe('dock/size: invalid type: string "big", expected u32');
    await set('dock/size', 60);
    expect(held('dock.size')).toBe(60);
    expect(await rejection('change_settings', { changes: [change('bar.height', 30), change('overview/shortcut', 'Win+Up')] })).toBe(
      '"Win+Up" cannot be the shortcut for All Windows',
    );
  });

  it('takes a word that is written as a map of itself and nothing, as the real core does', async () => {
    await set('appearance.glass', { dense: null });
    expect(held('appearance.glass')).toBe('dense');
    expect(await rejection('set_setting', { path: 'appearance.glass', value: { nowhere: null } })).toMatch(/unknown variant `nowhere`/);
    expect(held('appearance.glass')).toBe('dense');
  });

  it('trims a shortcut, and takes none', async () => {
    await set('search.shortcut', '  Alt+K ');
    expect(held('search.shortcut')).toBe('Alt+K');
    await set('search.shortcut', '');
    expect(held('search.shortcut')).toBe('');
  });

  it('tells the pages once, and nothing when nothing is different', async () => {
    const first = await heard(() => set('appearance.glass', 'dense'));
    expect(first.patches).toHaveLength(1);
    expect((first.patches[0]!.settings as Settings).appearance.glass).toBe('dense');
    expect(first.infos).toBe(1);
    const again = await heard(() => set('appearance.glass', 'dense'));
    expect(again).toEqual({ patches: [], infos: 0 });
  });

  it('does not let the pins change, and takes the same list for no change', async () => {
    const pins = [...core.state.settings.dock.pins];
    expect(await rejection('set_setting', { path: 'dock.pins', value: [...pins].reverse() })).toBe('pins change through pin_app');
    expect(await rejection('set_setting', { path: 'dock.pins.0', value: 'mail' })).toMatch(/pin_app/);
    await set('dock.pins', pins);
    expect(core.state.settings.dock.pins).toEqual(pins);
  });
});

// Several changes -----------------------------------------------------------------------------------------------------------

describe('several changes', () => {
  beforeEach(fresh);

  it('are made together, in order, and told in one message', async () => {
    const told = await heard(() =>
      ask('change_settings', {
        changes: [
          change('appearance.material', 'frosted'),
          change('appearance.glass', 'clear'),
          change('dock.size', 5000),
          change('dock.size', 70),
          change('hub.modules', ['sound', 'zzz', 'sound']),
          change('wallpaper.design', 'paper'),
        ],
      }),
    );
    const now = core.state.settings;
    expect([now.appearance.material, now.appearance.glass, now.dock.size, now.hub.modules, now.wallpaper.design]).toEqual([
      'frosted',
      'clear',
      70,
      ['sound'],
      'paper',
    ]);
    expect(told.patches).toHaveLength(1);
    expect(told.infos).toBe(1);
    const patched = told.patches[0]!.settings as Settings;
    expect([patched.appearance.glass, patched.dock.size]).toEqual(['clear', 70]);
  });

  it('are made all or none, and the first that is refused is the answer, in the words of a single change', async () => {
    const before = structuredClone(core.state.settings);
    const mixed = [change('dock.size', 64), change('search.webEngine', 'nowhere'), change('dock.position', 'diagonal')];
    const said = await rejection('change_settings', { changes: mixed });
    expect(said).toBe(await rejection('set_setting', { path: 'search.webEngine', value: 'nowhere' }));
    expect(said).toMatch(/^search\.webEngine: unknown variant `nowhere`/);
    expect(core.state.settings).toEqual(before);
    for (const [path, value] of [['dock.nothing', 1], ['dock', 1], ['search.shortcut', 'Ctrl+C'], ['dock.size', 'big']] as const) {
      const inBatch = await rejection('change_settings', { changes: [change('bar.height', 30), change(path, value)] });
      expect(inBatch, path).toBe(await rejection('set_setting', { path, value }));
    }
    expect(core.state.settings).toEqual(before);
    const told = await heard(() => rejection('change_settings', { changes: mixed }));
    expect(told).toEqual({ patches: [], infos: 0 });
  });

  it('are one to 64', async () => {
    // The numbers are written out: they are the contract's and the real core's, and a limit that moves here alone is a fault.
    expect([MOST_CHANGES, MOST_RESETS]).toEqual([64, 256]);
    expect(await rejection('change_settings', { changes: [] })).toBe('a change names 1 to 64 settings, not 0');
    const many = (n: number) => Array.from({ length: n }, (_, at) => change('dock.size', 30 + at));
    expect(await rejection('change_settings', { changes: many(65) })).toBe('a change names 1 to 64 settings, not 65');
    expect(core.state.settings.dock.size).toBe(48);
    await ask('change_settings', { changes: many(64) });
    expect(core.state.settings.dock.size).toBe(30 + 63);
  });

  it('cannot change the pins or what starts at sign-in, wherever they stand in the batch', async () => {
    const pins = [...core.state.settings.dock.pins];
    const before = structuredClone(core.state.settings);
    for (const [path, value] of [['dock.pins', [...pins].reverse()], ['dock.pins', []], ['dock.pins.0', 'x']] as const) {
      expect(await rejection('change_settings', { changes: [change('dock.size', 60), change(path, value)] }), path).toBe('pins change through pin_app');
    }
    const signIn = await rejection('change_settings', { changes: [change('general.startAtLogin', true), change('dock.size', 60)] });
    expect(signIn).toBe('general.startAtLogin changes through set_setting');
    expect(core.state.settings).toEqual(before);
    // The same list and the same truth are no change, and the rest of the batch is made.
    const kept = [change('dock.pins', pins), change('general.startAtLogin', before.general.startAtLogin), change('dock.size', 60)];
    await ask('change_settings', { changes: kept });
    expect(core.state.settings.dock.size).toBe(60);
    expect(core.state.settings.dock.pins).toEqual(pins);
  });

  it('are judged on what the ones before them made, and tell nothing when they come to no change', async () => {
    const told = await heard(() => ask('change_settings', { changes: [change('dock.size', 60), change('dock.size', 48)] }));
    expect(told).toEqual({ patches: [], infos: 0 });
    expect(core.state.settings.dock.size).toBe(48);
  });
});

// Reset and taking it back ---------------------------------------------------------------------------------------------------

describe('reset and undo', () => {
  beforeEach(fresh);

  it('puts the usual values of the named settings and says what can be taken back', async () => {
    await ask('change_settings', {
      changes: [
        change('dock.size', 72),
        change('bar.clock24h', true),
        change('appearance.accent', 'red'),
        change('hub.look', 'rings'),
        change('dock.magnify', false),
      ],
    });
    expect((await info()).undo).toBeNull();
    const told = await heard(() => ask('reset_settings', { paths: ['dock.size', 'bar.clock24h', 'dock.previews', 'appearance.accent'] }));
    const now = core.state.settings;
    expect([now.dock.size, now.bar.clock24h, now.appearance.accent]).toEqual([48, null, 'blue']);
    expect([now.hub.look, now.dock.magnify], 'what was not named stays').toEqual(['rings', false]);
    // One message to the pages; `dock.previews` was at its usual value and is not among what can be taken back, in the order of the request.
    expect(told.patches).toHaveLength(1);
    expect(told.infos).toBe(1);
    expect((await info()).undo).toEqual({ what: 'reset', names: ['dock.size', 'bar.clock24h', 'appearance.accent'] });
  });

  it('turns down what a reset does not put back, whole, and leaves what could be taken back', async () => {
    await set('dock.size', 72);
    await ask('reset_settings', { paths: ['dock.size'] });
    await set('bar.height', 30);
    const before = structuredClone(core.state.settings);
    for (const [paths, sentence] of [
      [['bar.height', 'dock.pins'], 'dock.pins is not put back by a reset'],
      [['bar.height', 'general.startAtLogin'], 'general.startAtLogin is not put back by a reset'],
      [['bar.height', 'general.hideTaskbar'], 'general.hideTaskbar is not put back by a reset'],
      [['bar.height', 'dock.nothing'], 'no setting named dock.nothing'],
      [['bar.height', 'dock'], 'no setting named dock'],
      [['bar.height', 'dock.pins.0'], 'no setting named dock.pins.0'],
      [[], 'a reset names 1 to 256 settings, not 0'],
    ] as const) {
      expect(await rejection('reset_settings', { paths }), paths.join()).toBe(sentence);
    }
    expect(await rejection('reset_settings', { paths: Array.from({ length: 257 }, () => 'bar.height') })).toBe(
      'a reset names 1 to 256 settings, not 257',
    );
    expect(core.state.settings).toEqual(before);
    expect((await info()).undo).toEqual({ what: 'reset', names: ['dock.size'] });
  });

  it('leaves the reset before it to be taken back when the next one changes nothing, and takes the place of it when it does', async () => {
    await set('dock.size', 72);
    await ask('reset_settings', { paths: ['dock.size'] });
    const told = await heard(() => ask('reset_settings', { paths: ['dock.size', 'dock.size', 'bar.height'] }));
    expect(told).toEqual({ patches: [], infos: 0 });
    expect((await info()).undo).toEqual({ what: 'reset', names: ['dock.size'] });
    await set('bar.height', 30);
    await ask('reset_settings', { paths: ['bar.height'] });
    expect((await info()).undo).toEqual({ what: 'reset', names: ['bar.height'] });
    await ask('undo_settings');
    expect([core.state.settings.bar.height, core.state.settings.dock.size], 'only the last reset is taken back').toEqual([30, 48]);
  });

  it('is taken back for each setting that still has the value of the reset, and a later change stays', async () => {
    await ask('change_settings', { changes: [change('dock.size', 72), change('bar.height', 30), change('dock.autoHide', 'always')] });
    await ask('reset_settings', { paths: ['dock.size', 'bar.height', 'dock.autoHide'] });
    await set('bar.height', 36);
    const told = await heard(() => ask('undo_settings'));
    const now = core.state.settings;
    expect([now.dock.size, now.bar.height, now.dock.autoHide]).toEqual([72, 36, 'always']);
    expect(told.patches).toHaveLength(1);
    expect(told.infos).toBe(1);
    expect((await info()).undo).toBeNull();
  });

  it('tells the pages once when only what can be taken back is different, and nothing of the settings', async () => {
    await set('dock.size', 72);
    await ask('reset_settings', { paths: ['dock.size'] });
    await set('dock.size', 60);
    expect((await info()).undo).toEqual({ what: 'reset', names: ['dock.size'] });
    // The setting was changed since, so the undo puts nothing back: the settings are as they are, and the earlier reset is no more.
    const told = await heard(() => ask('undo_settings'));
    expect(told).toEqual({ patches: [], infos: 1 });
    expect(core.state.settings.dock.size).toBe(60);
    expect((await info()).undo).toBeNull();
  });

  it('is no error, and no message, when there is nothing to take back', async () => {
    await set('dock.size', 72);
    const told = await heard(() => ask('undo_settings'));
    expect(told).toEqual({ patches: [], infos: 0 });
    expect(core.state.settings.dock.size).toBe(72);
    expect((await info()).undo).toBeNull();
  });

  it('is not lost to a change by hand or to several at once', async () => {
    await set('dock.size', 72);
    await ask('reset_settings', { paths: ['dock.size'] });
    await set('bar.height', 31);
    await ask('change_settings', { changes: [change('hub.look', 'list')] });
    expect((await info()).undo).toEqual({ what: 'reset', names: ['dock.size'] });
    await ask('undo_settings');
    expect([core.state.settings.dock.size, core.state.settings.bar.height, core.state.settings.hub.look]).toEqual([72, 31, 'list']);
  });

  it('puts back every setting of a page, whatever kind it is', async () => {
    // One of the sources is the pictures of a folder, which a folder must have been chosen for.
    core.choosing.folder = 'Pictures';
    const names = settingsTable.map((entry) => entry.name).filter((name) => !NOT_RESET.includes(name));
    const chosen: [string, unknown][] = names.map((name) => {
      const entry = entryOf(name)!;
      const words = entry.words ?? [];
      const other: Record<string, unknown> = {
        yes: !entry.default,
        clock: true,
        whole: entry.default === entry.max ? entry.min : entry.max,
        number: entry.default === entry.max ? entry.min : entry.max,
        word: words.filter((word) => word !== entry.default).at(-1),
        list: [...words].reverse().slice(0, 2),
        chord: 'Win+Alt+K',
        pins: entry.default,
        text: 'https://search.example.org/find?q=%s',
      };
      return [name, other[entry.type]];
    });
    for (let at = 0; at < chosen.length; at += MOST_CHANGES) {
      await ask('change_settings', { changes: chosen.slice(at, at + MOST_CHANGES).map(([path, value]) => change(path, value)) });
    }
    for (const [name, value] of chosen) expect(held(name), `${name} is chosen`).toEqual(value);
    await ask('reset_settings', { paths: names });
    for (const name of names) expect(held(name), name).toEqual(entryOf(name)!.default);
    await ask('undo_settings');
    for (const [name, value] of chosen) expect(held(name), `${name} is back`).toEqual(value);
    core.choosing.folder = null;
  });
});
