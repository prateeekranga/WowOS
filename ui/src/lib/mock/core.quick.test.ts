// The file that is selected in File Explorer, large: the stand-in core shows it, goes on to another file and puts it away as the real
// core does (`src-tauri/src/quick.rs`), so that the page can be tried in a browser.

import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import { shapeOf } from '../quick';
import type { FilesAnswer, NewestRequest, PanelPlacement, PanelShow, QuickShow, SurfaceName } from '../types';
import { startMockCore, type MockCore, type MockHost, type MockQuick } from './core';
import { MOCK_FILES, mockFound, mockLike } from './quick';

let core: MockCore;
let page: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();
/** What the page was asked to draw, and how often it was told to put it away. */
let drawn: QuickShow[] = [];
let hidden = 0;
/** What the other pages were told, in order. */
let told: { to: string; event: string; payload: unknown }[] = [];
/** What is on the stage. */
let shown: MockQuick | null = null;
const DESK = { x: 0, y: 28, width: 1536, height: 850 };

const host: MockHost = {
  showPanel: () => null,
  hidePanel: () => undefined,
  screen: () => ({ width: 1536, height: 960, dock: { x: 0, y: 820, width: 1536, height: 140 } }),
  showPreviews: () => null,
  windowRect: () => DESK,
  workArea: () => DESK,
  showQuick: (quick) => {
    shown = quick;
    return quick && 'data:glass';
  },
  showOverview: () => undefined,
  openSurface: () => undefined,
  showSurface: () => undefined,
  backdropFor: () => null,
  closeSurface: () => undefined,
  themeChanged: () => undefined,
  fileWords: () => undefined,
};

beforeAll(() => {
  core = startMockCore(host);
  page = new BroadcastChannel(MOCK_CHANNEL);
  page.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'result') waiting.get(m.id)?.(m);
    if (m.t !== 'event') return;
    if (m.to !== 'quick') return void told.push({ to: m.to, event: m.event, payload: m.payload });
    if (m.event === 'quick://show') drawn.push(m.payload as QuickShow);
    if (m.event === 'quick://hide') hidden++;
  };
});
afterAll(() => page.close());

const pause = (ms = 20) => new Promise((resolve) => setTimeout(resolve, ms));
/** Until this is so, for two seconds at most: a computer that is busy hands a message over later than the stand-in sent it. */
async function until(so: () => boolean): Promise<void> {
  for (let tries = 0; tries < 200 && !so(); tries++) await pause(10);
}
/** Long enough for the stand-in to have read the file, and for the page to have been told. */
const read = async () => {
  await pause(180);
  await until(() => drawn.at(-1)?.reading === false);
};

function ask<T = unknown>(command: string, args: Record<string, unknown> = {}, from: SurfaceName = 'quick'): Promise<T> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value as T) : reject(new Error(String(m.value)))));
    page.postMessage({ t: 'invoke', id, from, command, args } satisfies MockMessage);
  });
}

beforeEach(async () => {
  core.explorerKey('escape');
  await ask('close_panel');
  await ask('close_surface', { name: 'search' }, 'search');
  // One that was on the stage fades before it goes.
  await until(() => shown === null);
  await pause();
  [drawn, hidden, shown, told] = [[], 0, null, []];
});

/** Shows the file with this name, going there with the arrow keys. */
async function open(name: string): Promise<QuickShow> {
  core.explorerKey('space');
  for (let i = 1; i <= MOCK_FILES; i++) {
    await until(() => drawn.length >= i);
    if (drawn.at(-1)?.name === name) break;
    core.explorerKey('next');
  }
  await read();
  expect(drawn.at(-1)?.name).toBe(name);
  return drawn.at(-1)!;
}

describe('the file that is selected in File Explorer', () => {
  it('is shown at once, and what is in it when it has been read', async () => {
    core.explorerKey('space');
    await read();
    expect(drawn.map(({ name, reading, text }) => [name, reading, text?.slice(0, 9) ?? null])).toEqual([
      ['Letter.txt', true, null],
      ['Letter.txt', false, 'Dear Mara'],
    ]);
    expect(drawn[1]!.token).toBeGreaterThan(drawn[0]!.token);
    expect(drawn[1]!.room).toEqual({ width: 1536, height: 850 });
  });

  it('is in the middle of what windows may use, and never larger', async () => {
    const { token } = await open('Letter.txt');
    expect(await ask<PanelPlacement>('quick_ready', { token, width: 800, height: 600, pad: 28 })).toEqual({ backdrop: 'data:glass' });
    expect(shown).toEqual({ content: { x: 368, y: 153, width: 800, height: 600 }, pad: 28, pane: expect.objectContaining({ material: 'liquid', step: 'standard' }) });
    await ask('quick_ready', { token, width: 5000, height: 5000, pad: 28 });
    expect(shown?.content).toEqual(DESK);
  });

  it('is not shown any more once another was chosen', async () => {
    const before = await open('Letter.txt');
    core.explorerKey('next');
    await read();
    expect(await ask('quick_ready', { token: before.token, width: 800, height: 600, pad: 28 })).toBeNull();
    await ask('quick_act', { token: before.token, act: 'close' });
    expect([shown, hidden, drawn.at(-1)?.name]).toEqual([null, 0, 'Harbour at dusk.jpg']);
  });

  it('goes with Space, with Escape, and with the button', async () => {
    for (const leave of [
      () => core.explorerKey('space'),
      () => core.explorerKey('escape'),
      () => void ask('quick_act', { token: drawn.at(-1)!.token, act: 'close' }),
      () => void ask('quick_act', { token: drawn.at(-1)!.token, act: 'open' }),
    ]) {
      core.explorerKey('space');
      await read();
      const { token } = drawn.at(-1)!;
      await ask('quick_ready', { token, width: 800, height: 600, pad: 28 });
      expect(shown).not.toBeNull();
      leave();
      await until(() => hidden > 0);
      expect([shown, hidden]).toEqual([null, 1]);
      hidden = 0;
    }
  });

  it('that the web engine cannot show is shown as one that it knows nothing of', async () => {
    const film = await open('Old tape.mkv');
    expect(shapeOf(film)).toBe('frame');
    await ask('quick_act', { token: film.token, act: 'refused' });
    await read();
    expect(drawn.at(-1)).toMatchObject({ name: 'Old tape.mkv', reading: false, frame: null });
    expect(shapeOf(drawn.at(-1)!)).toBe('picture');
    // It is not tried for ever.
    const count = drawn.length;
    await ask('quick_act', { token: drawn.at(-1)!.token, act: 'refused' });
    await read();
    expect(drawn).toHaveLength(count);
  });

  it('is not shown when the person does not want that', async () => {
    core.explorerKey('space');
    await pause();
    await ask('set_setting', { path: 'general.quickPreview', value: false });
    expect(hidden).toBe(1);
    drawn = [];
    core.explorerKey('space');
    await pause();
    expect(drawn).toEqual([]);
    await ask('set_setting', { path: 'general.quickPreview', value: true });
  });
});

describe('a file that a page lists', () => {
  /** What Search finds for this, once Search is open. */
  async function find(query: string): Promise<FilesAnswer> {
    await ask('open_surface', { name: 'search' }, 'bar');
    const files = () => told.filter(({ event }) => event === 'search://files');
    const before = files().length;
    await ask('find_files', { ask: 1, query }, 'search');
    await until(() => files().length > before);
    return files().at(-1)!.payload as FilesAnswer;
  }
  /** The newest files, once their panel is open. */
  async function newest(): Promise<NewestRequest> {
    await ask('open_newest', { id: 'downloads', anchor: { rect: { x: 900, y: 60, width: 48, height: 48 }, side: 'above', align: 'center' } }, 'dock');
    return (told.filter(({ event }) => event === 'panel://show').at(-1)!.payload as PanelShow).request as NewestRequest;
  }
  const ends = () => told.filter(({ event }) => event === 'quick://closed').map(({ to, payload }) => [to, payload]);
  const opened = () => told.map(({ event }) => event).filter((event) => event === 'surface://leave' || event === 'panel://closed');

  it('is shown under its own name, and the page goes from one to another', async () => {
    const { set, hits } = await find('note');
    await ask('preview_file', { ask: 1, set, row: 0 }, 'search');
    await ask('preview_file', { ask: 2, set, row: 1 }, 'search');
    await read();
    expect(new Set(drawn.map(({ name }) => name))).toEqual(new Set([hits[0]!.name, hits[1]!.name]));
    expect(drawn.at(-1)).toMatchObject({ name: hits[1]!.name, reading: false });
    // No path is ever sent, and it is one opening from the first file to the last.
    expect(JSON.stringify(drawn)).not.toContain('Users');
    expect([hidden, ends()]).toEqual([0, []]);
    await ask('preview_file', { ask: 3 }, 'search');
    expect([hidden, ends()]).toEqual([1, [['search', 2]]]);
  });

  it('that is shown already is let be', async () => {
    const { set } = await newest();
    await ask('preview_file', { ask: 1, set, row: 0 }, 'panel');
    await read();
    const count = drawn.length;
    await ask('preview_file', { ask: 2, set, row: 0 }, 'panel');
    await read();
    expect(drawn).toHaveLength(count);
    // The page is told the number that it sent last.
    await ask('quick_act', { token: drawn.at(-1)!.token, act: 'close' });
    expect(ends()).toEqual([['panel', 2]]);
  });

  it('goes with the list that it is in', async () => {
    const files = await newest();
    await ask('preview_file', { ask: 1, set: files.set, row: 0 }, 'panel');
    await ask('close_panel');
    expect([hidden, ends()]).toEqual([1, [['panel', 1]]]);
    const { set } = await find('note');
    await ask('preview_file', { ask: 5, set, row: 0 }, 'search');
    await ask('close_surface', { name: 'search' }, 'search');
    expect([hidden, ends().at(-1)]).toEqual([2, ['search', 5]]);
  });

  it('is opened from the preview, and what listed it goes', async () => {
    const files = await newest();
    await ask('preview_file', { ask: 1, set: files.set, row: 0 }, 'panel');
    await ask('quick_act', { token: drawn.at(-1)!.token, act: 'open' });
    expect(opened()).toEqual(['panel://closed']);
    told = [];
    const { set } = await find('note');
    await ask('surface_loaded', {}, 'search');
    await ask('surface_ready', {}, 'search');
    await ask('preview_file', { ask: 1, set, row: 0 }, 'search');
    await ask('quick_act', { token: drawn.at(-1)!.token, act: 'open' });
    expect(opened()).toEqual(['surface://leave']);
  });

  it('is not shown from a list that is gone, and nothing is left of the one before', async () => {
    const { set } = await find('note');
    await ask('preview_file', { ask: 1, set, row: 0 }, 'search');
    for (const file of [{ set: set + 1, row: 0 }, { set, row: 99 }, { set, row: -1 }, { set, row: 0.5 }, { set }]) {
      await expect(ask('preview_file', { ask: 2, ...file }, 'search')).rejects.toThrow('stale');
    }
    expect([hidden, ends()]).toEqual([1, [['search', 1]]]);
    // The list of one page is not that of another.
    const files = await newest();
    await expect(ask('preview_file', { ask: 1, set: files.set, row: 0 }, 'search')).rejects.toThrow('stale');
    await expect(ask('preview_file', { ask: 1, set: files.set, row: 0 }, 'dock')).rejects.toThrow('only for a page');
  });

  it('takes the place of one from File Explorer, which then is over', async () => {
    const files = await newest();
    core.explorerKey('space');
    await read();
    await ask('preview_file', { ask: 1, set: files.set, row: 0 }, 'panel');
    await read();
    expect([hidden, drawn.at(-1)?.name]).toEqual([1, files.files[0]!.name]);
  });
});

describe('the files of the stand-in', () => {
  const last = (at: number) => mockFound(at, 'dark', true).at(-1)!;
  const all = Array.from({ length: MOCK_FILES }, (_, at) => last(at));

  it('are of every kind, and shown in every way', () => {
    expect(new Set(all.map(({ kind }) => kind))).toEqual(new Set(['folder', 'picture', 'drawing', 'video', 'sound', 'pdf', 'text', 'other']));
    expect(new Set(all.map(shapeOf))).toEqual(new Set(['text', 'picture', 'frame', 'sound', 'pages', 'card']));
  });

  it('stand for those of the pages: the one of that name, or one of the kind', () => {
    const like = (name: string, folder = false) => last(mockLike(name, folder)).name;
    expect(like('Boarding pass.pdf')).toBe('Boarding pass.pdf');
    expect(like('Budget 2026.pdf')).toBe('Boarding pass.pdf');
    expect([like('Photos', true), like('Holiday.PNG'), like('Readme'), like('Plans.pptx')]).toEqual(['Letters', 'pixel.png', 'theme-icons-2.4.1-source.zip', 'theme-icons-2.4.1-source.zip']);
    expect(mockFound(mockLike('Holiday.PNG', false), 'dark', true, 'Holiday.PNG').at(-1)).toMatchObject({ name: 'Holiday.PNG', icon: 'ext:png', kind: 'picture' });
  });

  it('have the real frame around them, with the file inside', () => {
    for (const { frame, kind } of all) {
      if (frame === null || kind === 'pdf') continue;
      const page = decodeURIComponent(frame.slice(frame.indexOf(',') + 1));
      expect(page).toContain('<!doctype html>');
      expect(page).toContain(`["${kind}","dark"]`);
      // Nothing is left that asks for an address there is not.
      expect(page).not.toContain('location.');
      expect(page).toMatch(/shown\.src(Object)? = /);
    }
  });
});
