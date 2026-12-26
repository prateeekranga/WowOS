// The way into Settings by a page or a row (`run_action settings:hub`) on the stage, where Settings is a frame that is made when it is asked for.
// The real core gives a window that it makes the word in its address and tells one that is open by `settings://section`
// (`open_settings` of `src-tauri/src/overlays.rs`). The stage cannot give the frame a word in its address, and the page loads for longer than the
// stand-in once waited before it told it, so the page stayed on General: the word now waits until the page says that it is up (`surface_ready`).
// A core without a stage (a page opened on its own) tells it at once: `core.wallpaper.test.ts` holds that.

import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import { startMockCore, type MockHost } from './core';

let page: BroadcastChannel;
/** The Settings page as the stage makes it: a frame that is there from `openSurface` and listens only once it has loaded. */
let listening = false;
/** The words that the page heard, in order, and how often the stage was asked for the frame and told that it is gone. */
let heard: string[] = [];
let opened = 0;
let closed = 0;

const host: MockHost = {
  showPanel: () => null,
  hidePanel: () => undefined,
  screen: () => ({ width: 1536, height: 960, dock: { x: 0, y: 820, width: 1536, height: 140 } }),
  showPreviews: () => null,
  windowRect: () => ({ x: 0, y: 0, width: 800, height: 600 }),
  workArea: () => ({ x: 0, y: 28, width: 1536, height: 850 }),
  showQuick: () => null,
  showOverview: () => undefined,
  openSurface: (name) => {
    if (name === 'settings') opened += 1;
  },
  showSurface: () => undefined,
  backdropFor: () => null,
  closeSurface: (name) => {
    if (name === 'settings') closed += 1;
  },
  themeChanged: () => undefined,
  fileWords: () => undefined,
};

const invoke = (from: 'panel' | 'settings', command: string, args: Record<string, unknown> = {}) =>
  page.postMessage({ t: 'invoke', id: 1, from, command, args } satisfies MockMessage);
const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
/** Waits for something that is on its way, and not for a time: a computer that is busy with other tests answers late. */
async function until(done: () => boolean, most = 5000) {
  for (let waited = 0; !done() && waited < most; waited += 10) await pause(10);
}
/** The frame has loaded: it listens, and says that it is up, as `Settings.svelte` does once it is mounted. */
function load() {
  listening = true;
  invoke('settings', 'surface_ready');
}
/** The person closes the window (Escape), as the page asks the core to. */
async function close() {
  const before = closed;
  invoke('settings', 'close_surface', { name: 'settings' });
  await until(() => closed > before);
  listening = false;
}

beforeAll(() => {
  startMockCore(host);
  page = new BroadcastChannel(MOCK_CHANNEL);
  page.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'event' && m.event === 'settings://section' && listening) heard.push(String(m.payload));
  };
});
afterAll(() => page.close());

beforeEach(async () => {
  heard = [];
  if (listening) await close();
  opened = 0;
});

describe('Settings opened at a page from the stage', () => {
  it('hears the word although its frame loads for longer than the stand-in once waited, and not before it says that it is up', async () => {
    invoke('panel', 'run_action', { id: 'settings:hub' });
    await until(() => opened > 0);
    // The frame is still loading: nothing is told to it that it could not hear, and the word is not given up.
    await pause(400);
    expect(heard).toEqual([]);
    load();
    await until(() => heard.length > 0);
    expect(heard).toEqual(['hub']);
  });

  it('is told at once while the frame is up already, with no second saying that it is up', async () => {
    invoke('panel', 'run_action', { id: 'settings:wallpaper' });
    await until(() => opened > 0);
    load();
    await until(() => heard.length > 0);
    invoke('panel', 'run_action', { id: 'settings:dock.size' });
    await until(() => heard.length > 1);
    expect(heard).toEqual(['wallpaper', 'dock.size']);
    expect(opened).toBe(2);
  });

  it('waits again when the window was closed and is made anew, and gives the newest word to a frame that was asked twice while it loaded', async () => {
    invoke('panel', 'run_action', { id: 'settings:hub' });
    invoke('panel', 'run_action', { id: 'about' });
    await until(() => opened > 1);
    await pause(300);
    expect(heard).toEqual([]);
    load();
    await until(() => heard.length > 0);
    await pause(100);
    expect(heard).toEqual(['about']);
    await close();
    // The old word is not kept for the next window.
    invoke('panel', 'run_action', { id: 'settings:search' });
    await until(() => opened > 2);
    await pause(300);
    expect(heard).toEqual(['about']);
    load();
    await until(() => heard.length > 1);
    expect(heard).toEqual(['about', 'search']);
  });

  it('keeps no word for a window that is closed before its frame was up', async () => {
    invoke('panel', 'run_action', { id: 'settings:bar' });
    await until(() => opened > 0);
    await close();
    load();
    await pause(300);
    expect(heard).toEqual([]);
  });
});
