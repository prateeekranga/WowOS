// The stand-in core builds the dock the way the real one does (`crates/wowos-shell/src/dock_model.rs`), so that a
// drag, a drop, an unpin and the cases the core turns down can be tried in a browser and mean what they mean there.

import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { DockApp, DockItem } from '../types';
import { startMockCore, type MockCore } from './core';

let core: MockCore;
let client: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();
/** Every `shell://state` event the core sent, to see what a command announced. */
const events: unknown[] = [];

beforeAll(() => {
  core = startMockCore();
  client = new BroadcastChannel(MOCK_CHANNEL);
  client.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'result') waiting.get(m.id)?.(m);
    else if (m.t === 'event' && m.event === 'shell://state') events.push(m.payload);
  };
});

afterAll(() => {
  client.close();
});

/** Asks the core to do something, as a page does. Resolves to the result, or rejects with the core's message. */
function ask(command: string, args: Record<string, unknown> = {}): Promise<unknown> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value) : reject(new Error(String(m.value)))));
    client.postMessage({ t: 'invoke', id, from: 'dock', command, args } satisfies MockMessage);
  });
}

const apps = (): DockApp[] => core.state.dock.filter((i): i is DockApp => i.kind === 'app');
const ids = (items: readonly DockItem[] = core.state.dock) => items.map((i) => i.id);
const pins = () => core.state.settings.dock.pins;
/** The apps between the App Grid and the separator, in the order shown. */
const appIds = () => apps().map((a) => a.id);
const settle = () => new Promise((resolve) => setTimeout(resolve, 20));

describe('the stand-in dock', () => {
  it('starts as the real core would build it: the fixed items, the pins in order, then the apps that are not pinned', () => {
    expect(ids().slice(0, 2)).toEqual(['files', 'grid']);
    expect(ids().slice(-3)).toEqual(['sep-1', 'downloads', 'bin']);
    expect(appIds().slice(0, 10)).toEqual(pins());
    expect(appIds().slice(10)).toEqual(['terminal']);
    for (const a of apps()) expect(a.pinned).toBe(pins().includes(a.id));
  });

  it('moves an app in front of another, and tells everyone with one change', async () => {
    const before = events.length;
    await ask('move_dock_app', { id: 'settings', before: 'mail' });
    await settle();
    expect(pins().slice(0, 3)).toEqual(['browser', 'settings', 'mail']);
    expect(appIds().slice(0, 3)).toEqual(['browser', 'settings', 'mail']);
    // The settings and the dock arrive together, so a page never sees one without the other.
    const patches = events.slice(before) as Record<string, unknown>[];
    expect(patches).toHaveLength(1);
    expect(Object.keys(patches[0]!).sort()).toEqual(['dock', 'settings']);
  });

  it('answers a move that changes nothing with no change at all', async () => {
    const before = events.length;
    const list = [...pins()];
    // In front of the one it is already in front of, last when already last, and in front of itself.
    await ask('move_dock_app', { id: 'browser', before: list[1] });
    await ask('move_dock_app', { id: list.at(-1), before: null });
    await ask('move_dock_app', { id: 'mail', before: 'mail' });
    await settle();
    expect(pins()).toEqual(list);
    expect(events.length).toBe(before);
  });

  it('turns down what the core turns down', async () => {
    const list = [...pins()];
    const before = events.length;
    for (const id of ['', 'files', 'grid', 'downloads', 'bin', 'sep-1', 'Microsoft.Windows.Explorer', 'C:\\Windows\\EXPLORER.EXE']) {
      await expect(ask('move_dock_app', { id, before: null })).rejects.toThrow(/cannot be moved/);
      await expect(ask('pin_app', { id, pinned: true })).rejects.toThrow(/cannot be moved/);
    }
    await settle();
    expect(pins()).toEqual(list);
    expect(events.length).toBe(before);
  });

  it('lets a bad pin always be taken away', async () => {
    await expect(ask('pin_app', { id: 'files', pinned: false })).resolves.toBeNull();
  });

  it('lists the apps that are not pinned in the order they first appeared, wherever they were in the pins', async () => {
    // The terminal was running from the start. Unpin one that has been running too (the browser, then the notes)
    // and one that has not (mail, which is started now): each lands by when it appeared, not first or last.
    await ask('pin_app', { id: 'notes', pinned: false });
    await ask('pin_app', { id: 'browser', pinned: false });
    await settle();
    const loose = () => apps().filter((a) => !a.pinned).map((a) => a.id);
    // The browser and the notes were running before the terminal, in that order.
    expect(loose()).toEqual(['browser', 'notes', 'terminal']);
    // Everything that is not pinned comes after everything that is.
    const shown = appIds();
    expect(shown.slice(0, shown.length - 3)).toEqual(pins());
    // Put them back, so the next test starts as this one did.
    await ask('move_dock_app', { id: 'browser', before: pins()[0] ?? null });
    await ask('move_dock_app', { id: 'notes', before: null });
    expect(apps().every((a) => a.pinned === pins().includes(a.id))).toBe(true);
  });

  it('puts an app that quit and came back after the ones that stayed', async () => {
    // The notes were running before the terminal. Once they quit and start again they are the newest.
    await ask('quit_app', { id: 'notes', force: false });
    await ask('launch_app', { id: 'notes' });
    await ask('pin_app', { id: 'notes', pinned: false });
    expect(apps().filter((a) => !a.pinned).map((a) => a.id)).toEqual(['terminal', 'notes']);
    await ask('pin_app', { id: 'notes', pinned: true });
  });

  it('does not take the pins as a setting, however the path is spelled, as the real core does not', async () => {
    const before = [...pins()];
    for (const path of ['dock.pins', 'dock/pins']) {
      await expect(ask('set_setting', { path, value: ['', 'bin', 'notes'] })).rejects.toThrow(/pin_app/);
    }
    // One pin, by its place in the list: a different pin is a change of the list. An array for one pin is the wrong kind of value.
    await expect(ask('set_setting', { path: 'dock.pins.0', value: 'mail' })).rejects.toThrow(/pin_app/);
    await expect(ask('set_setting', { path: 'dock.pins.0', value: ['', 'bin', 'notes'] })).rejects.toThrow(/invalid type/);
    expect(pins()).toEqual(before);
    // Another setting still changes.
    await ask('set_setting', { path: 'dock.size', value: 60 });
    expect(core.state.settings.dock.size).toBe(60);
  });

  it('turns down an app it does not know, as the real core does, and unpins whatever is pinned', async () => {
    const before = [...pins()];
    await expect(ask('pin_app', { id: 'C:\\Windows\\System32\\cmd.exe', pinned: true })).rejects.toThrow(/not an app the dock knows/);
    await expect(ask('move_dock_app', { id: 'no-such-app', before: null })).rejects.toThrow(/not an app the dock knows/);
    expect(pins()).toEqual(before);
    // Taking a pin away needs no check, and an app that is not running leaves the dock.
    await ask('pin_app', { id: 'chat', pinned: false });
    expect(appIds()).not.toContain('chat');
    expect(ids().filter((id) => id === 'bin')).toHaveLength(1);
    await ask('pin_app', { id: 'chat', pinned: false });
  });

  it('hides nothing when no app is to be kept', async () => {
    const minimised = () => apps().flatMap((a) => a.windows).filter((w) => w.minimized).length;
    const before = minimised();
    await ask('hide_others', { id: null });
    await ask('hide_others', { id: 'no-such-app' });
    expect(minimised()).toBe(before);
  });
});

describe('the stand-in dock keeps folders', () => {
  const folders = () => core.state.dock.flatMap((i) => (i.kind === 'folder' ? [i.name] : []));
  const idOf = (name: string) => core.state.dock.find((i) => i.kind === 'folder' && i.name === name)!.id;

  it('between the separator and Downloads, each new one behind the others', async () => {
    await ask('add_dock_folder');
    await ask('add_dock_folder');
    await ask('add_dock_folder');
    expect(folders()).toEqual(['Projects', 'Pictures', 'Invoices']);
    expect(ids().slice(-6)).toEqual(['sep-1', ...folders().map(idOf), 'downloads', 'bin']);
    // The page is not told where one is.
    for (const item of core.state.dock.filter((i) => i.kind === 'folder')) {
      expect(Object.keys(item).sort()).toEqual(['icon', 'id', 'kind', 'name']);
      expect(item.id).toMatch(/^folder:[0-9a-f]{16}$/);
    }
  });

  it('in the order in which they are put', async () => {
    await ask('move_dock_folder', { id: idOf('Invoices'), before: idOf('Projects') });
    expect(folders()).toEqual(['Invoices', 'Projects', 'Pictures']);
    await ask('move_dock_folder', { id: idOf('Invoices'), before: null });
    expect(folders()).toEqual(['Projects', 'Pictures', 'Invoices']);
    const told = events.length;
    await ask('move_dock_folder', { id: idOf('Invoices'), before: null });
    await ask('move_dock_folder', { id: idOf('Pictures'), before: idOf('Pictures') });
    await ask('move_dock_folder', { id: 'folder:0', before: null });
    await settle();
    expect([folders(), events.length]).toEqual([['Projects', 'Pictures', 'Invoices'], told]);
  });

  it('apart from its apps: none is an app that could be pinned or moved', async () => {
    await expect(ask('move_dock_app', { id: idOf('Projects'), before: null })).rejects.toThrow('cannot be moved');
    await expect(ask('pin_app', { id: idOf('Projects'), pinned: true })).rejects.toThrow('cannot be moved');
  });

  it('until they are taken out', async () => {
    for (const name of ['Pictures', 'Projects', 'Invoices']) await ask('remove_dock_folder', { id: idOf(name) });
    expect(ids().slice(-3)).toEqual(['sep-1', 'downloads', 'bin']);
  });
});

describe('the stand-in dock, asked for an app that is running', () => {
  const app = (id: string) => apps().find((a) => a.id === id)!;
  const focused = (id: string) => app(id).windows.findIndex((w) => w.focused);

  it('brings it forward when it is asked for by name, also when it is in front already', async () => {
    await ask('activate_window', { id: app('notes').windows[0]!.id });
    expect(core.state.front.appId).toBe('notes');
    expect(core.state.settings.dock.minimizeOnClick).toBe(true);
    // What Search, the App Grid and a menu send. It used to minimise the very app that was asked for.
    await ask('activate_app', { id: 'notes' });
    expect(core.state.front.appId).toBe('notes');
    expect(app('notes').windows.every((w) => !w.minimized)).toBe(true);
    // With several windows it stays at the one in front.
    await ask('activate_app', { id: 'browser' });
    const at = focused('browser');
    expect(app('browser').windows.length).toBeGreaterThan(1);
    await ask('activate_app', { id: 'browser' });
    expect(focused('browser')).toBe(at);
  });

  it('minimises its only window on a click on the icon, and brings it back on the next', async () => {
    await ask('activate_app', { id: 'notes', click: true });
    expect(core.state.front.appId).toBe('notes');
    await ask('activate_app', { id: 'notes', click: true });
    expect(app('notes').windows.map((w) => w.minimized)).toEqual([true]);
    expect(core.state.front.appId).not.toBe('notes');
    await ask('activate_app', { id: 'notes', click: true });
    expect(app('notes').windows.map((w) => w.minimized)).toEqual([false]);
    expect(core.state.front.appId).toBe('notes');
  });

  it('steps through its windows with clicks on the icon', async () => {
    await ask('activate_app', { id: 'browser', click: true });
    const count = app('browser').windows.length;
    const at = focused('browser');
    await ask('activate_app', { id: 'browser', click: true });
    expect(focused('browser')).toBe((at + 1) % count);
    for (let i = 1; i < count; i++) await ask('activate_app', { id: 'browser', click: true });
    expect(focused('browser')).toBe(at);
  });
});

describe('the stand-in dock that hides itself', () => {
  it('comes out to say that an app could not be opened, and goes again when it is said', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      await ask('set_setting', { path: 'dock.autoHide', value: 'always' });
      vi.advanceTimersByTime(700);
      expect(core.state.dockHidden).toBe(true);
      await ask('activate_app', { id: 'store' });
      vi.advanceTimersByTime(1399);
      expect(core.state.dockHidden).toBe(true);
      vi.advanceTimersByTime(1);
      expect(core.state.dockHidden).toBe(false);
      vi.advanceTimersByTime(5699);
      expect(core.state.dockHidden).toBe(false);
      vi.advanceTimersByTime(1);
      expect(core.state.dockHidden).toBe(true);
    } finally {
      await ask('set_setting', { path: 'dock.autoHide', value: 'never' });
      vi.useRealTimers();
    }
    expect(core.state.dockHidden).toBe(false);
  });
});

describe('the stand-in dock that waits as long as it is asked to', () => {
  /** Runs `body` with the clock of the page in the test's hands, and puts the dock back as it was found. */
  async function withClock(body: () => Promise<void>) {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] });
    try {
      await body();
    } finally {
      core.dockPointer({ over: false, edge: false });
      await ask('change_settings', { changes: [{ path: 'dock.autoHide', value: 'never' }, { path: 'dock.hideDelay', value: 700 }, { path: 'dock.showDelay', value: 0 }] });
      vi.useRealTimers();
    }
    expect(core.state.dockHidden).toBe(false);
  }

  it('leaves after the time that is asked for, whatever it is', async () => {
    await withClock(async () => {
      for (const delay of [100, 2000, 5000]) {
        await ask('change_settings', { changes: [{ path: 'dock.autoHide', value: 'never' }, { path: 'dock.hideDelay', value: delay }] });
        expect(core.state.dockHidden).toBe(false);
        await ask('set_setting', { path: 'dock.autoHide', value: 'always' });
        vi.advanceTimersByTime(delay - 1);
        expect(core.state.dockHidden, `${delay}`).toBe(false);
        vi.advanceTimersByTime(1);
        expect(core.state.dockHidden, `${delay}`).toBe(true);
      }
    });
  });

  it('counts a change of the time for a wait that is running, and a wait that has passed it ends at once', async () => {
    await withClock(async () => {
      await ask('set_setting', { path: 'dock.hideDelay', value: 5000 });
      await ask('set_setting', { path: 'dock.autoHide', value: 'always' });
      vi.advanceTimersByTime(1000);
      expect(core.state.dockHidden).toBe(false);
      // A second and more has passed already, and the person asks for half a second.
      await ask('set_setting', { path: 'dock.hideDelay', value: 500 });
      vi.advanceTimersByTime(1);
      expect(core.state.dockHidden).toBe(true);
    });
  });

  it('comes out at once from the edge when the wait is none, and after the time that is asked for when it is not', async () => {
    await withClock(async () => {
      await ask('set_setting', { path: 'dock.autoHide', value: 'always' });
      vi.advanceTimersByTime(700);
      expect(core.state.dockHidden).toBe(true);
      core.dockPointer({ edge: true });
      expect(core.state.dockHidden, 'no wait: out at once').toBe(false);
      core.dockPointer({ edge: false });
      vi.advanceTimersByTime(700);
      expect(core.state.dockHidden).toBe(true);

      await ask('set_setting', { path: 'dock.showDelay', value: 300 });
      core.dockPointer({ edge: true });
      vi.advanceTimersByTime(299);
      expect(core.state.dockHidden).toBe(true);
      vi.advanceTimersByTime(1);
      expect(core.state.dockHidden).toBe(false);
      core.dockPointer({ edge: false });
      vi.advanceTimersByTime(700);
      expect(core.state.dockHidden).toBe(true);
    });
  });

  it('starts the wait again when the pointer leaves the edge on the way, and does not come out for one that is on the dock where it was', async () => {
    await withClock(async () => {
      await ask('change_settings', { changes: [{ path: 'dock.autoHide', value: 'always' }, { path: 'dock.showDelay', value: 500 }] });
      vi.advanceTimersByTime(700);
      expect(core.state.dockHidden).toBe(true);
      core.dockPointer({ edge: true });
      vi.advanceTimersByTime(400);
      core.dockPointer({ edge: false });
      vi.advanceTimersByTime(400);
      core.dockPointer({ edge: true });
      vi.advanceTimersByTime(499);
      expect(core.state.dockHidden, 'the 400 before do not count').toBe(true);
      vi.advanceTimersByTime(1);
      expect(core.state.dockHidden).toBe(false);
      // Away, only the edge brings it back: pointing where the dock would be does nothing.
      core.dockPointer({ edge: false });
      vi.advanceTimersByTime(700);
      expect(core.state.dockHidden).toBe(true);
      core.dockPointer({ over: true });
      vi.advanceTimersByTime(5000);
      expect(core.state.dockHidden).toBe(true);
    });
  });
});

describe('the stand-in dock that is given another edge', () => {
  const shown = () => ({ edge: core.state.dockEdge, hidden: core.state.dockHidden });

  it('slides out of sight, is put there, and comes out again', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    try {
      await ask('set_setting', { path: 'dock.position', value: 'left' });
      expect(shown()).toEqual({ edge: 'bottom', hidden: true });
      vi.advanceTimersByTime(299);
      expect(shown()).toEqual({ edge: 'bottom', hidden: true });
      vi.advanceTimersByTime(1);
      expect(shown()).toEqual({ edge: 'left', hidden: false });

      // One that hides itself shows where it is now, and then goes.
      await ask('set_setting', { path: 'dock.autoHide', value: 'always' });
      vi.advanceTimersByTime(10_000);
      expect(shown()).toEqual({ edge: 'left', hidden: true });
      await ask('set_setting', { path: 'dock.position', value: 'bottom' });
      vi.advanceTimersByTime(300);
      expect(shown()).toEqual({ edge: 'bottom', hidden: false });
      vi.advanceTimersByTime(5000);
      expect(shown()).toEqual({ edge: 'bottom', hidden: false });
      vi.advanceTimersByTime(700);
      expect(shown()).toEqual({ edge: 'bottom', hidden: true });
    } finally {
      await ask('set_setting', { path: 'dock.autoHide', value: 'never' });
      vi.useRealTimers();
    }
    expect(shown()).toEqual({ edge: 'bottom', hidden: false });
  });
});

describe('the stand-in pins, as the real core does them', () => {
  it('gives an installed app that the dock does not show a place when it is pinned, and takes it away when it is unpinned', async () => {
    expect(appIds()).not.toContain('maps');
    await ask('pin_app', { id: 'maps', pinned: true });
    expect(pins().at(-1)).toBe('maps');
    expect(apps().find((a) => a.id === 'maps')).toMatchObject({ name: 'Maps', pinned: true, running: false });
    expect(appIds().slice(0, pins().length)).toEqual(pins());
    await ask('pin_app', { id: 'maps', pinned: false });
    expect(pins()).not.toContain('maps');
    expect(appIds()).not.toContain('maps');
  });

  it('gives it a place when it is dragged there, too', async () => {
    await ask('move_dock_app', { id: 'weather', before: 'mail' });
    expect(pins().indexOf('weather')).toBe(pins().indexOf('mail') - 1);
    expect(appIds().slice(0, pins().length)).toEqual(pins());
    await ask('pin_app', { id: 'weather', pinned: false });
    expect(appIds()).not.toContain('weather');
  });

  it('takes away a pin that the dock does not show', async () => {
    pins().push('stale-app');
    expect(appIds()).not.toContain('stale-app');
    const before = events.length;
    await ask('pin_app', { id: 'stale-app', pinned: false });
    await settle();
    expect(pins()).not.toContain('stale-app');
    expect(events.length).toBe(before + 1);
  });

  it('writes nothing and tells nobody when a pin or an unpin changes nothing', async () => {
    const list = [...pins()];
    const before = events.length;
    // The last pin pinned again is where it was; an app that is not pinned is not pinned already.
    await ask('pin_app', { id: list.at(-1)!, pinned: true });
    await ask('pin_app', { id: 'terminal', pinned: false });
    await ask('pin_app', { id: 'no-such-app', pinned: false });
    await settle();
    expect(pins()).toEqual(list);
    expect(events.length).toBe(before);
  });

  it('puts a pinned app last when it is pinned again, which is a change', async () => {
    const list = [...pins()];
    const before = events.length;
    await ask('pin_app', { id: list[0]!, pinned: true });
    await settle();
    expect(pins()).toEqual([...list.slice(1), list[0]!]);
    expect(events.length).toBe(before + 1);
    await ask('move_dock_app', { id: list[0]!, before: list[1]! });
    expect(pins()).toEqual(list);
  });
});

describe('the stand-in dock builds its first place and its pins as the real core does', () => {
  const FILE_MANAGER = 'Microsoft.Windows.Explorer';
  const first = () => core.state.dock[0]!;

  it('shows the file manager in the first place while it has a window, named Files and pinned there, and gives the place back', async () => {
    expect(first()).toMatchObject({ kind: 'files', id: 'files' });
    const list = [...pins()];
    await ask('open_item', { id: 'files' });
    await settle();
    expect(first()).toMatchObject({ kind: 'app', id: FILE_MANAGER, name: 'Files', pinned: true, running: true });
    expect(ids().slice(0, 2)).toEqual([FILE_MANAGER, 'grid']);
    expect(ids().filter((id) => id === 'files')).toHaveLength(0);
    // Its place is outside what can be moved, and it is not one of the pins.
    expect(pins()).toEqual(list);
    expect(core.state.front.appId).toBe(FILE_MANAGER);
    // A second window is a window of the same item.
    await ask('launch_app', { id: FILE_MANAGER });
    expect((first() as DockApp).windows).toHaveLength(2);
    // A drop in the dock's own pins does not move it, and does not take it away.
    await ask('move_dock_app', { id: 'mail', before: null });
    expect(ids().slice(0, 2)).toEqual([FILE_MANAGER, 'grid']);
    await ask('move_dock_app', { id: 'mail', before: list[list.indexOf('mail') + 1] ?? null });
    expect(pins()).toEqual(list);
    // Closing the last window gives the place back to the Files item.
    for (const window of [...(first() as DockApp).windows]) await ask('close_window', { id: window.id });
    expect(first()).toMatchObject({ kind: 'files', id: 'files', name: 'Files' });
    expect(ids()).not.toContain(FILE_MANAGER);
  });

  it('gives it back when the file manager is quit, too', async () => {
    await ask('open_item', { id: 'files' });
    await ask('quit_app', { id: FILE_MANAGER, force: false });
    expect(first()).toMatchObject({ kind: 'files', id: 'files' });
  });

  it('does not show a pin of the file manager or of one of the dock\'s own items, and keeps it in the list', async () => {
    const list = [...pins()];
    pins().push(FILE_MANAGER, 'files', 'bin');
    await ask('pin_app', { id: 'maps', pinned: true });
    expect(ids().filter((id) => id === FILE_MANAGER)).toHaveLength(0);
    for (const id of ['files', 'bin']) expect(ids().filter((x) => x === id)).toHaveLength(1);
    expect(pins().slice(0, list.length)).toEqual(list);
    expect(pins().slice(-4)).toEqual([FILE_MANAGER, 'files', 'bin', 'maps']);
    expect(appIds().slice(0, list.length + 1)).toEqual([...list, 'maps']);
    // The one that is shown moves among the pins that are shown, and the hidden ones go on where they were.
    await ask('move_dock_app', { id: 'maps', before: list[0]! });
    expect(appIds()[0]).toBe('maps');
    core.state.settings.dock.pins = pins().filter((pin) => ![FILE_MANAGER, 'files', 'bin'].includes(pin));
    await ask('pin_app', { id: 'maps', pinned: false });
    expect(pins()).toEqual(list);
  });

  it('shows a pin for an app that is not installed, named by its id, among the pins in their order', async () => {
    const list = [...pins()];
    pins().push('gone-app');
    await ask('pin_app', { id: 'maps', pinned: true });
    expect(apps().find((a) => a.id === 'gone-app')).toMatchObject({ name: 'gone-app', pinned: true, running: false });
    expect(appIds().slice(0, list.length + 2)).toEqual([...list, 'gone-app', 'maps']);
    await ask('pin_app', { id: 'gone-app', pinned: false });
    await ask('pin_app', { id: 'maps', pinned: false });
    expect(pins()).toEqual(list);
    expect(appIds()).not.toContain('gone-app');
  });
});

describe('the stand-in dock that is given a look', () => {
  const dockSettings = () => core.state.settings.dock as unknown as Record<string, unknown>;
  const look = (shelf: string, edgeGap: number, roundness: number, spacing: number, glass: string) => ({ shelf, edgeGap, roundness, spacing, glass });
  const asked = (l: ReturnType<typeof look>) => Object.entries(l).map(([key, value]) => ({ path: `dock.${key}`, value }));
  const written = () => look(...(['shelf', 'edgeGap', 'roundness', 'spacing', 'glass'] as const).map((k) => dockSettings()[k]) as [string, number, number, number, string]);

  it('takes the five numbers of a card in one change, and tells everyone once', async () => {
    const capsule = look('free', 10, 50, 1.5, 'thin');
    const before = events.length;
    await ask('change_settings', { changes: asked(capsule) });
    await settle();
    expect(written()).toEqual(capsule);
    const patches = events.slice(before) as Record<string, unknown>[];
    expect(patches).toHaveLength(1);
    // The same call puts the first card back.
    await ask('change_settings', { changes: asked(look('free', 6, 32, 1, 'same')) });
    expect(written()).toEqual(look('free', 6, 32, 1, 'same'));
  });

  it('takes all five or none: one that is out of range keeps the shelf as it was', async () => {
    const was = written();
    await expect(ask('change_settings', { changes: asked(look('edge', 6, 22, 1, 'no-such-word')) })).rejects.toThrow();
    expect(written()).toEqual(was);
  });

  it('keeps the place of the date tile and of Remove from Dock as a setting, which only the page turns into an item', async () => {
    const items = () => dockSettings().items as Record<string, string>;
    expect(items().today).toBe('off');
    await ask('change_settings', { changes: [{ path: 'dock.items.today', value: 'end' }, { path: 'dock.items.bin', value: 'off' }] });
    expect(items()).toMatchObject({ today: 'end', bin: 'off' });
    await expect(ask('change_settings', { changes: [{ path: 'dock.items.today', value: 'middle' }] })).rejects.toThrow();
    expect(items().today).toBe('end');
    await ask('change_settings', { changes: [{ path: 'dock.items.today', value: 'off' }, { path: 'dock.items.bin', value: 'end' }] });
    expect(items()).toMatchObject({ today: 'off', bin: 'end' });
  });
});
