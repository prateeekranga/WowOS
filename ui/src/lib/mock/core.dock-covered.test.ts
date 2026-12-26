// `Hide the dock: When covered` in the stand-in, as the real core judges it (`src-tauri/src/pointer.rs`, `covered`): a window of the app in front lies
// over the place the dock keeps for itself, whether it fills the screen or not. A stage with the dock hidden only when a window is maximised would show
// the person, and the lead who tries the delays on it, a different set of moments from the program's.

import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { DockApp, Rect } from '../types';
import { startMockCore, type MockCore, type MockHost } from './core';

const SCREEN = { width: 1536, height: 960 };
/** Where the windows are, by id: the test moves them. */
const rects = new Map<number, Rect>();
const ELSEWHERE: Rect = { x: 100, y: 80, width: 500, height: 300 };

const host: MockHost = {
  showPanel: () => 'data:glass',
  hidePanel: () => undefined,
  screen: () => ({ ...SCREEN, dock: { x: 0, y: 820, width: SCREEN.width, height: 140 } }),
  showPreviews: (shown) => shown && 'data:glass',
  windowRect: (id) => rects.get(id) ?? ELSEWHERE,
  workArea: () => ({ x: 0, y: 28, width: SCREEN.width, height: SCREEN.height - 28 }),
  showQuick: (shown) => shown && 'data:glass',
  showOverview: () => undefined,
  openSurface: () => undefined,
  showSurface: () => undefined,
  backdropFor: () => 'data:glass',
  closeSurface: () => undefined,
  themeChanged: () => undefined,
  fileWords: () => undefined,
};

let core: MockCore;
let page: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();

beforeAll(() => {
  core = startMockCore(host);
  page = new BroadcastChannel(MOCK_CHANNEL);
  page.onmessage = (e: MessageEvent<MockMessage>) => {
    if (e.data.t === 'result') waiting.get(e.data.id)?.(e.data);
  };
});
afterAll(() => page.close());

function ask(command: string, args: Record<string, unknown> = {}): Promise<unknown> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value) : reject(new Error(String(m.value)))));
    page.postMessage({ t: 'invoke', id, from: 'settings', command, args } satisfies MockMessage);
  });
}
/** Waits for the state, and not for a time that a busy computer can overrun. */
async function until(done: () => boolean): Promise<void> {
  for (let tries = 0; tries < 300 && !done(); tries++) await new Promise((resolve) => setTimeout(resolve, 10));
}
const pause = (ms = 30) => new Promise((resolve) => setTimeout(resolve, ms));

/** An app with two windows, and the id of each. */
const app = (): DockApp => core.state.dock.find((item): item is DockApp => item.kind === 'app' && item.windows.length >= 2)!;

describe('the dock that hides while it is covered, in the stand-in', () => {
  it('stays while a window of the app in front is somewhere else, hides when one lies over its place, and comes back when it goes', async () => {
    const [first, second] = app().windows;
    await ask('set_setting', { path: 'dock.autoHide', value: 'covered' });
    await ask('set_setting', { path: 'dock.hideDelay', value: 100 });
    await ask('activate_window', { id: first!.id });
    // The pointer is nowhere near the dock, and the window is not over it: nothing to hide for. The delay is 100 ms, so a wait of three times that
    // is a fair test of 'never'.
    await pause(300);
    expect(core.state.front.maximized).toBe(false);
    expect(core.state.dockHidden).toBe(false);

    // A window that is not maximised and lies over the dock's place (its strip is the lowest 6 + 48 + 22 pixels or so): the dock goes.
    rects.set(first!.id, { x: 200, y: 600, width: 600, height: 340 });
    await ask('activate_window', { id: second!.id });
    await ask('activate_window', { id: first!.id });
    await until(() => core.state.dockHidden);
    expect(core.state.dockHidden).toBe(true);

    // The window is put away from the dock's place: it comes back.
    rects.set(first!.id, ELSEWHERE);
    await ask('minimize_window', { id: first!.id });
    await ask('activate_window', { id: first!.id });
    await until(() => !core.state.dockHidden);
    expect(core.state.dockHidden).toBe(false);
  });

  it('does not count a window that is minimised, whatever its rectangle says', async () => {
    const [first, second] = app().windows;
    rects.set(first!.id, { x: 0, y: 700, width: SCREEN.width, height: 260 });
    rects.set(second!.id, { x: 0, y: 700, width: SCREEN.width, height: 260 });
    await ask('activate_window', { id: first!.id });
    await until(() => core.state.dockHidden);
    expect(core.state.dockHidden).toBe(true);
    // Both windows go to the dock: the app in front has none over the dock's place any more.
    await ask('minimize_window', { id: first!.id });
    await ask('minimize_window', { id: second!.id });
    await until(() => !core.state.dockHidden);
    expect(core.state.dockHidden).toBe(false);
  });
});
