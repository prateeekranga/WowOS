// What has the person choose in the stand-in core: a settings file to save and to read, the folder of pictures for the wallpaper, and the looks that
// are tried one after the other and taken back with one Undo. The words and the codes are those of the real core (`src-tauri/src/settings_file.rs`,
// `crates/wowos-shell/src/journal.rs`); there is no window to choose in here, so `core.choosing` says what the person does.

import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { AppInfo, ChooseDone, WallpaperInfo } from '../types';
import { startMockCore, type MockCore } from './core';
import { settingsTable, valueOf } from './settings';

let core: MockCore;
let client: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();

beforeAll(() => {
  core = startMockCore();
  client = new BroadcastChannel(MOCK_CHANNEL);
  client.onmessage = (e: MessageEvent<MockMessage>) => {
    if (e.data.t === 'result') waiting.get(e.data.id)?.(e.data);
  };
});

afterAll(() => client.close());

function ask<T = unknown>(command: string, args: Record<string, unknown> = {}, from = 'settings'): Promise<T> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value as T) : reject(new Error(String(m.value)))));
    client.postMessage({ t: 'invoke', id, from, command, args } as MockMessage);
  });
}

async function rejection(command: string, args: Record<string, unknown> = {}, from = 'settings'): Promise<string> {
  try {
    await ask(command, args, from);
  } catch (error) {
    return (error as Error).message;
  }
  throw new Error(`${command} was not refused`);
}

const set = (path: string, value: unknown) => ask('set_setting', { path, value });
const change = (path: string, value: unknown) => ({ path, value });
const held = (name: string) => valueOf(core.state.settings, name);
const undo = async () => (await ask<AppInfo>('get_info')).undo;

/** Every setting at its usual value, nothing to take back, and the person's choices in Windows' window at their usual. */
beforeEach(async () => {
  Object.assign(core.choosing, { answer: 'choose', file: null, folder: null });
  await ask('undo_settings');
  for (const entry of settingsTable) if (entry.reset !== false) await set(entry.name, entry.default);
  await set('search.learn', false);
  await ask('undo_settings');
});

describe('a settings file that is saved and read', () => {
  it('is written from the settings that travel, as text kept where Windows would have put it, and no path is told', async () => {
    await set('dock.size', 72);
    expect(await ask<ChooseDone>('save_settings_file')).toEqual({ did: 'saved' });
    const file = JSON.parse(core.choosing.file!) as { wowos: string; settings: { dock: Record<string, unknown> } };
    expect(file.wowos).toBe('settings');
    expect(file.settings.dock.size).toBe(72);
    expect(file.settings.dock).not.toHaveProperty('pins');
  });

  it('is read back name by name, and what it brought is taken back with one Undo', async () => {
    await ask('change_settings', { changes: [change('dock.size', 72), change('appearance.accent', 'violet'), change('hub.look', 'rings')] });
    await ask('save_settings_file');
    await ask('reset_settings', { paths: ['dock.size', 'appearance.accent', 'hub.look'] });
    await set('bar.height', 33);
    const done = await ask<ChooseDone>('load_settings_file');
    // Everything that travels is in the file, and every value of it is taken: those that already stood so, too.
    expect(done).toEqual({ did: 'loaded', came: settingsTable.filter((entry) => entry.carry !== false).length, left: 0 });
    expect([held('dock.size'), held('appearance.accent'), held('hub.look')]).toEqual([72, 'violet', 'rings']);
    expect(held('bar.height'), 'the file holds the usual height, and it is what was saved').toBe(28);
    // What the file changed, in the order of the table: the settings that already stood as the file says are not among them.
    expect(await undo()).toEqual({ what: 'file', names: ['appearance.accent', 'bar.height', 'dock.size', 'hub.look'] });
    await ask('undo_settings');
    expect([held('dock.size'), held('appearance.accent'), held('hub.look'), held('bar.height')]).toEqual([48, 'blue', 'tiles', 33]);
    expect(await undo()).toBeNull();
  });

  it('never takes what does not travel, whatever the file says, and counts what it left out', async () => {
    core.choosing.file = JSON.stringify({
      wowos: 'settings',
      version: 1,
      settings: {
        dock: { pins: ['stolen'], size: 60 },
        general: { startAtLogin: true, hideTaskbar: false },
        search: { webAddress: 'https://example.com/?q=%s', learn: true, webEngine: 'own' },
        unknown: { group: { deep: 1 } },
      },
    });
    const pins = [...core.state.settings.dock.pins];
    // Eight values: `dock.size` and `search.webEngine` come, and six are left (the pins, the two of `general`, the address, `search.learn`, and a group
    // that no setting has).
    expect(await ask<ChooseDone>('load_settings_file')).toEqual({ did: 'loaded', came: 2, left: 6 });
    expect([held('dock.size'), held('search.webEngine')]).toEqual([60, 'own']);
    expect([held('general.startAtLogin'), held('general.hideTaskbar'), held('search.webAddress'), held('search.learn')]).toEqual([false, true, '', false]);
    expect(core.state.settings.dock.pins).toEqual(pins);
  });

  it('is turned down with the code of what is wrong with the file, and nothing changes', async () => {
    const before = structuredClone(core.state.settings);
    const good = { wowos: 'settings', version: 1, settings: { dock: { size: 60 } } };
    for (const [file, code] of [
      ['not json at all', 'file:not-ours'],
      [JSON.stringify({ ...good, wowos: 'other' }), 'file:not-ours'],
      [JSON.stringify({ ...good, version: 2 }), 'file:newer'],
      [JSON.stringify({ ...good, pad: 'x'.repeat(5 * 1024 * 1024) }), 'file:too-large'],
    ] as const) {
      core.choosing.file = file;
      expect(await rejection('load_settings_file'), code).toBe(code);
    }
    // A file that is not there to be read.
    core.choosing.file = null;
    expect(await rejection('load_settings_file')).toBe('failed');
    expect(core.state.settings).toEqual(before);
    expect(await undo()).toBeNull();
  });

  it('is for the Settings window alone', async () => {
    for (const command of ['save_settings_file', 'load_settings_file', 'choose_pictures']) {
      expect(await rejection(command, {}, 'search'), command).toBe('settings only');
    }
  });

  it('is cancelled by the person, which changes nothing, and refused as busy while a window of the kind is open', async () => {
    core.choosing.answer = 'cancel';
    const before = structuredClone(core.state.settings);
    for (const command of ['save_settings_file', 'load_settings_file', 'choose_pictures']) {
      expect(await ask<ChooseDone>(command), command).toEqual({ did: 'cancelled' });
    }
    expect(core.choosing.file).toBeNull();
    expect(core.state.settings).toEqual(before);
    core.choosing.answer = 'busy';
    for (const command of ['save_settings_file', 'load_settings_file', 'choose_pictures']) {
      expect(await rejection(command), command).toBe('busy');
    }
    expect(core.state.settings).toEqual(before);
  });
});

describe('the pictures of a folder', () => {
  it('cannot be the source before a folder has been chosen, in one change or several, and the code says so', async () => {
    expect(await rejection('set_setting', { path: 'wallpaper.source', value: 'folder' })).toBe('wallpaper:no-folder');
    expect(await rejection('change_settings', { changes: [change('dock.size', 60), change('wallpaper.source', 'folder')] })).toBe('wallpaper:no-folder');
    expect([held('wallpaper.source'), held('dock.size')]).toEqual(['windows', 48]);
  });

  it('is chosen in Windows\' own window, becomes the source, and is told by its name and never by where it is', async () => {
    expect((await ask<WallpaperInfo>('wallpaper_info')).folder).toBeNull();
    expect(await ask<ChooseDone>('choose_pictures')).toEqual({ did: 'chosen' });
    expect(held('wallpaper.source')).toBe('folder');
    const { folder } = await ask<WallpaperInfo>('wallpaper_info');
    expect(folder).toBe(core.choosing.folder);
    expect(folder).toMatch(/^[^\\/:]+$/);
    // From then on the source may be switched back and forth, and a settings file may bring it.
    await set('wallpaper.source', 'windows');
    await set('wallpaper.source', 'folder');
    expect(held('wallpaper.source')).toBe('folder');
  });
});

describe('looks that are tried one after the other', () => {
  const look = (size: number, height: number) => [change('dock.size', size), change('bar.height', height)];

  it('are taken back together, to what there was before the first', async () => {
    await ask('change_settings', { changes: look(60, 30), undo: 'style' });
    expect(await undo()).toEqual({ what: 'style', names: ['dock.size', 'bar.height'] });
    await ask('change_settings', { changes: look(72, 34), undo: 'style' });
    expect(await undo()).toEqual({ what: 'style', names: ['dock.size', 'bar.height'] });
    await ask('undo_settings');
    expect([held('dock.size'), held('bar.height')]).toEqual([48, 28]);
    expect(await undo()).toBeNull();
  });

  it('are kept only when the page says so', async () => {
    await ask('change_settings', { changes: look(60, 30) });
    expect(await undo()).toBeNull();
    await ask('change_settings', { changes: look(72, 34), undo: null });
    expect(await undo()).toBeNull();
    // A reset that is held stays held by a batch that does not ask to be kept.
    await ask('reset_settings', { paths: ['dock.size'] });
    await ask('change_settings', { changes: look(50, 31) });
    expect(await undo()).toEqual({ what: 'reset', names: ['dock.size'] });
  });

  it('are asked for by the word style and no other, and the answer is the same as the core\'s', async () => {
    for (const wrong of ['reset', 'file', 'Style', '', 1]) {
      expect(await rejection('change_settings', { changes: look(60, 30), undo: wrong }), String(wrong)).toBe('undo is style, or it is not said');
    }
    expect(held('dock.size')).toBe(48);
  });

  it('take the place of a reset that was held, and a reset takes the place of them', async () => {
    await set('dock.size', 80);
    await ask('reset_settings', { paths: ['dock.size'] });
    await ask('change_settings', { changes: look(60, 30), undo: 'style' });
    expect(await undo()).toEqual({ what: 'style', names: ['dock.size', 'bar.height'] });
    await ask('reset_settings', { paths: ['dock.size'] });
    expect(await undo()).toEqual({ what: 'reset', names: ['dock.size'] });
  });
});
