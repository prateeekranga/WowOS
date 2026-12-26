// The view of all windows: the stand-in core opens it, keeps it up to date and lets its windows glide there and back as the real
// core does (`src-tauri/src/overview.rs`), so that its page can be tried in a browser.

import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { DockApp, OverviewShow, Rect, SurfaceName, SurfaceShow } from '../types';
import { startMockCore, type MockCore, type MockHost, type MockOverview } from './core';

let core: MockCore;
let page: BroadcastChannel;
/** What the view's page was asked to draw, and how often it was told that the view is being left, and that it is hidden. */
let drawn: OverviewShow[] = [];
let left = 0;
let hidden = 0;
/** What was drawn over the page, one after another, and which surface is on the stage. */
let shown: (MockOverview | null)[] = [];
let visible: SurfaceName | null = null;
let loaded = false;

const HOME: Rect = { x: 100, y: 100, width: 800, height: 600 };
const DESK: Rect = { x: 0, y: 28, width: 1536, height: 850 };
const placeOf = (i: number): Rect => ({ x: 40 + i * 220, y: 300, width: 200, height: 150 });

const invoke = (from: SurfaceName, command: string, args: Record<string, unknown> = {}) =>
  page.postMessage({ t: 'invoke', id: 1, from, command, args } satisfies MockMessage);

const host: MockHost = {
  showPanel: () => null,
  hidePanel: () => undefined,
  screen: () => ({ width: 1536, height: 960, dock: { x: 0, y: 820, width: 1536, height: 140 } }),
  showPreviews: () => null,
  windowRect: () => HOME,
  workArea: () => DESK,
  showQuick: () => null,
  showOverview: (overview) => shown.push(overview),
  openSurface: (name) => {
    // The page loads once.
    if (name === 'overview' && !loaded) invoke('overview', 'surface_loaded');
    loaded = true;
  },
  showSurface: (name) => (visible = name),
  backdropFor: () => null,
  closeSurface: (name) => {
    if (visible === name) visible = null;
  },
  themeChanged: () => undefined,
  fileWords: () => undefined,
};

beforeAll(() => {
  core = startMockCore(host);
  page = new BroadcastChannel(MOCK_CHANNEL);
  page.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t !== 'event' || m.to !== 'overview') return;
    if (m.event === 'overview://leave') left++;
    if (m.event === 'surface://hide') hidden++;
    const show = m.event === 'surface://show' ? (m.payload as SurfaceShow).overview : m.event === 'overview://windows' ? (m.payload as OverviewShow) : undefined;
    if (!show) return;
    drawn.push(show);
    invoke('overview', 'overview_places', { token: show.token, places: show.windows.map(({ id }, i) => ({ id, rect: placeOf(i) })) });
    if (m.event === 'surface://show') invoke('overview', 'surface_ready');
  };
});
afterAll(() => page.close());

const pause = (ms = 60) => new Promise((resolve) => setTimeout(resolve, ms));
/**
 * Waits until `done` holds, looking every few milliseconds. The stand-in answers on timers of its own, and a computer that is busy with the
 * other test files answers later than any fixed pause allows, so a test waits for what it expects and not for a time. It gives up after a
 * few seconds, and the expectation that follows says what was missing.
 */
async function until(done: () => boolean, most = 4000) {
  for (let waited = 0; !done() && waited < most; waited += 10) await pause(10);
}
const apps = () => core.state.dock.filter((i): i is DockApp => i.kind === 'app');
const all = () => apps().flatMap((app) => app.windows);
const ids = (show: OverviewShow | undefined) => show?.windows.map(({ id }) => id).sort((a, b) => a - b);

async function away() {
  if (visible === 'overview') invoke('overview', 'close_surface', { name: 'overview' });
  await until(() => visible === null);
  // Told that it is hidden, and nothing more on its way.
  await pause(30);
}
/**
 * Asks for the view, of one app or of all, and waits until it has been drawn for that: from nothing the page is drawn, told where the
 * windows are, and shown gliding there (two pictures); where it is up already it is drawn again for what was asked, or, asked for what is
 * shown, left.
 */
async function open(only?: string) {
  const before = { up: visible === 'overview', left, app: drawn.at(-1)?.app ?? null };
  const app = only ? apps().find((one) => one.id === only)!.name : null;
  if (only) invoke('dock', 'show_windows', { id: only });
  else invoke('bar', 'run_action', { id: 'open-overview' });
  if (!before.up) await until(() => visible === 'overview' && drawn.at(-1)?.app === app && shown.length >= 2);
  else if (before.app === app) await until(() => left > before.left);
  else await until(() => drawn.at(-1)?.app === app);
}

beforeEach(async () => {
  await away();
  [drawn, shown, left, hidden] = [[], [], 0, 0];
});

describe('the view of all windows', () => {
  it('begins with every window where it is, and lets them glide to their places', async () => {
    await open();
    expect(visible).toBe('overview');
    expect(ids(drawn[0])).toEqual(all().map(({ id }) => id).sort((a, b) => a - b));
    expect(drawn[0]).toMatchObject({ app: null, desktop: DESK });
    expect(drawn[0]!.windows[0]!.id, 'the window in front is the first').toBe(all().find((w) => w.focused)!.id);
    const [first, then] = shown;
    expect(first).toMatchObject({ lasts: 0, desktop: { rect: DESK, strength: 1 } });
    expect(first!.pictures.every(({ place, strength, id }) => (all().find((w) => w.id === id)!.minimized ? strength === 0 : strength === 1 && place === HOME))).toBe(true);
    expect(then).toMatchObject({ lasts: 320, desktop: { strength: 0 } });
    for (const { id, place } of then!.pictures) expect(place).toEqual(placeOf(drawn[0]!.windows.findIndex((w) => w.id === id)));
  });

  it('shows the windows of the app in front for its own shortcut', async () => {
    invoke('bar', 'run_action', { id: 'open-app-overview' });
    await until(() => visible === 'overview' && drawn.length > 0);
    const front = apps().find((app) => app.id === core.state.front.appId)!;
    expect([visible, drawn[0]!.app]).toEqual(['overview', front.name]);
    expect(ids(drawn[0])).toEqual(front.windows.map(({ id }) => id).sort((a, b) => a - b));
  });

  it('lets them glide back before it goes', async () => {
    await open();
    invoke('overview', 'close_surface', { name: 'overview' });
    await until(() => left === 1 && shown.at(-1)?.lasts === 240);
    expect([left, visible]).toEqual([1, 'overview']);
    expect(shown.at(-1)).toMatchObject({ lasts: 240, desktop: { strength: 1 } });
    await until(() => visible === null && hidden === 1 && shown.at(-1) === null);
    expect([visible, hidden, shown.at(-1)]).toEqual([null, 1, null]);
  });

  it('goes to the window that was chosen', async () => {
    await open();
    const other = all().find((w) => !w.focused && !w.minimized)!;
    invoke('overview', 'overview_pick', { id: other.id });
    await until(() => visible === null && core.state.front.windowId === other.id);
    expect(visible).toBeNull();
    expect(core.state.front.windowId).toBe(other.id);
  });

  it('shows the windows of one app, and then of all without going away', async () => {
    const app = apps().find((one) => one.windows.length > 1)!;
    await open(app.id);
    expect(drawn.at(-1)?.app).toBe(app.name);
    expect(ids(drawn.at(-1))).toEqual(app.windows.map(({ id }) => id).sort((a, b) => a - b));
    await open();
    expect([visible, left]).toEqual(['overview', 0]);
    expect(drawn.at(-1)?.app).toBeNull();
    expect(ids(drawn.at(-1))?.length).toBe(all().length);
    // Asked for once more, it goes.
    await open();
    expect(left).toBe(1);
  });

  it('closes up when a window goes, and keeps the others in their order', async () => {
    await open();
    const before = drawn[0]!.windows.map(({ id }) => id);
    const gone = before[1]!;
    invoke('overview', 'close_window', { id: gone });
    await until(() => drawn.length >= 2 && shown.at(-1)?.lasts === 220);
    expect(visible).toBe('overview');
    expect(drawn).toHaveLength(2);
    expect(drawn[1]!.windows.map(({ id }) => id)).toEqual(before.filter((id) => id !== gone));
    expect(shown.at(-1)).toMatchObject({ lasts: 220, desktop: { strength: 0 } });
  });

  it('keeps a dock that hides itself in view', async () => {
    invoke('settings', 'set_setting', { path: 'dock.autoHide', value: 'always' });
    await until(() => core.state.dockHidden, 6000);
    expect(core.state.dockHidden).toBe(true);
    await open();
    await until(() => !core.state.dockHidden);
    expect(core.state.dockHidden).toBe(false);
    invoke('settings', 'set_setting', { path: 'dock.autoHide', value: 'never' });
    await until(() => core.state.settings.dock.autoHide === 'never');
  });
});
