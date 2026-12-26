// The windows of an app at its icon in the dock: the stand-in core opens them, keeps them up to date and puts them away as the
// real core does (`src-tauri/src/previews.rs`), so that the two pages can be tried in a browser.

import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { EDGE, GAP_ABOVE } from '../panel-place';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { DockApp, PreviewsShow } from '../types';
import { startMockCore, type MockCore, type MockHost, type MockPreviews } from './core';

let core: MockCore;
let page: BroadcastChannel;
/** What the previews' page was asked to draw, and for which app the dock's page was told that they are on show. */
let drawn: PreviewsShow[] = [];
let told: (string | null)[] = [];
/** What is on the stage. */
let shown: MockPreviews | null = null;
/** Where the dock's frame is on it. */
const BOTTOM = { x: 0, y: 820, width: 1536, height: 140 };
let dock = BOTTOM;

const invoke = (from: 'dock' | 'previews', command: string, args: Record<string, unknown> = {}) =>
  page.postMessage({ t: 'invoke', id: 1, from, command, args } satisfies MockMessage);

const host: MockHost = {
  showPanel: () => null,
  hidePanel: () => undefined,
  screen: () => ({ width: 1536, height: 960, dock }),
  showPreviews: (previews) => {
    shown = previews;
    return null;
  },
  windowRect: () => ({ x: 0, y: 0, width: 800, height: 600 }),
  workArea: () => ({ x: 0, y: 28, width: 1536, height: 850 }),
  showQuick: () => null,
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
    if (m.t !== 'event') return;
    if (m.event === 'dock://previews') told.push((m.payload as { id: string | null }).id);
    if (m.event !== 'previews://show') return;
    const show = m.payload as PreviewsShow;
    drawn.push(show);
    // The page answers with a place for the picture of each window, one below the other.
    const places = show.windows.map(({ id }, i) => ({ id, rect: { x: 36, y: 60 + i * 150, width: 200, height: 120 } }));
    invoke('previews', 'previews_ready', { token: show.token, width: 240, height: 180, pad: 28, places });
  };
});
afterAll(() => page.close());

const pause = (ms = 20) => new Promise((resolve) => setTimeout(resolve, ms));
/** Waits for something that is on its way, and not for a time: what the core answers comes later on a computer that is busy with other tests. */
async function until(done: () => boolean, most = 5000) {
  for (let waited = 0; !done() && waited < most; waited += 10) await pause(10);
}
/** What has come so far, which says whether something more is on its way. */
const seen = () => `${drawn.length}/${told.length}/${shown === null ? 'none' : 'on stage'}`;
/**
 * Waits until the core has gone quiet: a moment for its answers to start (the page answers the core, which answers the page, on timers of
 * the browser), then until nothing has come for a little while. A fixed pause is too short for a computer that is busy with other tests.
 */
async function settled() {
  await pause();
  for (let quiet = 0, last = seen(); quiet < 50; ) {
    await pause(10);
    const now = seen();
    if (now === last) quiet += 10;
    else [quiet, last] = [0, now];
  }
}
const app = (id: string) => core.state.dock.find((i): i is DockApp => i.kind === 'app' && i.id === id)!;
const ICON = { x: 700, y: 40, width: 52, height: 82 };
async function rest(id: string, icon = ICON) {
  invoke('dock', 'show_previews', { id, icon });
  await settled();
}

beforeEach(async () => {
  invoke('dock', 'activate_app', { id: 'browser' });
  await settled();
  drawn = [];
  told = [];
});

describe('the windows of an app above its icon', () => {
  it('are drawn by the page, put above the icon, and told to the dock', async () => {
    await rest('browser');
    expect(drawn).toHaveLength(1);
    expect(drawn[0]).toMatchObject({ app: 'browser', name: 'Browser', icon: 'browser', more: 0 });
    expect(drawn[0]!.windows.map((w) => w.title)).toEqual(app('browser').windows.map((w) => w.title));
    expect(told).toEqual(['browser']);
    // Above the middle of the icon, 12 pixels from it.
    expect(shown!.content).toEqual({ x: 700 + 26 - 120, y: 820 + 40 - 12 - 180, width: 240, height: 180 });
    expect(shown!.pictures[0]!.rect).toMatchObject({ x: shown!.content.x + 8, y: shown!.content.y + 32 });
  });

  it('give way to those of the next app, and are asked for only once', async () => {
    await rest('browser');
    await rest('browser');
    await rest('notes');
    expect(drawn.map((d) => d.app)).toEqual(['browser', 'notes']);
    expect(told).toEqual(['browser', 'notes']);
  });

  it('are not there for an app without a window, for another page, or when they are switched off', async () => {
    await rest('mail');
    invoke('previews', 'show_previews', { id: 'browser', icon: ICON });
    invoke('dock', 'set_setting', { path: 'dock.previews', value: false });
    await rest('browser');
    expect(drawn).toEqual([]);
    invoke('dock', 'set_setting', { path: 'dock.previews', value: true });
    await rest('browser');
    invoke('dock', 'set_setting', { path: 'dock.previews', value: false });
    await until(() => told.length >= 2);
    expect(told).toEqual(['browser', null]);
    invoke('dock', 'set_setting', { path: 'dock.previews', value: true });
  });

  it('follow the windows of the app, and go with the last one', async () => {
    await rest('notes');
    const [first] = app('notes').windows;
    invoke('dock', 'minimize_window', { id: first!.id });
    await until(() => drawn.at(-1)?.windows[0]?.minimized === true && shown?.pictures[0]?.minimized === true);
    expect(drawn.at(-1)!.windows[0]!.minimized).toBe(true);
    expect(shown!.pictures[0]!.minimized).toBe(true);
    invoke('previews', 'close_window', { id: first!.id });
    await until(() => shown === null && told.at(-1) === null);
    expect(shown).toBeNull();
    expect(told.at(-1)).toBeNull();
    invoke('dock', 'launch_app', { id: 'notes' });
    await pause();
  });

  it('go when one of the windows is gone to, and when a menu or Search opens', async () => {
    for (const [command, args] of [
      ['activate_window', { id: app('browser').windows[0]!.id }],
      ['open_panel', { request: { kind: 'hub' }, anchor: { rect: ICON, side: 'above', align: 'center' } }],
      ['open_surface', { name: 'search' }],
    ] as const) {
      await rest('browser');
      expect(shown).not.toBeNull();
      invoke('dock', command, args);
      // The dock is told as well, and what is still on its way would come into the next test.
      await until(() => shown === null && told.at(-1) === null);
      expect(shown).toBeNull();
      invoke('dock', 'close_panel');
      invoke('dock', 'close_surface', { name: 'search' });
      await pause();
    }
  });

  it('stay while the pointer is on them, on the icon or on the way between, and go a moment after it has left', async () => {
    await rest('browser');
    const { content } = shown!;
    const icon = { x: ICON.x + 20, y: 820 + 80 };
    const between = { x: icon.x, y: content.y + content.height + 5 };
    for (const at of [icon, between, { x: content.x + 5, y: content.y + 5 }]) {
      core.pointerAt(at);
      await pause(330);
      expect(shown).not.toBeNull();
    }
    // Away for less than the 300 ms after which they go. The clock is the real one, and a busy computer may wake the test late: then the try says nothing.
    let away = Infinity;
    for (let tries = 0; tries < 10 && away >= 290; tries++) {
      if (shown === null) await rest('browser');
      const from = performance.now();
      core.pointerAt({ x: 10, y: 10 });
      await pause(150);
      core.pointerAt(icon);
      away = performance.now() - from;
    }
    await pause(330);
    if (away < 290) expect(shown).not.toBeNull();
    else await rest('browser');
    told = told.slice(-1);
    core.pointerAt(null);
    await until(() => shown === null && told.at(-1) === null);
    expect(shown).toBeNull();
    expect(told).toEqual(['browser', null]);
  });
});

describe('the same beside a dock at the side', () => {
  const bar = 28;
  // The icon is at the edge, 200 pixels down the frame, and reaches 95 pixels into the screen.
  const cases = [
    { edge: 'left', frame: { x: 0, y: bar, width: 357, height: 932 }, icon: { x: 15, y: 200, width: 82, height: 52 }, at: 97 + GAP_ABOVE },
    { edge: 'right', frame: { x: 1179, y: bar, width: 357, height: 932 }, icon: { x: 260, y: 200, width: 82, height: 52 }, at: 1179 + 260 - GAP_ABOVE - 240 },
  ] as const;

  it.each(cases)('at the $edge', async ({ edge, frame, icon, at }) => {
    invoke('dock', 'set_setting', { path: 'dock.position', value: edge });
    await until(() => core.state.dockEdge === edge);
    expect(core.state.dockEdge).toBe(edge);
    dock = frame;
    try {
      await rest('browser', icon);
      const middle = bar + 200 + 26;
      expect(shown!.content).toEqual({ x: at, y: middle - 90, width: 240, height: 180 });
      // As wide as what is left beside the icon, and as high as the screen below the menu bar.
      expect(drawn[0]!.room).toEqual({ width: 1536 - 97 - GAP_ABOVE - EDGE, height: 960 - bar - EDGE * 2 });

      // From the edge of the screen across the icon to the windows, and nowhere else.
      const outwards = edge === 'left' ? 1 : -1;
      const wall = edge === 'left' ? 1 : 1535;
      for (const x of [wall, wall + 60 * outwards, wall + 102 * outwards]) {
        core.pointerAt({ x, y: middle });
        await pause(320);
        expect(shown).not.toBeNull();
      }
      core.pointerAt({ x: wall + 60 * outwards, y: middle + 40 });
      await until(() => shown === null);
      expect(shown).toBeNull();
    } finally {
      dock = BOTTOM;
      invoke('dock', 'set_setting', { path: 'dock.position', value: 'bottom' });
      await pause(340);
    }
  });
});
