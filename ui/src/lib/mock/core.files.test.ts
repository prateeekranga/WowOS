// The stand-in core finds files, opens them, keeps the one list the real core keeps and turns down what the real core turns down,
// so that Search can be tried in a browser and mean what it means in the program. The files are made up (`files.ts`).

import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { DockApp, FilesAnswer } from '../types';
import { startMockCore, type MockCore } from './core';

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

function ask(command: string, args: Record<string, unknown> = {}, from = 'search'): Promise<unknown> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value) : reject(new Error(String(m.value)))));
    client.postMessage({ t: 'invoke', id, from, command, args } as MockMessage);
  });
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const answers = () => events.filter((e) => e.event === 'search://files').map((e) => e.payload as FilesAnswer);

let counter = 1000;
/** Asks for files as the page does, with a request number of its own, and waits for the answer to that request. */
async function find(query: string): Promise<FilesAnswer> {
  const mine = counter++;
  await ask('find_files', { ask: mine, query });
  await wait(220);
  const answer = answers().find((a) => a.ask === mine);
  if (!answer) throw new Error(`no answer for ${query}`);
  return answer;
}

const rejection = async (command: string, args: Record<string, unknown>): Promise<string> => {
  try {
    await ask(command, args);
  } catch (err) {
    return (err as Error).message;
  }
  throw new Error(`${command} was not turned down`);
};

describe('the stand-in finder', () => {
  it('answers with an event that echoes the request, with the best match first and a set to open from', async () => {
    const answer = await find('note');
    expect(answer.query).toBe('note');
    expect(answer.note).toBeNull();
    expect(answer.set).toBeGreaterThan(0);
    expect(answer.hits.length).toBeGreaterThan(0);
    expect(answer.hits.length).toBeLessThanOrEqual(5);
    expect(answer.hits.map((h) => h.row)).toEqual(answer.hits.map((_, i) => i));
    // A name that starts with the word comes before one that only has it inside.
    expect(answer.hits[0]!.name.toLowerCase().startsWith('note')).toBe(true);
  });

  it('echoes the query as the core read it: trimmed, and the same for the page to compare with its own text', async () => {
    expect((await find('  budget  ')).query).toBe('budget');
  });

  it('answers a request that only waits for the finder: the command itself returns at once with nothing', async () => {
    const before = answers().length;
    expect(await ask('find_files', { ask: counter++, query: 'photos' })).toBeNull();
    expect(answers().length).toBe(before);
    await wait(220);
    expect(answers().length).toBe(before + 1);
  });

  it('answers only the newest of requests that follow each other, as the real core does', async () => {
    const [first, second, third] = [counter++, counter++, counter++];
    await ask('find_files', { ask: first, query: 'note' });
    await ask('find_files', { ask: second, query: 'budget' });
    await ask('find_files', { ask: third, query: 'report' });
    await wait(260);
    expect(answers().filter((a) => [first, second, third].includes(a.ask)).map((a) => a.ask)).toEqual([third]);
  });

  it('sends nothing to open for fewer than two characters, and for a word that is nowhere', async () => {
    for (const query of ['', ' ', 'n', ' n ', 'zzqqxx']) {
      const answer = await find(query);
      expect(answer).toMatchObject({ set: 0, hits: [], note: null });
    }
  });

  it('says why there is nothing when asked in the words that make it say so', async () => {
    for (const note of ['busy', 'slow', 'unavailable', 'failed'] as const) {
      expect(await find(`wowos-${note}`)).toMatchObject({ set: 0, hits: [], note });
    }
  });

  it('turns down a request that is not a number and a text', async () => {
    expect(await rejection('find_files', { ask: 'one', query: 'note' })).toMatch(/ask/);
    expect(await rejection('find_files', { ask: Number.NaN, query: 'note' })).toMatch(/ask/);
    expect(await rejection('find_files', { ask: 1, query: 5 })).toMatch(/query/);
    expect(await rejection('find_files', { ask: 1 })).toMatch(/query/);
  });
});

describe('the stand-in opening of a file', () => {
  it('opens a file, and a folder', async () => {
    const files = await find('budget.xlsx');
    expect(await ask('open_file', { set: files.set, row: 0 })).toEqual({ did: 'opened' });
    const folders = await find('reports');
    expect(folders.hits[0]).toMatchObject({ folder: true });
    expect(await ask('open_file', { set: folders.set, row: 0 })).toEqual({ did: 'opened' });
  });

  it('shows what is never started in its folder, and shows any file there when asked to', async () => {
    const programs = await find('setup.exe');
    expect(programs.hits[0]).toMatchObject({ runs: true });
    expect(await ask('open_file', { set: programs.set, row: 0 })).toEqual({ did: 'revealed' });
    const files = await find('budget.xlsx');
    expect(await ask('open_file', { set: files.set, row: 0, reveal: true })).toEqual({ did: 'revealed' });
  });

  it('says that a file is gone when the index was behind the disk', async () => {
    const files = await find('budget 2026');
    expect(await rejection('open_file', { set: files.set, row: 0 })).toBe('gone');
  });

  it('turns down a row of a list that is not the newest, one that is not there, and what is no number', async () => {
    const old = await find('note');
    const current = await find('budget');
    expect(current.set).not.toBe(old.set);
    expect(await rejection('open_file', { set: old.set, row: 0 })).toBe('stale');
    expect(await rejection('open_file', { set: current.set, row: 9 })).toBe('stale');
    expect(await rejection('open_file', { set: current.set, row: -1 })).toBe('stale');
    expect(await rejection('open_file', { set: current.set, row: 0.5 })).toBe('stale');
    expect(await rejection('open_file', { set: String(current.set), row: 0 })).toBe('stale');
    expect(await rejection('open_file', { set: current.set })).toBe('stale');
    expect(await rejection('open_file', {})).toBe('stale');
  });

  it('keeps no list after an answer with nothing in it: the rows of the one before are not there any more', async () => {
    const before = await find('note');
    await find('zzqqxx');
    expect(await rejection('open_file', { set: before.set, row: 0 })).toBe('stale');
  });

  it('keeps no list once Search is dismissed', async () => {
    const found = await find('note');
    await ask('close_surface', { name: 'search' });
    expect(await rejection('open_file', { set: found.set, row: 0 })).toBe('stale');
  });
});

describe('the stand-in with the search for files turned off', () => {
  it('answers with the note and nothing to open, throws away the list, and goes back to finding when turned on', async () => {
    const found = await find('note');
    await ask('set_setting', { path: 'search.files', value: false }, 'settings');
    expect(core.state.settings.search.files).toBe(false);
    expect(await rejection('open_file', { set: found.set, row: 0 })).toBe('off');
    expect(await find('note')).toMatchObject({ set: 0, hits: [], note: 'off' });
    await ask('set_setting', { path: 'search.files', value: true }, 'settings');
    expect((await find('note')).set).toBeGreaterThan(0);
  });
});

describe('the stand-in refusals of a setting', () => {
  const settings = () => JSON.stringify(core.state.settings);

  it('turns down a name that is no setting', async () => {
    const before = settings();
    expect(await rejection('set_setting', { path: 'search.nothing', value: true })).toMatch(/no setting named search\.nothing/);
    expect(await rejection('set_setting', { path: 'nothing', value: true })).toMatch(/no setting named nothing/);
    expect(await rejection('set_setting', { path: 'dock.pins.99', value: 'mail' })).toMatch(/no setting named/);
    expect(settings()).toBe(before);
  });

  it('turns down a group of settings, which is not one setting', async () => {
    const before = settings();
    expect(await rejection('set_setting', { path: 'search', value: { files: false } })).toMatch(/group of settings/);
    expect(await rejection('set_setting', { path: 'bar', value: 1 })).toMatch(/group of settings/);
    expect(settings()).toBe(before);
  });

  it('turns down a value of the wrong kind', async () => {
    const before = settings();
    expect(await rejection('set_setting', { path: 'search.files', value: 'yes' })).toMatch(/invalid type/);
    expect(await rejection('set_setting', { path: 'bar.height', value: 'tall' })).toMatch(/invalid type/);
    expect(await rejection('set_setting', { path: 'bar.clock24h', value: 'yes' })).toMatch(/invalid type/);
    expect(await rejection('set_setting', { path: 'search.shortcut', value: 5 })).toMatch(/invalid type/);
    expect(settings()).toBe(before);
  });

  it('takes the three states of the clock, which follows Windows when it is null', async () => {
    for (const value of [true, false, null]) {
      await ask('set_setting', { path: 'bar.clock24h', value }, 'settings');
      expect(core.state.settings.bar.clock24h).toBe(value);
    }
  });

  it('takes the list of pins that is already there and changes nothing, and turns down another', async () => {
    const pins = [...core.state.settings.dock.pins];
    const before = events.length;
    await ask('set_setting', { path: 'dock.pins', value: pins }, 'settings');
    await wait(20);
    expect(events.slice(before)).toEqual([]);
    expect(await rejection('set_setting', { path: 'dock.pins', value: [...pins].reverse() })).toMatch(/pin_app/);
    expect(core.state.settings.dock.pins).toEqual(pins);
  });

  it('turns down a chord that cannot open Search, and takes none at all', async () => {
    expect(await rejection('set_setting', { path: 'search.shortcut', value: 'Ctrl+K' })).toBe('"Ctrl+K" cannot be the shortcut for Search');
    expect(core.state.settings.search.shortcut).toBe('Alt+Space');
    await ask('set_setting', { path: 'search.shortcut', value: '' }, 'settings');
    expect(core.state.settings.search.shortcut).toBe('');
    await ask('set_setting', { path: 'search.shortcut', value: 'Alt+Space' }, 'settings');
    expect(await rejection('set_setting', { path: 'overview.shortcut', value: 'Win+Up' })).toBe('"Win+Up" cannot be the shortcut for All Windows');
    expect(core.state.settings.overview.shortcut).toBe('Win+Ctrl+Up');
  });

  it('sends nothing when the value is the one it was', async () => {
    const before = events.length;
    await ask('set_setting', { path: 'search.files', value: true }, 'settings');
    await wait(20);
    expect(events.slice(before)).toEqual([]);
  });
});

describe('the stand-in dock', () => {
  const app = (id: string) => core.state.dock.find((i): i is DockApp => i.kind === 'app' && i.id === id)!;

  it('says so when an app cannot be started, once it has stopped hopping, and does not run it', async () => {
    const store = app('store');
    expect(store.running).toBe(false);
    const before = events.length;
    await ask('activate_app', { id: 'store' }, 'dock');
    await wait(1700);
    const failed = events.slice(before).filter((e) => e.event === 'dock://start-failed');
    expect(failed).toHaveLength(1);
    expect(failed[0]!.payload).toEqual({ id: 'store', name: store.name, files: false });
    expect(app('store').running).toBe(false);
    expect(app('store').launching).toBe(false);
  }, 10_000);

  it('hides the others only around an app that is running', async () => {
    const minimised = () => core.state.dock.flatMap((i) => (i.kind === 'app' ? i.windows.filter((w) => w.minimized).length : 0)).reduce((a, b) => a + b, 0);
    const before = minimised();
    expect(app('store').running).toBe(false);
    await ask('hide_others', { id: 'store' }, 'dock');
    expect(minimised()).toBe(before);
    await ask('hide_others', { id: null }, 'dock');
    expect(minimised()).toBe(before);
    expect(app('browser').running).toBe(true);
    await ask('hide_others', { id: 'browser' }, 'dock');
    expect(minimised()).toBeGreaterThan(before);
    expect(app('browser').windows.some((w) => w.minimized)).toBe(false);
  });
});
