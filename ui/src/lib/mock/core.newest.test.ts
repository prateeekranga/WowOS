// The newest files of a folder in the dock: the stand-in core opens their panel, keeps the list for as long as that is open, and opens or shows
// a file as the real core does (`src-tauri/src/newest.rs`, `open_newest_file`), so that the panel can be tried in a browser.

import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { NewestRequest, PanelClosed, PanelShow } from '../types';
import { startMockCore, type MockCore } from './core';
import { NEWEST_ALL } from './files';

let core: MockCore;
let client: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();
let events: { to: string; event: string; payload: unknown }[] = [];

beforeAll(() => {
  core = startMockCore();
  client = new BroadcastChannel(MOCK_CHANNEL);
  client.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'result') waiting.get(m.id)?.(m);
    else if (m.t === 'event') events.push({ to: m.to, event: m.event, payload: m.payload });
  };
});

beforeEach(async () => {
  await ask('close_panel');
  events = [];
});

afterAll(() => client.close());

function ask<T = unknown>(command: string, args: Record<string, unknown> = {}, from = 'dock'): Promise<T> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value as T) : reject(new Error(String(m.value)))));
    client.postMessage({ t: 'invoke', id, from, command, args } as MockMessage);
  });
}

const anchor = { rect: { x: 900, y: 60, width: 48, height: 48 }, side: 'above', align: 'center' };
const payloads = <T,>(event: string) => events.filter((e) => e.event === event).map((e) => e.payload as T);

/** Opens the panel as the dock does, and gives back what the panel's page was asked to draw. */
async function open(id = 'downloads'): Promise<{ token: number; show: PanelShow; request: NewestRequest }> {
  const token = await ask<number>('open_newest', { id, anchor });
  const show = payloads<PanelShow>('panel://show').at(-1)!;
  return { token, show, request: show.request as NewestRequest };
}

describe('the newest files of Downloads', () => {
  it('open in a panel of the dock, with names and pictures and no path', async () => {
    const { token, show, request } = await open();
    expect(show).toMatchObject({ token, side: 'above', align: 'center' });
    expect(request).toMatchObject({ kind: 'newest', name: 'Downloads', all: NEWEST_ALL });
    expect(request.files).toHaveLength(15);
    for (const file of request.files) {
      expect(Object.keys(file).sort()).toEqual(['folder', 'icon', 'name', 'picture', 'runs']);
      expect(file.icon).toMatch(/^(?:folder|ext:[a-z0-9]*)$/);
      if (file.picture !== null) expect(file.picture).toMatch(/^file:[0-9a-f]{16}$/);
      if (file.folder) expect(file.picture).toBeNull();
    }
    // The icon is 60 pixels down in the dock's window, which begins 820 pixels down; the bar is 28 high.
    expect(show.clear).toBe(820 + 60 - 28 - 12 - 6);
    // What the bar and the dock leave to windows, which the core says as well: a long menu is held to it.
    expect(show.room).toBe(820 - 28);
  });

  it('are opened from the list that is on show, and the panel closes', async () => {
    const { token, request } = await open();
    await ask('open_newest_file', { set: request.set, row: 0 }, 'panel');
    expect(payloads<PanelClosed>('panel://closed')).toEqual([{ token, value: null }]);
    // The list went with the panel.
    await expect(ask('open_newest_file', { set: request.set, row: 0 }, 'panel')).rejects.toThrow('stale');
  });

  it('are not opened from another list, or when there is no such file', async () => {
    const { request } = await open();
    for (const args of [
      { set: request.set + 1, row: 0 },
      { set: request.set, row: 15 },
      { set: request.set, row: -1 },
      { set: request.set, row: 0.5 },
      { set: null, row: 0 },
    ]) {
      await expect(ask('open_newest_file', args, 'panel')).rejects.toThrow('stale');
    }
    expect(payloads('panel://closed')).toEqual([]);
  });

  it('that are gone are named by the dock, since the panel has closed', async () => {
    const { request } = await open();
    const row = request.files.findIndex((file) => file.name === 'Invoice 0317.pdf');
    await ask('open_newest_file', { set: request.set, row }, 'panel');
    expect(payloads('dock://start-failed')).toEqual([{ id: 'downloads', name: 'Invoice 0317.pdf', files: false }]);
  });

  it('are those of a folder that is kept in the dock when it is asked for, under its name', async () => {
    await ask('add_dock_folder');
    const folder = core.state.dock.find((item) => item.kind === 'folder')!;
    const { request } = await open(folder.id);
    expect(request).toMatchObject({ kind: 'newest', name: 'Projects', all: 4 });
    // What cannot be opened is said at the folder that it is in.
    const row = request.files.findIndex((file) => file.name === 'Invoice 0317.pdf');
    if (row >= 0) await ask('open_newest_file', { set: request.set, row }, 'panel');
    expect(payloads<{ id: string }>('dock://start-failed').map(({ id }) => id)).toEqual(row >= 0 ? [folder.id] : []);
    await ask('remove_dock_folder', { id: folder.id });
    for (const id of [folder.id, 'bin', 'notes', undefined]) await expect(ask('open_newest', { id, anchor })).rejects.toThrow('unknown folder');
  });

  it('give way to a menu, and the list goes with them', async () => {
    const { token, request } = await open();
    const menu = await ask<number>('open_panel', { request: { kind: 'menu', menu: { entries: [] } }, anchor });
    expect(payloads<PanelClosed>('panel://closed')).toEqual([{ token, value: null }]);
    await expect(ask('open_newest_file', { set: request.set, row: 0 }, 'panel')).rejects.toThrow('stale');
    expect(menu).not.toBe(token);
  });
});
