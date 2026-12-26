// A click on the design that is chosen already changes no setting: the page writes `wallpaper.source` = `drawn` once more, and the stand-in core takes
// that, as the real one does (`after_choice` of `src-tauri/src/commands.rs`), for a wish while another picture is up. Which of the ways of writing
// settings count as a click is seen here; what the worker then does is in `wallpaper.test.ts`.

import { afterAll, beforeAll, expect, it, vi } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { WallpaperInfo } from '../types';
import { startMockCore, type MockCore } from './core';
import { DRAW_MS } from './wallpaper';

let core: MockCore;
let client: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();

beforeAll(() => {
  vi.stubGlobal('location', { search: '?wallpaper=other' });
  core = startMockCore();
  client = new BroadcastChannel(MOCK_CHANNEL);
  client.onmessage = (e: MessageEvent<MockMessage>) => {
    if (e.data.t === 'result') waiting.get(e.data.id)?.(e.data);
  };
});

afterAll(() => {
  client.close();
  vi.unstubAllGlobals();
});

function ask<T = unknown>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value as T) : reject(new Error(String(m.value)))));
    client.postMessage({ t: 'invoke', id, from: 'settings', command, args } as MockMessage);
  });
}

const state = async () => (await ask<WallpaperInfo>('wallpaper_info')).state;

it('is a wish when a page writes the source as drawn once more, and nothing else that leaves the settings as they are is one', async () => {
  await vi.waitFor(() => expect(core.state.settings.wallpaper.source).toBe('drawn'));
  expect(await state()).toBe('other');
  // The same values of anything else, a reset that changes nothing, and Undo.
  await ask('set_setting', { path: 'wallpaper.design', value: core.state.settings.wallpaper.design });
  await ask('change_settings', { changes: [{ path: 'general.quickPreview', value: !core.state.settings.general.quickPreview }] });
  await ask('reset_settings', { paths: ['wallpaper.design'] });
  await ask('undo_settings');
  expect(await state()).toBe('other');
  const settings = structuredClone(core.state.settings);
  await ask('change_settings', { changes: [{ path: 'wallpaper.source', value: 'drawn' }] });
  expect(core.state.settings).toEqual(settings);
  expect(await state()).toBe('drawing');
  await new Promise((resolve) => setTimeout(resolve, DRAW_MS + 50));
  expect(await state()).toBe('idle');
  // It is up: the click once more does nothing.
  await ask('set_setting', { path: 'wallpaper.source', value: 'drawn' });
  expect(await state()).toBe('idle');
});
