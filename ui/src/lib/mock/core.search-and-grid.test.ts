// What Search and the App Grid have had since 0.3.0 in the stand-in core: what Search is used to open, the look at a file beside its list, the apps
// that are hidden from the grid, the app that was first in view, and the grid that has no picture behind it. The words and the codes are those of the
// real core (`src-tauri/src/used.rs`, `peek.rs`, `app_grid.rs`, `overlays.rs`).

import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { AppGridInfo, FilesAnswer, Peek, SurfaceName, SurfaceShow } from '../types';
import { startMockCore, type MockHost } from './core';
import { settingsTable } from './settings';

let page: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();
let told: { to: string; event: string; payload: unknown }[] = [];

const host: MockHost = {
  showPanel: () => 'data:glass',
  hidePanel: () => undefined,
  screen: () => ({ width: 1536, height: 960, dock: { x: 0, y: 820, width: 1536, height: 140 } }),
  showPreviews: (shown) => shown && 'data:glass',
  windowRect: () => ({ x: 0, y: 28, width: 1536, height: 850 }),
  workArea: () => ({ x: 0, y: 28, width: 1536, height: 850 }),
  showQuick: (shown) => shown && 'data:glass',
  showOverview: () => undefined,
  openSurface: () => undefined,
  showSurface: () => undefined,
  backdropFor: () => 'data:glass',
  closeSurface: () => undefined,
  themeChanged: () => undefined,
  fileWords: () => undefined,
};

beforeAll(() => {
  startMockCore(host);
  page = new BroadcastChannel(MOCK_CHANNEL);
  page.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'result') waiting.get(m.id)?.(m);
    else if (m.t === 'event') told.push({ to: m.to, event: m.event, payload: m.payload });
  };
});

afterAll(() => page.close());

function ask<T = unknown>(command: string, args: Record<string, unknown> = {}, from: SurfaceName = 'settings'): Promise<T> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value as T) : reject(new Error(String(m.value)))));
    page.postMessage({ t: 'invoke', id, from, command, args } satisfies MockMessage);
  });
}

async function rejection(command: string, args: Record<string, unknown>, from: SurfaceName = 'settings'): Promise<string> {
  try {
    await ask(command, args, from);
  } catch (error) {
    return (error as Error).message;
  }
  throw new Error(`${command} was not refused`);
}

const set = (path: string, value: unknown) => ask('set_setting', { path, value });
const pause = (ms = 20) => new Promise((resolve) => setTimeout(resolve, ms));
const heard = <T>(to: string, event: string) => told.filter((e) => e.to === to && e.event === event).map((e) => e.payload as T);

beforeEach(async () => {
  await ask('run_action', { id: 'open-settings' }, 'bar');
  for (const entry of settingsTable) if (entry.reset !== false) await set(entry.name, entry.default);
  await set('search.learn', false);
  await ask('forget_used');
  for (const app of (await ask<AppGridInfo>('app_grid')).apps.filter((one) => one.hidden)) await ask('grid_hide', { id: app.id, hidden: false }, 'grid');
  await ask('grid_at', { id: null }, 'grid');
  await pause();
  told = [];
});

/** What Search is told when it opens. */
async function opened(): Promise<SurfaceShow> {
  const mark = heard('search', 'surface://show').length;
  await ask('surface_loaded', {}, 'search');
  await ask('run_action', { id: 'open-search' }, 'bar');
  await pause();
  const all = heard<SurfaceShow>('search', 'surface://show');
  expect(all.length, 'it was shown').toBeGreaterThan(mark);
  await ask('close_surface', { name: 'search' }, 'dock');
  return all.at(-1)!;
}

describe('what Search is used to open', () => {
  it('is told nothing while learning is off, and what is noted is ignored without a word', async () => {
    expect((await opened()).used).toEqual([]);
    await ask('note_used', { what: 'app:notes' }, 'search');
    // Not even junk is turned down while it is off: nothing is looked at.
    await ask('note_used', { what: 'file:C:\\secret.txt' }, 'search');
    await set('search.learn', true);
    expect((await opened()).used).toEqual([]);
  });

  it('keeps what may be learned, the heaviest first, and tells Search of it when it opens', async () => {
    await set('search.learn', true);
    for (const what of ['app:notes', 'app:chess', 'app:notes', 'item:files', 'setting:ms-settings:display', 'action:open-grid']) {
      await ask('note_used', { what }, 'search');
    }
    const { used } = await opened();
    expect(used).toEqual([
      { what: 'app:notes', weight: 2 },
      { what: 'action:open-grid', weight: 1 },
      { what: 'app:chess', weight: 1 },
      { what: 'item:files', weight: 1 },
      { what: 'setting:ms-settings:display', weight: 1 },
    ]);
  });

  it('turns down what must never be kept: a file, a window, a sum, something typed, a power action, an app that is not here', async () => {
    await set('search.learn', true);
    for (const what of [
      'file:0123456789abcdef',
      'window:12',
      'answer:2+2',
      'web:cats',
      'action:shutdown',
      'action:quit-all',
      'item:documents',
      'app:no-such-app',
      'app:',
      'setting:https://example.com',
      'setting:ms-settings:',
      'setting:ms-settings:a b',
      'nothing',
      '',
      'app:notes\u0007',
      `app:${'x'.repeat(300)}`,
    ]) {
      expect(await rejection('note_used', { what }, 'search'), JSON.stringify(what)).toBe('not learned');
    }
    expect(await rejection('note_used', { what: 7 }, 'search')).toBe('not learned');
    expect((await opened()).used).toEqual([]);
  });

  it('is noted by Search alone, and forgotten by Settings alone', async () => {
    await set('search.learn', true);
    expect(await rejection('note_used', { what: 'app:notes' }, 'settings')).toBe('search only');
    expect(await rejection('note_used', { what: 'app:notes' }, 'grid')).toBe('search only');
    await ask('note_used', { what: 'app:notes' }, 'search');
    expect(await rejection('forget_used', {}, 'search')).toBe('settings only');
    expect((await opened()).used).toHaveLength(1);
    await ask('forget_used');
    expect((await opened()).used).toEqual([]);
  });

  it('is forgotten when learning is switched off, and what comes after starts from nothing', async () => {
    await set('search.learn', true);
    await ask('note_used', { what: 'app:notes' }, 'search');
    await set('search.learn', false);
    await set('search.learn', true);
    expect((await opened()).used).toEqual([]);
  });

  it('is at most a hundred things told, the heaviest, and of the rest the ones that come first by name', async () => {
    await set('search.learn', true);
    await ask('note_used', { what: 'app:notes' }, 'search');
    await ask('note_used', { what: 'app:notes' }, 'search');
    for (let page = 0; page < 130; page++) await ask('note_used', { what: `setting:ms-settings:page-${String(page).padStart(3, '0')}` }, 'search');
    const used = (await opened()).used ?? [];
    expect(used).toHaveLength(100);
    expect(used[0]).toEqual({ what: 'app:notes', weight: 2 });
    expect(used.at(-1)).toEqual({ what: 'setting:ms-settings:page-098', weight: 1 });
  });
});

describe('the look at a file beside the list in Search', () => {
  /** The set that Search is told of for `query`, and its rows by name. */
  async function listed(query: string): Promise<{ set: number; names: string[] }> {
    const mark = heard<FilesAnswer>('search', 'search://files').length;
    await ask('find_files', { ask: mark + 1, query }, 'search');
    for (let tries = 0; tries < 100 && heard('search', 'search://files').length === mark; tries++) await pause(10);
    const answer = heard<FilesAnswer>('search', 'search://files').at(-1)!;
    return { set: answer.set, names: answer.hits.map((hit) => hit.name) };
  }

  it('says what Quick Preview says without opening: the kind, the size and date, and the app that would open it', async () => {
    const { set: kept, names } = await listed('notes.txt');
    expect(names).toEqual(['Notes.txt']);
    const peek = await ask<Peek>('peek_file', { set: kept, row: 0 }, 'search');
    expect(peek.here).toBe(true);
    expect(peek.typeName).not.toBe('');
    expect(peek.modified).not.toBeNull();
    // A text has its beginning and no picture; the way to open it is told.
    expect([peek.picture, peek.pixels, peek.items]).toEqual([null, null, null]);
    expect(peek.text).not.toBeNull();
    expect(peek.app).not.toBeNull();
  });

  it('has a folder counted, a picture of a file asked for by a word, and no app for what only runs', async () => {
    const folder = await listed('reports');
    expect(folder.names).toEqual(['Reports']);
    const reports = await ask<Peek>('peek_file', { set: folder.set, row: 0 }, 'search');
    expect(reports.items).not.toBeNull();
    expect([reports.picture, reports.text, reports.app, reports.pixels]).toEqual([null, null, null, null]);
    const program = await listed('setup.exe');
    const setup = await ask<Peek>('peek_file', { set: program.set, row: 0 }, 'search');
    expect(setup.picture).toMatch(/^file:[0-9a-f]{16}$/);
    expect(setup.app).toBeNull();
  });

  it('reads nothing from a server: the answer says that nothing is here', async () => {
    const found = await listed('roadmap');
    expect(found.names).toEqual(['Roadmap.pptx']);
    expect(await ask<Peek>('peek_file', { set: found.set, row: 0 }, 'search')).toEqual({
      typeName: '',
      size: null,
      modified: null,
      items: null,
      pixels: null,
      here: false,
      text: null,
      more: false,
      picture: null,
      app: null,
    });
  });

  it('is refused with the code of why: not the set that is kept, a file that is gone, finding files off, a page that is not Search', async () => {
    const found = await listed('notes.txt');
    expect(await rejection('peek_file', { set: found.set + 1, row: 0 }, 'search')).toBe('stale');
    expect(await rejection('peek_file', { set: found.set, row: 7 }, 'search')).toBe('stale');
    expect(await rejection('peek_file', { set: -1, row: 0 }, 'search')).toBe('stale');
    expect(await rejection('peek_file', { set: found.set, row: 1.5 }, 'search')).toBe('stale');
    expect(await rejection('peek_file', { set: found.set, row: 0 }, 'settings')).toBe('search only');
    const gone = await listed('budget 2026');
    expect(await rejection('peek_file', { set: gone.set, row: 0 }, 'search')).toBe('gone');
    await set('search.files', false);
    expect(await rejection('peek_file', { set: found.set, row: 0 }, 'search')).toBe('off');
  });
});

describe('the apps that are hidden from the App Grid', () => {
  it('are marked in the list and only those, and Search still lists them', async () => {
    const before = (await ask<AppGridInfo>('app_grid')).apps;
    expect(before.some((app) => 'hidden' in app)).toBe(false);
    await ask('grid_hide', { id: 'notes', hidden: true }, 'grid');
    await ask('grid_hide', { id: 'chess', hidden: true }, 'settings');
    const after = (await ask<AppGridInfo>('app_grid')).apps;
    expect(after.filter((app) => app.hidden).map((app) => app.id).sort()).toEqual(['chess', 'notes']);
    expect(after.filter((app) => !app.hidden).every((app) => !('hidden' in app))).toBe(true);
    expect(after.length).toBe(before.length);
    expect((await ask<{ id: string }[]>('list_apps')).length, 'Search has them still').toBe(before.length);
  });

  it('are told to every page once when the list changes, and nothing when it does not', async () => {
    await ask('grid_hide', { id: 'notes', hidden: true }, 'grid');
    await pause();
    expect(heard('*', 'apps://changed')).toHaveLength(1);
    await ask('grid_hide', { id: 'notes', hidden: true }, 'grid');
    await ask('grid_hide', { id: 'chess', hidden: false }, 'grid');
    await pause();
    expect(heard('*', 'apps://changed')).toHaveLength(1);
    await ask('grid_hide', { id: 'notes', hidden: false }, 'grid');
    await pause();
    expect(heard('*', 'apps://changed')).toHaveLength(2);
    expect((await ask<AppGridInfo>('app_grid')).apps.some((app) => app.hidden)).toBe(false);
  });

  it('are hidden by the App Grid and Settings alone, and only an app that is installed can be hidden', async () => {
    expect(await rejection('grid_hide', { id: 'notes', hidden: true }, 'search')).toBe('only for the App Grid and Settings');
    expect(await rejection('grid_hide', { id: 'no-such-app', hidden: true }, 'grid')).toBe('not an app');
    expect(await rejection('grid_hide', { id: '', hidden: true }, 'grid')).toBe('not an app');
    expect(await rejection('grid_hide', { id: 'x'.repeat(1025), hidden: false }, 'grid')).toBe('not an app');
    expect(await rejection('grid_hide', { id: 7, hidden: true }, 'grid')).toBe('not an app');
    // Bringing back what was never hidden is not a fault.
    await ask('grid_hide', { id: 'no-such-app', hidden: false }, 'grid');
  });
});

describe('the App Grid when it opens', () => {
  async function gridShown(): Promise<SurfaceShow> {
    const mark = heard('grid', 'surface://show').length;
    await ask('surface_loaded', {}, 'grid');
    await ask('open_item', { id: 'grid' }, 'dock');
    await pause();
    const all = heard<SurfaceShow>('grid', 'surface://show');
    expect(all.length, 'it was shown').toBeGreaterThan(mark);
    await ask('close_surface', { name: 'grid' }, 'dock');
    return all.at(-1)!;
  }

  it('is told which app was first in view when it was put away, and none at first', async () => {
    expect((await gridShown()).at).toBeNull();
    await ask('grid_at', { id: 'notes' }, 'grid');
    expect((await gridShown()).at).toBe('notes');
    await ask('grid_at', { id: null }, 'grid');
    expect((await gridShown()).at).toBeNull();
  });

  it('is told that by its own page only, and nothing that is not an id', async () => {
    expect(await rejection('grid_at', { id: 'notes' }, 'settings')).toBe('only for the App Grid');
    expect(await rejection('grid_at', { id: 'notes' }, 'search')).toBe('only for the App Grid');
    for (const id of ['', 'x'.repeat(1025), 'no\u0007te', 7]) expect(await rejection('grid_at', { id }, 'grid'), JSON.stringify(id)).toBe('not an app');
    expect((await gridShown()).at).toBeNull();
  });

  it('has a picture of the wallpaper behind it, and none behind a plain background', async () => {
    expect((await gridShown()).backdrop).toBe('data:glass');
    await set('appGrid.background', 'plain');
    const plain = await gridShown();
    expect(plain.backdrop).toBeNull();
    // The rest of what it is told stays: the dark glass it is drawn on and the strip of the dock.
    expect([plain.scheme, plain.dock]).toEqual(['dark', expect.objectContaining({ width: 1536 })]);
    await set('appGrid.background', 'wallpaper');
    expect((await gridShown()).backdrop).toBe('data:glass');
  });
});

