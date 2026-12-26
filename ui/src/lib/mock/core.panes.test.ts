// The pane of every piece of glass in the stand-in core, as the real core works it out (`Panes` in `crates/wowos-shell/src/model.rs`,
// `Shared::pane`, `overlays::pane_of`): what is open keeps the pane it was opened with, a surface that is solid has no picture behind it, the bar
// and the dock carry theirs, and what is in force of motion and accent is worked out where the settings change.

import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { GlassStrip, Pane, PanelShow, PreviewsShow, QuickShow, Scheme, StatePatch, SurfaceName, SurfaceShow } from '../types';
import { startMockCore, type MockCore, type MockHost, type MockPreviews, type MockQuick } from './core';
import { defaultSettings, initialState, mockGlass } from './data';
import { entryOf } from './settings';

let core: MockCore;
let page: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();
/** What the pages were told, in order. */
let told: { to: string; event: string; payload: unknown }[] = [];
/** What the stage was asked to draw, and the pane that came with it. */
let panels: Pane[] = [];
let previews: MockPreviews[] = [];
let quicks: MockQuick[] = [];
let cuts: { name: SurfaceName; pane: Pane }[] = [];

const DESK = { x: 0, y: 28, width: 1536, height: 850 };
const host: MockHost = {
  showPanel: ({ pane }) => {
    panels.push(pane);
    return 'data:glass';
  },
  hidePanel: () => undefined,
  screen: () => ({ width: 1536, height: 960, dock: { x: 0, y: 820, width: 1536, height: 140 } }),
  showPreviews: (shown) => {
    if (shown) previews.push(shown);
    return shown && 'data:glass';
  },
  windowRect: () => DESK,
  workArea: () => DESK,
  showQuick: (shown) => {
    if (shown) quicks.push(shown);
    return shown && 'data:glass';
  },
  showOverview: () => undefined,
  openSurface: () => undefined,
  showSurface: () => undefined,
  backdropFor: (name, pane) => {
    cuts.push({ name, pane });
    return 'data:glass';
  },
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
    else if (m.t === 'event') told.push({ to: m.to, event: m.event, payload: m.payload });
  };
});
afterAll(() => page.close());
afterEach(() => vi.unstubAllGlobals());

function ask<T = unknown>(command: string, args: Record<string, unknown> = {}, from: SurfaceName = 'settings'): Promise<T> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value as T) : reject(new Error(String(m.value)))));
    page.postMessage({ t: 'invoke', id, from, command, args } satisfies MockMessage);
  });
}

const pause = (ms = 20) => new Promise((resolve) => setTimeout(resolve, ms));
const set = (path: string, value: unknown) => ask('set_setting', { path, value });
const heard = <T>(to: string, event: string) => told.filter((e) => e.to === to && e.event === event).map((e) => e.payload as T);
const theme = () => core.state.appearance.theme;
/** The pane of the rest as it stands, for a person who changed nothing. */
const usual = (): Pane => ({ scheme: theme(), material: 'liquid', step: 'standard' });
const paneOf = ({ scheme, material, step }: Pane): Pane => ({ scheme, material, step });
const bar = (): GlassStrip => core.state.glass.bars[0]!;
const dock = (): GlassStrip => core.state.glass.dock;

beforeEach(async () => {
  // Everything is put away, and the person's choices are the usual ones, with Windows saying nothing of transparency.
  await ask('run_action', { id: 'open-settings' }, 'bar');
  await ask('reset_settings', { paths: ['appearance.material', 'appearance.glass', 'appearance.text', 'appearance.motion', 'bar.glass', 'dock.glass'] });
  core.patch({ appearance: { ...core.state.appearance, reduceTransparency: false } });
  await pause();
  told = [];
  [panels, previews, quicks, cuts] = [[], [], [], []];
});

const HUB = { kind: 'hub' };
const ANCHOR = { rect: { x: 900, y: 0, width: 30, height: 28 }, side: 'below', align: 'end' };

describe('a panel', () => {
  it('is sent with the pane of the rest, flat in the message, as the panels were told their scheme before', async () => {
    await ask('open_panel', { request: HUB, anchor: ANCHOR }, 'bar');
    const [show] = heard<PanelShow & Record<string, unknown>>('panel', 'panel://show');
    expect(paneOf(show!)).toEqual(usual());
    expect(show).not.toHaveProperty('pane');
    await ask('panel_ready', { token: show!.token, width: 300, height: 200, pad: 28 }, 'panel');
    expect(panels).toEqual([usual()]);
  });

  it('keeps the pane it was opened with, whatever is changed while it is open, and the next one has the new pane', async () => {
    await ask('open_panel', { request: HUB, anchor: ANCHOR }, 'bar');
    const [first] = heard<PanelShow>('panel', 'panel://show');
    await set('appearance.material', 'frosted');
    await set('appearance.glass', 'dense');
    await set('appearance.text', 'light');
    expect(await ask('panel_ready', { token: first!.token, width: 300, height: 200, pad: 28 }, 'panel')).toEqual({ backdrop: 'data:glass' });
    expect(panels).toEqual([usual()]);
    await ask('close_panel', {}, 'panel');
    await ask('open_panel', { request: HUB, anchor: ANCHOR }, 'bar');
    const second = heard<PanelShow>('panel', 'panel://show').at(-1)!;
    expect(paneOf(second)).toEqual({ scheme: 'dark', material: 'frosted', step: 'dense' });
    expect(second.token).not.toBe(first!.token);
  });

  it('has no picture behind it when its glass is solid, though the stage is told its pane', async () => {
    await set('appearance.glass', 'solid');
    await ask('open_panel', { request: HUB, anchor: ANCHOR }, 'bar');
    const [show] = heard<PanelShow>('panel', 'panel://show');
    expect(show!.step).toBe('solid');
    expect(await ask('panel_ready', { token: show!.token, width: 300, height: 200, pad: 28 }, 'panel')).toEqual({ backdrop: null });
    expect(panels.map(({ step }) => step)).toEqual(['solid']);
  });

  it('is solid while Windows has less transparency, whatever the person chose', async () => {
    core.patch({ appearance: { ...core.state.appearance, reduceTransparency: true } });
    await ask('open_panel', { request: HUB, anchor: ANCHOR }, 'bar');
    expect(heard<PanelShow>('panel', 'panel://show').at(-1)!.step).toBe('solid');
  });
});

describe('Search, the App Grid and the view of all windows', () => {
  /** Opens one of them, which is loaded already, and tells what it was sent. */
  async function open(name: 'search' | 'grid' | 'overview'): Promise<SurfaceShow> {
    await ask('surface_loaded', {}, name);
    await ask('run_action', { id: { search: 'open-search', grid: 'open-grid', overview: 'open-overview' }[name] }, 'bar');
    await pause();
    return heard<SurfaceShow>(name, 'surface://show').at(-1)!;
  }

  it('has Search with the pane of the rest, and a picture cut for it', async () => {
    await set('appearance.material', 'frosted');
    await set('appearance.glass', 'thin');
    const show = await open('search');
    expect(paneOf(show)).toEqual({ scheme: theme(), material: 'frosted', step: 'thin' });
    expect(show.backdrop).toBe('data:glass');
    expect(cuts).toEqual([{ name: 'search', pane: { scheme: theme(), material: 'frosted', step: 'thin' } }]);
  });

  it('has the App Grid and the view of all windows always dark, frosted and standard, whatever the strength of the rest', async () => {
    await set('appearance.text', 'dark');
    await set('appearance.glass', 'dense');
    for (const name of ['grid', 'overview'] as const) {
      const show = await open(name);
      expect(paneOf(show), name).toEqual({ scheme: 'dark', material: 'frosted', step: 'standard' });
      expect(show.backdrop).toBe('data:glass');
      await ask('run_action', { id: name === 'grid' ? 'open-grid' : 'open-overview' }, 'bar');
      await pause(300);
    }
  });

  it('has no picture when the glass is solid, and none is cut', async () => {
    await set('appearance.glass', 'solid');
    for (const name of ['search', 'grid'] as const) {
      const show = await open(name);
      expect(show.step).toBe('solid');
      expect(show.backdrop).toBeNull();
      await ask('run_action', { id: name === 'grid' ? 'open-grid' : 'open-search' }, 'bar');
    }
    expect(cuts).toEqual([]);
  });
});

describe('the windows of an app at its icon', () => {
  const ICON = { x: 700, y: 40, width: 52, height: 82 };

  it('keep the pane they were opened with when they are measured after a change', async () => {
    await ask('show_previews', { id: 'browser', icon: ICON }, 'dock');
    await pause();
    const [show] = heard<PreviewsShow>('previews', 'previews://show');
    expect(paneOf(show!)).toEqual(usual());
    await set('appearance.material', 'frosted');
    await set('appearance.text', 'light');
    await ask('previews_ready', { token: show!.token, width: 240, height: 180, pad: 28, places: [] }, 'previews');
    expect(previews.map((one) => one.pane)).toEqual([usual()]);
    // What the page was told is told again with the same pane when the windows of the app change.
    const resent = heard<PreviewsShow>('previews', 'previews://show');
    for (const one of resent) expect(paneOf(one)).toEqual(usual());
  });

  it('are cut with no picture when they are solid', async () => {
    await set('appearance.glass', 'solid');
    await ask('show_previews', { id: 'browser', icon: ICON }, 'dock');
    await pause();
    const [show] = heard<PreviewsShow>('previews', 'previews://show');
    expect(await ask('previews_ready', { token: show!.token, width: 240, height: 180, pad: 28, places: [] }, 'previews')).toEqual({ backdrop: null });
    expect(previews.map((one) => one.pane.step)).toEqual(['solid']);
  });
});

describe('Quick Preview', () => {
  /** Until the pages have been told of so many, for two seconds at most: a file is shown at once, and again when it has been read. */
  async function shows(count: number): Promise<QuickShow[]> {
    const all = () => heard<QuickShow>('quick', 'quick://show');
    for (let tries = 0; tries < 200 && all().length < count; tries++) await pause(10);
    return all();
  }

  it('keeps the pane it was opened with from one file to the next, and has another when it is opened again', async () => {
    core.explorerKey('space');
    const first = await shows(2);
    expect(first.map(paneOf)).toEqual([usual(), usual()]);
    await set('appearance.material', 'frosted');
    await set('appearance.text', 'light');
    core.explorerKey('next');
    const all = await shows(4);
    expect(all).toHaveLength(4);
    for (const one of all) expect(paneOf(one)).toEqual(usual());
    const { token } = all.at(-1)!;
    await ask('quick_ready', { token, width: 400, height: 300, pad: 28 }, 'quick');
    expect(quicks.map((one) => one.pane)).toEqual([usual()]);
    core.explorerKey('escape');
    core.explorerKey('space');
    expect((await shows(6)).slice(4).map(paneOf)).toEqual(Array(2).fill({ scheme: 'dark', material: 'frosted', step: 'standard' }));
    core.explorerKey('escape');
  });
});

describe('the strips behind the menu bar and the dock', () => {
  /** What the stage judged the text over each picture to be. */
  let judged: { bar: Scheme; dock: Scheme };
  /** The stage cuts both again, which it does by itself after every change of what their panes are made of, and hands in one after the other. */
  const cut = (bar = 'bar.jpg', dock = 'dock.jpg') => {
    core.setGlass('bar', { image: bar, scheme: judged.bar });
    core.setGlass('dock', { image: dock, scheme: judged.dock });
  };
  const patches = () => told.filter((e) => e.event === 'shell://state').map((e) => e.payload as StatePatch);

  beforeEach(async () => {
    judged = { bar: 'dark', dock: 'dark' };
    cut();
    await pause();
    told = [];
  });

  it('begin with the pane of the first settings', () => {
    expect(paneOf(bar())).toEqual({ scheme: 'dark', material: 'liquid', step: 'standard' });
    expect(paneOf(dock())).toEqual({ scheme: 'dark', material: 'liquid', step: 'standard' });
  });

  it('are given a picture and a judged text by the stage, and keep the pane', () => {
    judged.bar = 'light';
    cut();
    expect([bar().image, paneOf(bar())]).toEqual(['bar.jpg', { scheme: 'light', material: 'liquid', step: 'standard' }]);
    expect([dock().image, paneOf(dock())]).toEqual(['dock.jpg', { scheme: 'dark', material: 'liquid', step: 'standard' }]);
  });

  it('are published once after a change, when the stage has cut them for the new pane, and never with the old picture under the new pane', async () => {
    const [barRev, dockRev] = [bar().rev, dock().rev];
    await set('appearance.material', 'frosted');
    await pause();
    expect(patches()).toHaveLength(1);
    expect(patches()[0]).toMatchObject({ settings: { appearance: { material: 'frosted' } } });
    expect(patches()[0]).not.toHaveProperty('glass');
    expect([bar().image, bar().material, bar().rev, dock().rev]).toEqual(['bar.jpg', 'liquid', barRev, dockRev]);
    cut('bar2.jpg', 'dock2.jpg');
    await pause();
    expect(patches()).toHaveLength(2);
    expect(patches()[1]).toMatchObject({
      glass: { bars: [{ image: 'bar2.jpg', material: 'frosted', rev: barRev + 1 }], dock: { image: 'dock2.jpg', material: 'frosted', rev: dockRev + 1 } },
    });
  });

  it('say nothing when what changed does not touch them', async () => {
    const mark = told.length;
    const revs = [bar().rev, dock().rev];
    await set('dock.size', 56);
    await set('appearance.accent', 'violet');
    expect([bar().rev, dock().rev]).toEqual(revs);
    expect(told.slice(mark).filter((e) => e.event === 'shell://state').every((e) => !('glass' in (e.payload as object)))).toBe(true);
    await ask('reset_settings', { paths: ['dock.size', 'appearance.accent'] });
  });

  it('have a step of their own, which changes only that one', async () => {
    await set('bar.glass', 'thin');
    cut();
    expect([bar().step, dock().step]).toEqual(['thin', 'standard']);
    await set('dock.glass', 'clear');
    cut();
    expect([bar().step, dock().step]).toEqual(['thin', 'clear']);
    // `same` is the step of everything else, which is the one that is chosen now.
    await set('appearance.glass', 'dense');
    await set('bar.glass', 'same');
    cut();
    expect([bar().step, dock().step]).toEqual(['dense', 'clear']);
  });

  it('are solid without a picture when their step is, and their text then follows the theme and not the picture', async () => {
    judged.bar = theme() === 'dark' ? 'light' : 'dark';
    await set('bar.glass', 'solid');
    cut();
    expect([bar().step, bar().image, bar().scheme]).toEqual(['solid', null, theme()]);
    expect(dock().image).toBe('dock.jpg');
    // The picture comes back with the step.
    await set('bar.glass', 'thin');
    cut();
    expect([bar().image, bar().scheme]).toEqual(['bar.jpg', judged.bar]);
  });

  it('follow the theme only while one of them is solid', async () => {
    judged = { bar: 'light', dock: 'light' };
    const first = theme();
    await ask('run_action', { id: 'toggle-theme' }, 'bar');
    cut();
    expect([bar().scheme, dock().scheme]).toEqual(['light', 'light']);
    await set('dock.glass', 'solid');
    cut();
    expect([dock().scheme, bar().scheme]).toEqual([theme(), 'light']);
    await ask('run_action', { id: 'toggle-theme' }, 'bar');
    cut();
    expect(theme()).toBe(first);
    expect(dock().scheme).toBe(first);
    expect(bar().scheme).toBe('light');
  });

  it('have the text that was chosen over what the picture says, and the picture is judged again when it is none', async () => {
    judged = { bar: 'light', dock: 'dark' };
    await set('appearance.text', 'light');
    cut();
    expect([bar().scheme, dock().scheme]).toEqual(['dark', 'dark']);
    await set('appearance.text', 'dark');
    cut();
    expect([bar().scheme, dock().scheme]).toEqual(['light', 'light']);
    await set('appearance.text', 'auto');
    cut();
    expect([bar().scheme, dock().scheme]).toEqual(['light', 'dark']);
  });

  it('are all solid while Windows has less transparency, and have their pictures back when it has more', async () => {
    const before = [paneOf(bar()), paneOf(dock())];
    core.patch({ appearance: { ...core.state.appearance, reduceTransparency: true } });
    cut();
    expect([bar().step, dock().step, bar().image, dock().image]).toEqual(['solid', 'solid', null, null]);
    core.patch({ appearance: { ...core.state.appearance, reduceTransparency: false } });
    cut();
    expect([paneOf(bar()), paneOf(dock())]).toEqual(before);
    expect([bar().image, dock().image]).toEqual(['bar.jpg', 'dock.jpg']);
  });
});

describe('what is in force of motion, the accent and the wallpaper accent', () => {
  it('is fewer animations when the person chose them, or Windows says so', async () => {
    expect(core.state.appearance).toMatchObject({ reduceMotion: false, windowsReduceMotion: false });
    await set('appearance.motion', 'fewer');
    expect(core.state.appearance).toMatchObject({ reduceMotion: true, windowsReduceMotion: false });
    await set('appearance.motion', 'windows');
    expect(core.state.appearance.reduceMotion).toBe(false);
    // Windows says so: the person's choice can only take animation away, never give it back.
    core.patch({ appearance: { ...core.state.appearance, windowsReduceMotion: true, reduceMotion: true } });
    await set('appearance.motion', 'fewer');
    await set('appearance.motion', 'windows');
    expect(core.state.appearance).toMatchObject({ reduceMotion: true, windowsReduceMotion: true });
    core.patch({ appearance: { ...core.state.appearance, windowsReduceMotion: false, reduceMotion: false } });
    await pause();
  });

  it('is told in the message that carries the settings, once', async () => {
    await set('appearance.motion', 'fewer');
    const patches = told.filter((e) => e.event === 'shell://state').map((e) => e.payload as StatePatch);
    expect(patches).toHaveLength(1);
    expect(patches[0]).toMatchObject({ settings: { appearance: { motion: 'fewer' } }, appearance: { reduceMotion: true } });
  });

  it('has the colour that was chosen as the accent in force, with what Windows says and the wallpaper accent beside it', async () => {
    const { windowsAccent } = core.state.appearance;
    const colours = entryOf('appearance.accent')!.colours!;
    expect(core.state.appearance.accent).toBe(colours.blue);
    for (const [word, colour] of Object.entries(colours)) {
      await set('appearance.accent', word);
      expect([core.state.appearance.accent, core.state.appearance.windowsAccent]).toEqual([colour, windowsAccent]);
    }
    // Windows' own is what Windows says; the wallpaper's is the colour of the picture, and Windows' where the picture has none.
    await set('appearance.accent', 'windows');
    expect(core.state.appearance.accent).toBe(windowsAccent);
    await set('appearance.accent', 'wallpaper');
    expect(core.state.appearance.wallpaperAccent).toMatch(/^#[0-9a-f]{6}$/);
    expect(core.state.appearance.accent).toBe(core.state.appearance.wallpaperAccent);
    core.patch({ appearance: { ...core.state.appearance, windowsAccent: '#123456' } });
    await set('appearance.motion', 'fewer');
    expect(core.state.appearance.accent).toBe(core.state.appearance.wallpaperAccent);
    await ask('reset_settings', { paths: ['appearance.accent', 'appearance.motion'] });
    expect(core.state.appearance.accent).toBe(colours.blue);
    core.patch({ appearance: { ...core.state.appearance, windowsAccent } });
  });

  it('tells the pages the accent when it changes, in the message that carries the setting', async () => {
    await set('appearance.accent', 'teal');
    const patches = told.filter((e) => e.event === 'shell://state').map((e) => e.payload as StatePatch);
    expect(patches).toHaveLength(1);
    expect(patches[0]).toMatchObject({ settings: { appearance: { accent: 'teal' } }, appearance: { accent: entryOf('appearance.accent')!.colours!.teal } });
    await ask('reset_settings', { paths: ['appearance.accent'] });
  });
});

describe('the switches in the page address', () => {
  it('start a page with the kind of glass and the strength that they name, and nothing else changes', () => {
    vi.stubGlobal('location', { search: '?material=frosted&glass=thin' });
    const state = initialState();
    expect(state.settings.appearance).toMatchObject({ material: 'frosted', glass: 'thin' });
    expect([state.glass.dock.material, state.glass.dock.step]).toEqual(['frosted', 'thin']);
    expect({ ...state.settings, appearance: undefined }).toEqual({ ...defaultSettings(), appearance: undefined });
  });

  it('have a solid start with `?glass=solid`', () => {
    vi.stubGlobal('location', { search: '?glass=solid' });
    expect(initialState().glass.bars.map(({ step }) => step)).toEqual(['solid']);
  });

  it('take nothing but the words of the table, and the usual values are liquid and standard whatever they say', () => {
    for (const search of ['?material=jelly', '?glass=heavy', '?material=', '?glass=Thin', '']) {
      vi.stubGlobal('location', { search });
      expect(mockGlass(), search).toEqual({});
      expect(initialState().settings.appearance).toMatchObject({ material: 'liquid', glass: 'standard' });
    }
    vi.stubGlobal('location', { search: '?material=frosted' });
    // What a reset gives is the table's, not the address's.
    expect(defaultSettings().appearance).toMatchObject({ material: 'liquid', glass: 'standard' });
  });
});
