// The App Grid in the stand-in core: it keeps how the person has arranged the apps, and tidies it by the rules of the real one
// (`clean_grid` in `crates/wowos-shell/src/settings.rs`, where the same cases are tested).

import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { AppGridInfo, GridItem, SurfaceShow } from '../types';
import { startMockCore } from './core';

let client: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();

beforeAll(() => {
  startMockCore();
  client = new BroadcastChannel(MOCK_CHANNEL);
  client.onmessage = (e: MessageEvent<MockMessage>) => {
    if (e.data.t === 'result') waiting.get(e.data.id)?.(e.data);
  };
});

beforeEach(() => ask('arrange_apps', { items: [] }));

afterAll(() => client.close());

function ask<T = unknown>(command: string, args: Record<string, unknown> = {}, from = 'grid'): Promise<T> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value as T) : reject(new Error(String(m.value)))));
    client.postMessage({ t: 'invoke', id, from, command, args } as MockMessage);
  });
}

/** What is there after the page has sent `items`. */
async function kept(items: unknown): Promise<GridItem[]> {
  await ask('arrange_apps', { items });
  return (await ask<AppGridInfo>('app_grid')).items;
}

describe('the App Grid', () => {
  it('shows the installed apps by name, and nothing is arranged at first', async () => {
    const { apps, items } = await ask<AppGridInfo>('app_grid');
    expect(items).toEqual([]);
    expect(apps.length).toBeGreaterThan(40);
    expect(apps.map((app) => app.name)).toEqual(apps.map((app) => app.name).toSorted((a, b) => a.localeCompare(b)));
  });

  it('keeps an order and folders', async () => {
    const items: GridItem[] = ['notes', { name: 'Work', apps: ['mail', 'calendar'] }, 'chess'];
    expect(await kept(items)).toEqual(items);
  });

  it('has each app once, no folder without an app, and names that can be shown', async () => {
    expect(await kept(['notes', '', 'notes', { name: ' Two\u0007  ', apps: ['notes', 'mail', 'mail'] }, { name: 'None', apps: ['notes'] }, { name: 'x'.repeat(80), apps: ['chess'] }])).toEqual([
      'notes',
      { name: 'Two', apps: ['mail'] },
      { name: 'x'.repeat(60), apps: ['chess'] },
    ]);
  });

  it('keeps an app that is not installed: it may come back', async () => {
    expect(await kept(['gone', 'notes'])).toEqual(['gone', 'notes']);
  });

  it('is told where the dock is on its display, and which app has a place of its own there', async () => {
    const shown: SurfaceShow[] = [];
    const hear = (e: MessageEvent<MockMessage>) => {
      if (e.data.t === 'event' && e.data.to === 'grid' && e.data.event === 'surface://show') shown.push(e.data.payload as SurfaceShow);
    };
    client.addEventListener('message', hear);
    await ask('surface_loaded');
    await ask('open_item', { id: 'grid' }, 'dock');
    // The answer and the event are messages of the same channel, so the one that was sent first is there first.
    expect(shown.map((show) => show.dock)).toEqual([{ x: 0, y: 960 - 75, width: 1536, height: 75 }]);
    client.removeEventListener('message', hear);
    const { apps } = await ask<AppGridInfo>('app_grid');
    expect(apps.filter((app) => app.fixed).map((app) => app.name)).toEqual(['Files']);
    await expect(ask('move_dock_app', { id: apps.find((app) => app.fixed)!.id, before: null })).rejects.toThrow('cannot be moved');
  });

  it('keeps the place and the folder of an app that is hidden, and has it there again when it is shown', async () => {
    const items: GridItem[] = ['chess', { name: 'Work', apps: ['mail', 'notes', 'calendar'] }, 'clock'];
    await ask('arrange_apps', { items });
    await ask('grid_hide', { id: 'notes', hidden: true }, 'grid');
    const hidden = await ask<AppGridInfo>('app_grid');
    expect(hidden.apps.find((app) => app.id === 'notes')?.hidden).toBe(true);
    expect(hidden.items).toEqual(items);
    // Something is moved meanwhile, as the page does with the apps that it can see: the hidden one is still in the folder, in the same place.
    const moved: GridItem[] = ['clock', 'chess', { name: 'Work', apps: ['mail', 'notes', 'calendar'] }];
    expect(await kept(moved)).toEqual(moved);
    await ask('grid_hide', { id: 'notes', hidden: false }, 'settings');
    expect((await ask<AppGridInfo>('app_grid')).items).toEqual(moved);
  });

  it('is arranged by its own page only, and changes nothing for what makes no sense', async () => {
    await ask('arrange_apps', { items: ['notes'] });
    await expect(ask('arrange_apps', { items: [] }, 'dock')).rejects.toThrow('only for the App Grid');
    for (const items of [undefined, 'notes', [1], [{ name: 'Work' }], [{ name: 1, apps: [] }], [{ name: 'Work', apps: [2] }]]) {
      await expect(ask('arrange_apps', { items })).rejects.toThrow('GridItem');
    }
    expect((await ask<AppGridInfo>('app_grid')).items).toEqual(['notes']);
  });
});
