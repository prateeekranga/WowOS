// The App Switcher in the stand-in core: which apps it offers, where the choice starts and moves, and what letting go does, as the real core has it
// (`src-tauri/src/switcher.rs`), so that the page and the stage can be tried in a browser and show what the program shows.

import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { DockApp, PanelPlacement, SurfaceName, SwitcherShow } from '../types';
import { startMockCore, type MockCore, type MockHost, type MockSwitcher } from './core';
import { initialState } from './data';

let core: MockCore;
let page: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();
/** What the page was asked to draw, where the choice went after that, and how often it was told to put the sheet away. */
let drawn: SwitcherShow[] = [];
let moves: number[] = [];
let hidden = 0;
/** What is on the stage. */
let shown: MockSwitcher | null = null;
const DESK = { x: 0, y: 28, width: 1536, height: 850 };

const host: MockHost = {
  showPanel: () => null,
  hidePanel: () => undefined,
  screen: () => ({ width: 1536, height: 960, dock: { x: 0, y: 820, width: 1536, height: 140 } }),
  showPreviews: () => null,
  windowRect: () => DESK,
  workArea: () => DESK,
  showQuick: () => null,
  showSwitcher: (switcher) => {
    shown = switcher;
    return switcher && 'data:glass';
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
    if (m.t !== 'event' || m.to !== 'switcher') return;
    if (m.event === 'switcher://show') drawn.push(m.payload as SwitcherShow);
    if (m.event === 'switcher://move') moves.push((m.payload as { selected: number }).selected);
    if (m.event === 'switcher://hide') hidden++;
  };
});
afterAll(() => page.close());

function ask<T = unknown>(command: string, args: Record<string, unknown> = {}, from: SurfaceName = 'switcher'): Promise<T> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value as T) : reject(new Error(String(m.value)))));
    page.postMessage({ t: 'invoke', id, from, command, args } satisfies MockMessage);
  });
}
/** Until the page has heard all that was said before this: an answer comes after everything that was sent before it. */
const heard = () => ask('get_state');

/** The running apps of the dock, and their names in order as the sheet has them. */
const running = () => core.state.dock.filter((item): item is DockApp => item.kind === 'app' && item.windows.length > 0);
const names = () => drawn.at(-1)!.apps.map((app) => app.name);
/** Only these apps have windows, and none is in front. */
function onlyThese(...ids: string[]) {
  const { dock, front } = initialState();
  core.patch({ dock: dock.map((item) => (item.kind === 'app' && !ids.includes(item.id) ? { ...item, running: false, windows: [] } : item)), front });
}

beforeEach(async () => {
  core.switcherKey('escape');
  const { dock, front } = initialState();
  core.patch({ dock, front });
  await ask('set_setting', { path: 'overview.appSwitcher', value: true }, 'settings');
  // Each was in front once, so that a test does not begin with the order that the one before it left.
  for (const id of ['terminal', 'code', 'notes', 'browser']) await ask('activate_app', { id }, 'dock');
  [drawn, moves, hidden, shown] = [[], [], 0, null];
});

describe('Alt+Tab', () => {
  it('offers the running apps, the one in front first, and chooses the next one', async () => {
    core.switcherKey('begin');
    await heard();
    expect(names()).toEqual(['Browser', 'Notes', 'Code Editor', 'Terminal']);
    expect(drawn.map((sheet) => sheet.selected)).toEqual([1]);
    core.switcherKey('letGo');
    await heard();
    expect(hidden).toBe(1);
    expect(core.state.front.appId).toBe('notes');
  });

  it('offers them by when they were used, whatever the order of the dock, so that a quick press goes back to the one before', async () => {
    await ask('activate_app', { id: 'terminal' }, 'dock');
    await ask('activate_app', { id: 'browser' }, 'dock');
    core.switcherKey('begin');
    await heard();
    expect(names()).toEqual(['Browser', 'Terminal', 'Notes', 'Code Editor']);
    core.switcherKey('letGo');
    await heard();
    expect(core.state.front.appId).toBe('terminal');
  });

  it('chooses the last one with Shift, and goes round', async () => {
    core.switcherKey('beginBack');
    core.switcherKey('next');
    core.switcherKey('back');
    core.switcherKey('first');
    core.switcherKey('last');
    await heard();
    expect(drawn.map((sheet) => sheet.selected)).toEqual([3]);
    expect(moves).toEqual([0, 3, 0, 3]);
  });

  it('starts on the first app when the desktop is in front, and with Shift on the last', async () => {
    onlyThese('notes', 'code', 'terminal');
    core.switcherKey('begin');
    core.switcherKey('escape');
    core.switcherKey('beginBack');
    await heard();
    expect(names()).toEqual(['Notes', 'Code Editor', 'Terminal']);
    expect(drawn.map((sheet) => sheet.selected)).toEqual([0, 2]);
  });

  it('starts on the first app when the one in front has put all its windows away and is offered last', async () => {
    onlyThese('notes', 'code');
    await ask('activate_app', { id: 'notes' }, 'dock');
    // As it is for a moment while the window goes: still in front, and minimized.
    const [window] = running().find((app) => app.id === 'notes')!.windows;
    window!.minimized = true;
    core.switcherKey('begin');
    await heard();
    expect(names()).toEqual(['Code Editor', 'Notes']);
    expect(drawn.at(-1)!.selected).toBe(0);
  });

  it('opens for a single app only when that is not in front', async () => {
    onlyThese('notes');
    core.switcherKey('begin');
    await heard();
    expect(names()).toEqual(['Notes']);
    expect(drawn[0]!.selected).toBe(0);
    core.switcherKey('letGo');
    expect(core.state.front.appId).toBe('notes');
    core.switcherKey('begin');
    core.switcherKey('beginBack');
    await heard();
    expect(drawn).toHaveLength(1);
  });

  it('does nothing with no app, or when it is not switched on', async () => {
    onlyThese();
    expect(running()).toEqual([]);
    core.switcherKey('begin');
    await ask('set_setting', { path: 'overview.appSwitcher', value: false }, 'settings');
    onlyThese('notes', 'code');
    core.switcherKey('begin');
    await heard();
    expect(drawn).toEqual([]);
  });

  it('stays where it is with Escape', async () => {
    core.switcherKey('begin');
    core.switcherKey('next');
    core.switcherKey('escape');
    await heard();
    expect([moves, hidden]).toEqual([[2], 1]);
    expect(core.state.front.appId).toBe('browser');
  });
});

describe('the page of the App Switcher', () => {
  it('is shown in the middle when it says how large it is, with the picture behind it', async () => {
    core.switcherKey('begin');
    await heard();
    const placed = await ask<PanelPlacement>('switcher_ready', { token: drawn[0]!.token, width: 400, height: 140, pad: 28 });
    expect(placed).toEqual({ backdrop: 'data:glass' });
    expect(shown).toMatchObject({ content: { x: 568, y: 410, width: 400, height: 140 }, pad: 28 });
  });

  it('gets an answer and no picture for a sheet that is not wanted any more, as from the program', async () => {
    core.switcherKey('begin');
    core.switcherKey('escape');
    await heard();
    expect(await ask('switcher_ready', { token: drawn[0]!.token, width: 400, height: 140, pad: 28 })).toEqual({ backdrop: null });
    expect(shown).toBeNull();
  });

  it('chooses with the pointer, and goes there with a click', async () => {
    core.switcherKey('begin');
    await ask('switcher_pick', { id: 'terminal', go: false });
    expect([moves, hidden, core.state.front.appId]).toEqual([[3], 0, 'browser']);
    await ask('switcher_pick', { id: 'code', go: true });
    expect([moves, hidden, core.state.front.appId]).toEqual([[3, 2], 1, 'code']);
    // It is over: a late click means nothing.
    await ask('switcher_pick', { id: 'notes', go: true });
    expect(core.state.front.appId).toBe('code');
  });
});
