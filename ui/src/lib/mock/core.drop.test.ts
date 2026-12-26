// A file dragged from the fake desktop onto the dock: the stand-in core asks the dock's page what is under it and decides what
// becomes of it, as the real core does (`src-tauri/src/drops.rs`), so that the page can be tried in a browser.

import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { DockApp } from '../types';
import { startMockCore, type MockCore, type MockHost } from './core';

let core: MockCore;
let page: BroadcastChannel;
/** What the core said to the dock's page about the file. */
let said: {
  event: string;
  payload: { phase?: string; ask?: number; id?: string | null; place?: { before: string | null } | null; files?: boolean; folders?: boolean; name?: string };
}[] = [];
/** What the page finds under the pointer; undefined: it does not answer. */
let under: string | null | undefined = null;
/** The place between the folders that it finds there instead. */
let place: { before: string | null } | null = null;
let words: string[] = [];

const invoke = (command: string, args: Record<string, unknown>) =>
  page.postMessage({ t: 'invoke', id: 1, from: 'dock', command, args } satisfies MockMessage);

const host: MockHost = {
  showPanel: () => null,
  hidePanel: () => undefined,
  screen: () => ({ width: 1536, height: 960, dock: { x: 0, y: 820, width: 1536, height: 140 } }),
  showPreviews: () => null,
  windowRect: () => ({ x: 0, y: 0, width: 800, height: 600 }),
  workArea: () => ({ x: 0, y: 28, width: 1536, height: 850 }),
  showQuick: () => null,
  showOverview: () => undefined,
  openSurface: () => undefined,
  showSurface: () => undefined,
  backdropFor: () => null,
  closeSurface: () => undefined,
  themeChanged: () => undefined,
  fileWords: (text) => words.push(text),
};

beforeAll(() => {
  core = startMockCore(host);
  page = new BroadcastChannel(MOCK_CHANNEL);
  page.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t !== 'event' || m.to !== 'dock') return;
    const payload = m.payload as (typeof said)[number]['payload'];
    said.push({ event: m.event, payload });
    if (m.event === 'dock://files' && payload.phase !== 'leave' && under !== undefined) {
      invoke('files_aim', { ask: payload.ask, id: under, place, words: place ? 'Keep in Dock' : 'Open with %1' });
    }
  };
});

afterAll(() => page.close());

const settle = () => new Promise((resolve) => setTimeout(resolve, 20));
const app = (id: string) => core.state.dock.find((i): i is DockApp => i.kind === 'app' && i.id === id)!;
const takes = () => said.filter((s) => s.event === 'dock://files-takes').map((s) => s.payload.id);
const phases = () => said.filter((s) => s.event === 'dock://files').map((s) => s.payload.phase);

beforeEach(async () => {
  invoke('set_hit_regions', { regions: [{ x: 100, y: 50, width: 400, height: 60 }] });
  await settle();
  said = [];
  words = [];
  under = null;
  place = null;
});
afterEach(() => core.fileOver(null));

describe('a file dragged onto the stand-in dock', () => {
  it('is over the dock only where the dock is solid', async () => {
    core.fileOver({ x: 20, y: 60 });
    core.fileOver({ x: 200, y: 20 });
    await settle();
    expect(phases()).toEqual([]);
    core.fileOver({ x: 200, y: 60 });
    core.fileOver({ x: 20, y: 60 });
    core.fileOver({ x: 10, y: 60 });
    await settle();
    expect(phases()).toEqual(['over', 'leave']);
  });

  it('says what would become of it, in the words of the page with the name of the app', async () => {
    under = 'notes';
    core.fileOver({ x: 200, y: 60 });
    await settle();
    expect(takes()).toEqual(['notes']);
    expect(words.at(-1)).toBe('Open with Notes');
    under = 'bin';
    core.fileOver({ x: 210, y: 60 });
    await settle();
    expect(takes().at(-1)).toBe('bin');
    expect(words.at(-1)).toBe('Move to Recycle Bin');
    // Nothing takes it there: no item, one of the dock's own, a console, an item the dock does not have.
    for (const none of [null, 'files', 'grid', 'terminal', 'nowhere']) {
      under = none;
      core.fileOver({ x: 220, y: 60 });
      await settle();
      expect(takes().at(-1)).toBeNull();
      expect(words.at(-1)).toBe('');
    }
  });

  it('is opened with the app it is let go on, which comes to the front', async () => {
    under = 'notes';
    core.fileOver({ x: 200, y: 60 });
    await expect(core.fileDropped({ x: 200, y: 60 })).resolves.toBe('opened');
    expect(phases()).toEqual(['over', 'drop']);
    expect(core.state.front.appId).toBe('notes');
    expect(words.at(-1)).toBe('');
  });

  it('goes by what is under it when it is let go, also when it was not seen before', async () => {
    under = 'notes';
    core.fileOver({ x: 200, y: 60 });
    await settle();
    under = null;
    await expect(core.fileDropped({ x: 201, y: 60 })).resolves.toBe('nothing');
    under = 'downloads';
    await expect(core.fileDropped({ x: 200, y: 60 })).resolves.toBe('moved');
    await expect(core.fileDropped({ x: 20, y: 60 })).resolves.toBe('nothing');
  });

  it('is not opened with anything when the page does not answer', async () => {
    under = 'notes';
    core.fileOver({ x: 200, y: 60 });
    await settle();
    under = undefined;
    vi.spyOn(globalThis, 'setTimeout').mockImplementationOnce((run) => (queueMicrotask(run as () => void), 0 as never));
    await expect(core.fileDropped({ x: 200, y: 60 })).resolves.toBe('nothing');
    vi.restoreAllMocks();
    await settle();
    // A late answer belongs to a drag that is over.
    const before = said.length;
    invoke('files_aim', { ask: 9999, id: 'notes', words: 'x' });
    await settle();
    expect(said.length).toBe(before);
  });

  it('fills the bin, and starts an app that is not running', async () => {
    const bin = core.state.dock.find((i) => i.kind === 'bin');
    if (bin?.kind === 'bin') bin.full = false;
    under = 'bin';
    await expect(core.fileDropped({ x: 200, y: 60 })).resolves.toBe('moved');
    expect(bin?.kind === 'bin' && bin.full).toBe(true);

    under = 'store';
    expect(app('store').running).toBe(false);
    await expect(core.fileDropped({ x: 200, y: 60 })).resolves.toBe('opened');
    expect(app('store').launching).toBe(true);
    await vi.waitFor(() => expect(said.some((s) => s.event === 'dock://start-failed')).toBe(true), { timeout: 3000 });
    // It is the one that cannot be started, and the dock says so in the words for files.
    expect(said.find((s) => s.event === 'dock://start-failed')?.payload).toEqual({ id: 'store', name: 'Store', files: true });
  });
});

describe('a folder dragged onto the stand-in dock', () => {
  const folders = () => core.state.dock.flatMap((i) => (i.kind === 'folder' ? [i.name] : []));
  const at = { x: 200, y: 60 };

  it('is said to be one, and a file is not', async () => {
    core.fileOver(at, 'Trips');
    core.fileOver(at);
    await settle();
    expect(said.filter((s) => s.event === 'dock://files').map((s) => s.payload.folders)).toEqual([true, false]);
  });

  it('stays in the dock when it is let go at a place between the folders there', async () => {
    place = { before: null };
    core.fileOver(at, 'Trips');
    await settle();
    expect(said.at(-1)).toEqual({ event: 'dock://files-takes', payload: { id: null, place: { before: null } } });
    expect(words.at(-1)).toBe('Keep in Dock');
    expect(folders()).toEqual([]);
    await expect(core.fileDropped(at, 'Trips')).resolves.toBe('kept');
    expect(folders()).toEqual(['Trips']);
    place = { before: core.state.dock.find((i) => i.kind === 'folder')!.id };
    await expect(core.fileDropped(at, 'Plans')).resolves.toBe('kept');
    expect(folders()).toEqual(['Plans', 'Trips']);
  });

  it('goes into a folder that is there, as a file does, and no app opens it', async () => {
    under = core.state.dock.find((i) => i.kind === 'folder')!.id;
    await expect(core.fileDropped(at, 'Songs')).resolves.toBe('moved');
    await expect(core.fileDropped(at)).resolves.toBe('moved');
    under = 'notes';
    await expect(core.fileDropped(at, 'Songs')).resolves.toBe('nothing');
    expect(folders()).toEqual(['Plans', 'Trips']);
  });

  it('finds no place for a file', async () => {
    place = { before: null };
    core.fileOver(at);
    await settle();
    expect(said.at(-1)?.payload).toEqual({ id: null, place: null });
    expect(words.at(-1)).toBe('');
    await expect(core.fileDropped(at)).resolves.toBe('nothing');
    expect(folders()).toEqual(['Plans', 'Trips']);
  });
});
