// What the Wallpaper page of Settings asks of the stand-in core, and what comes of it: `wallpaper_info`, the event `wallpaper://changed`, the
// copies, the action `next-wallpaper`, the ways into Settings and the accent of the picture. The real ones are in `src-tauri/src/wallpapers.rs`; the
// names and shapes are held by `types.ts` and by its tests, and the order of things (a picture is waited for a moment, the page hears when it is done)
// is the real worker's.

import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { Settings, WallpaperInfo } from '../types';
import { startMockCore, type MockCore } from './core';
import { BACK_MS, BUSY, DRAW_MS, NOTHING_SAVED, NO_RECORD, SAVE_STEP_MS, SAVE_STEPS, SIZE_REFUSED, WALLPAPER_CHANGED, nextSeed, wallpaperAccentOf } from './wallpaper';

let core: MockCore;
let client: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();
/** Every event the core sent, in order, and to whom. */
const events: { to: string; event: string; payload: unknown }[] = [];

beforeAll(() => {
  core = startMockCore();
  client = new BroadcastChannel(MOCK_CHANNEL);
  client.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'result') waiting.get(m.id)?.(m);
    else if (m.t === 'event') events.push({ to: m.to, event: m.event, payload: m.payload });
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

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const info = () => ask<WallpaperInfo>('wallpaper_info');
const wallpaper = (): Settings['wallpaper'] => core.state.settings.wallpaper;
/** The `wallpaper://changed` events from `mark` on, each the whole information. */
const changes = (mark: number) => events.slice(mark).filter((e) => e.event === WALLPAPER_CHANGED);

describe('wallpaper_info', () => {
  it('is for the Settings window alone', async () => {
    for (const from of ['bar', 'dock', 'panel', 'search', 'grid', 'stage']) {
      await expect(ask('wallpaper_info', {}, from), from).rejects.toThrow('settings only');
    }
    expect((await info()).designs.length).toBeGreaterThan(0);
  });

  it('says what the page shows: the designs, the displays, nothing drawn, no folder and nothing saved', async () => {
    const told = await info();
    expect(told.designs.map(({ id }) => id)).toEqual(['haze', 'ridges', 'silk', 'paper', 'ribbons', 'night', 'shallows', 'sands']);
    expect(told.displays).toEqual([{ width: 1536, height: 960, ours: false }]);
    expect(told).toMatchObject({ state: 'idle', folder: null, canRestore: false, spotlight: false, last: [], saving: null, saved: null });
  });

  it('never has a path in it', async () => {
    expect(JSON.stringify(await info())).not.toMatch(/[A-Za-z]:\\|\/Users\/|\\\\/);
  });
});

describe('a picture that WowOS draws', () => {
  it('is drawn a moment after the source is drawn, and the page is told when it is there (it says drawing only to a page that asks), in the Settings window only', async () => {
    const mark = events.length;
    await ask('set_setting', { path: 'wallpaper.source', value: 'drawn' });
    await wait(30);
    expect(changes(mark)).toEqual([]);
    expect((await info()).state).toBe('drawing');
    await wait(DRAW_MS + 50);
    const told = changes(mark);
    expect(told.map((e) => (e.payload as WallpaperInfo).state)).toEqual(['idle']);
    expect(told.every((e) => e.to === 'settings')).toBe(true);
    // The event carries the whole information, which `wallpaper_info` gives as well.
    expect(told.at(-1)!.payload).toEqual(await info());
    expect(await info()).toMatchObject({ canRestore: true, displays: [{ ours: true }], last: [{ design: 'haze', palette: 'blue', seed: 1, hue: 0 }] });
  });

  it('takes the accent of its set of colours for the wallpaper accent, and keeps the one in force as Windows has it', async () => {
    // The accent that is chosen at the start is blue, which is the colour that the stand-in says Windows has: with it nothing here could fail.
    await ask('set_setting', { path: 'appearance.accent', value: 'windows' });
    const { accent, windowsAccent } = core.state.appearance;
    expect(accent).toBe(windowsAccent);
    expect(core.state.appearance.wallpaperAccent).toBe(wallpaperAccentOf(wallpaper()));
    await ask('set_setting', { path: 'wallpaper.palette', value: 'rose' });
    expect(core.state.appearance.wallpaperAccent).toBe(wallpaperAccentOf({ ...wallpaper(), palette: 'rose' }));
    expect(core.state.appearance.wallpaperAccent).not.toBe(wallpaperAccentOf({ ...wallpaper(), palette: 'blue' }));
    expect([core.state.appearance.accent, core.state.appearance.windowsAccent]).toEqual([accent, windowsAccent]);
    await ask('set_setting', { path: 'wallpaper.palette', value: 'blue' });
    await ask('reset_settings', { paths: ['appearance.accent'] });
    await wait(DRAW_MS + 50);
  });

  it('is another one with Another One, which writes a new seed and is drawn', async () => {
    const mark = events.length;
    const seed = wallpaper().seed;
    await ask('run_action', { id: 'next-wallpaper' }, 'search');
    expect(wallpaper().seed).toBe(nextSeed(seed));
    expect(wallpaper().seed).not.toBe(seed);
    await wait(DRAW_MS + 50);
    expect((await info()).last.map((made) => made.seed)).toEqual([nextSeed(seed), seed]);
    // Settings and the person's other pages are told of the new seed once.
    expect(events.slice(mark).filter((e) => e.event === 'shell://state' && 'settings' in (e.payload as object))).toHaveLength(1);
  });

  it('keeps at most eight to go back to, the newest first', async () => {
    for (let at = 0; at < 10; at += 1) {
      await ask('run_action', { id: 'next-wallpaper' });
      await wait(DRAW_MS + 30);
    }
    const { last } = await info();
    expect(last).toHaveLength(8);
    expect(last[0]!.seed).toBe(wallpaper().seed);
  }, 15_000);

  it('is put back by restore_wallpaper, which writes the source as windows, so that everyone is told', async () => {
    expect((await info()).canRestore).toBe(true);
    const mark = events.length;
    await ask('restore_wallpaper');
    expect(wallpaper().source).toBe('windows');
    await wait(BACK_MS + 50);
    expect(await info()).toMatchObject({ canRestore: false, state: 'idle', displays: [{ ours: false }] });
    expect(changes(mark).length).toBeGreaterThan(0);
    // With nothing to put back, it is refused as the core refuses it, and says nothing.
    const quiet = events.length;
    await expect(ask('restore_wallpaper')).rejects.toThrow(NO_RECORD);
    expect(events.slice(quiet).filter((e) => e.event === WALLPAPER_CHANGED)).toEqual([]);
  });

  it('is put back by a change of the source from drawn to windows, whoever makes it', async () => {
    await ask('set_setting', { path: 'wallpaper.source', value: 'drawn' });
    await wait(DRAW_MS + 50);
    expect((await info()).canRestore).toBe(true);
    await ask('reset_settings', { paths: ['wallpaper.source'] });
    expect(wallpaper().source).toBe('windows');
    await wait(BACK_MS + 50);
    expect(await info()).toMatchObject({ canRestore: false, displays: [{ ours: false }] });
  });
});

describe('Another One', () => {
  it('does nothing while WowOS does not draw the wallpaper', async () => {
    expect(wallpaper().source).toBe('windows');
    const seed = wallpaper().seed;
    const mark = events.length;
    await ask('run_action', { id: 'next-wallpaper' });
    await wait(20);
    expect(wallpaper().seed).toBe(seed);
    expect(events.slice(mark).filter((e) => e.event === 'shell://state' || e.event === WALLPAPER_CHANGED)).toEqual([]);
  });
});

describe('a copy of a picture', () => {
  it('cannot be shown in its folder before there is one: the command is refused as the core refuses it', async () => {
    await expect(ask('show_saved_wallpaper')).rejects.toThrow(NOTHING_SAVED);
  });

  it('is written in steps and told at each of them, and its file is named at the end, without a place', async () => {
    const mark = events.length;
    await ask('save_wallpaper', { size: '4k' });
    expect((await info()).saving).toEqual({ size: '4k', done: 0 });
    await wait(SAVE_STEP_MS * (SAVE_STEPS + 1));
    const told = changes(mark).map((e) => e.payload as WallpaperInfo);
    expect(told).toHaveLength(SAVE_STEPS + 1);
    expect(told.map(({ saving }) => saving?.done ?? null)).toEqual([0, 0.2, 0.4, 0.6, 0.8, null]);
    const { saved, saving } = told.at(-1)!;
    expect([saving, saved]).toEqual([null, `Haze blue dark 3840x2160 seed ${wallpaper().seed}.png`]);
    await ask('show_saved_wallpaper');
  });

  it('is turned down as busy while another is under way, and stopped by none', async () => {
    await ask('save_wallpaper', { size: 'display' });
    await expect(ask('save_wallpaper', { size: '8k' })).rejects.toThrow(BUSY);
    await ask('save_wallpaper', { size: null });
    expect((await info()).saving).toBeNull();
    await ask('save_wallpaper', {});
  });

  it('is asked for in one of five sizes, and for nothing else', async () => {
    for (const size of ['2k', '4K', 4, '', {}]) await expect(ask('save_wallpaper', { size }), String(size)).rejects.toThrow(SIZE_REFUSED);
    expect((await info()).saving).toBeNull();
  });

  it('is for the Settings window alone, as is showing it', async () => {
    for (const command of ['save_wallpaper', 'show_saved_wallpaper', 'restore_wallpaper']) {
      await expect(ask(command, { size: '4k' }, 'dock'), command).rejects.toThrow('settings only');
    }
    expect((await info()).saving).toBeNull();
  });

  it('is shown in its folder only when there is one, which the stand-in only says it would do', async () => {
    const say = vi.spyOn(console, 'info').mockImplementation(() => undefined);
    await ask('show_saved_wallpaper');
    expect(say).toHaveBeenCalledWith('[mock] show in its folder', `Haze blue dark 3840x2160 seed ${wallpaper().seed}.png`);
    say.mockRestore();
  });
});

describe('the ways into Settings', () => {
  /**
   * The words that Settings is told to open at. This core has no stage, so it tells them at once (with a stage it waits for the page to say that it
   * is up: `core.settings-way.test.ts`). The words are waited for and not a time, then a moment for what might come with them.
   * Each call takes the words of its own action, so that none comes into the next.
   */
  async function opened(id: string): Promise<unknown[]> {
    const mark = events.length;
    const told = () => events.slice(mark).filter((e) => e.event === 'settings://section');
    await ask('run_action', { id }, 'search');
    for (let waited = 0; told().length === 0 && waited < 4000; waited += 10) await wait(10);
    await wait(40);
    return told().map((e) => e.payload);
  }

  it('open at the page or the setting that is named, as the core passes it on', async () => {
    expect(await opened('settings:wallpaper')).toEqual(['wallpaper']);
    expect(await opened('settings:dock.magnifyScale')).toEqual(['dock.magnifyScale']);
    expect(await opened('settings:hub')).toEqual(['hub']);
  });

  it('keep letters, digits and dots, and at most 64 of them; the page opens General for a word it does not know', async () => {
    expect(await opened('settings:general&surface=bar#x')).toEqual(['generalsurfacebarx']);
    expect(await opened('settings:../../a b/c\\d%20')).toEqual(['....abcd20']);
    expect(await opened('settings:')).toEqual(['']);
    expect(await opened(`settings:${'a'.repeat(500)}`)).toEqual(['a'.repeat(64)]);
  });

  it('are as they were for the three that stay', async () => {
    expect(await opened('open-settings')).toEqual(['general']);
    expect(await opened('about')).toEqual(['about']);
    expect(await opened('shortcuts')).toEqual(['shortcuts']);
  });
});

describe('the slideshow of the person\'s own folder', () => {
  /** The page is told of the whole of it in the Settings window only; what is chosen is a name, never a place. */
  it('is started by choosing a folder: the page learns its name at once, and the slideshow is on a moment after, with nothing added to the pictures to go back to', async () => {
    await ask('set_setting', { path: 'wallpaper.source', value: 'windows' });
    await wait(BACK_MS + 50);
    const before = (await info()).last;
    const mark = events.length;
    expect(await ask('choose_pictures')).toEqual({ did: 'chosen' });
    expect(wallpaper().source).toBe('folder');
    expect(changes(mark).map((e) => (e.payload as WallpaperInfo).folder)).toContain('Wallpapers');
    expect(await info()).toMatchObject({ state: 'drawing', folder: 'Wallpapers', problem: null });
    await wait(DRAW_MS + 50);
    expect(await info()).toMatchObject({ state: 'idle', folder: 'Wallpapers', canRestore: true, displays: [{ ours: true }], last: before });
    expect(JSON.stringify(await info())).not.toMatch(/[A-Za-z]:\\|\/Users\/|\\\\/);
  });

  it('is started again by choosing a folder while the source is the folder already, and says nothing of that when a window is closed or open already', async () => {
    const mark = events.length;
    await ask('choose_pictures');
    expect((await info()).state).toBe('drawing');
    await wait(DRAW_MS + 50);
    expect(changes(mark).map((e) => (e.payload as WallpaperInfo).state)).toContain('idle');
    for (const [answer, outcome] of [['cancel', { did: 'cancelled' }], ['busy', 'busy']] as const) {
      core.choosing.answer = answer;
      const quiet = events.length;
      if (outcome === 'busy') await expect(ask('choose_pictures')).rejects.toThrow('busy');
      else expect(await ask('choose_pictures')).toEqual(outcome);
      expect(changes(quiet), answer).toEqual([]);
    }
    core.choosing.answer = 'choose';
  });

  it('is put back by restore_wallpaper, which writes the source as windows, as it does for a picture of WowOS\'s', async () => {
    expect((await info()).canRestore).toBe(true);
    await ask('restore_wallpaper');
    expect(wallpaper().source).toBe('windows');
    await wait(BACK_MS + 50);
    expect(await info()).toMatchObject({ canRestore: false, state: 'idle', displays: [{ ours: false }] });
  });

  it('is left for a design by a click that writes the design and the source, and the picture is drawn without the old one being put back in between', async () => {
    await ask('choose_pictures');
    await wait(DRAW_MS + 50);
    await ask('change_settings', { changes: [{ path: 'wallpaper.design', value: 'ridges' }, { path: 'wallpaper.source', value: 'drawn' }] });
    await wait(DRAW_MS + 50);
    const told = await info();
    expect(told).toMatchObject({ state: 'idle', canRestore: true, displays: [{ ours: true }] });
    expect(told.last[0]).toMatchObject({ design: 'ridges' });
  });
});
