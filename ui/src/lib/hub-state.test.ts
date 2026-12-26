import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { PATIENCE, SETTLE, Hub } from './hub-state.svelte';
import { QUICK_PAGES } from './hub';
import { shell } from './state.svelte';
import type { HubModule, HubSwitch, ShellState, SystemStatus } from './types';

/** What the core was asked for, in order, and how it answers. */
let asked: ({ command: string } & Record<string, unknown>)[] = [];
let answer: (command: string, args?: Record<string, unknown>) => Promise<void> = () => Promise.resolve();
vi.mock('./bridge', () => ({
  bridge: () => ({
    invoke: (command: string, args?: Record<string, unknown>) => {
      asked.push({ command, ...args });
      return answer(command, args);
    },
  }),
}));

const commands = () => asked.map((one) => one.command);

function status(more: Partial<SystemStatus> = {}): SystemStatus {
  return {
    battery: { present: true, percent: 80, charging: false, saver: false },
    network: { kind: 'wifi', name: 'Home', bars: 3, internet: true },
    wifi: 'on',
    bluetooth: 'off',
    volume: { level: 0.6, muted: false },
    output: null,
    sound: null,
    brightness: 0.7,
    media: null,
    language: '',
    awake: false,
    load: null,
    ...more,
  };
}

const MODULES: HubModule[] = ['connections', 'switches', 'display', 'sound', 'playing', 'battery'];

function setState(more: Partial<SystemStatus> = {}, hub: { modules?: HubModule[]; switches?: HubSwitch[]; today?: 'apart' | 'tab' } = {}): void {
  shell.s = {
    status: status(more),
    appearance: { theme: 'dark' },
    settings: { hub: { look: 'tiles', modules: hub.modules ?? MODULES, switches: hub.switches ?? ['dark', 'awake'], today: hub.today ?? 'apart' } },
  } as unknown as ShellState;
}

const settle = () => vi.advanceTimersByTimeAsync(0);

beforeEach(() => {
  vi.useFakeTimers();
  asked = [];
  answer = () => Promise.resolve();
  setState();
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('a radio that is pressed', () => {
  it('is shown at once as what it was asked for, and ends when the status agrees', async () => {
    const hub = new Hub();
    expect([hub.asked('wifi'), hub.radioOn('wifi')]).toEqual([null, true]);
    const pressing = hub.flip('wifi');
    // Before Windows has answered: Wi-Fi is on, and the place shows that it is being turned off.
    expect([hub.asked('wifi'), hub.radioOn('wifi')]).toEqual([false, false]);
    await pressing;
    expect(asked).toEqual([{ command: 'set_radio', radio: 'wifi', on: false }]);
    expect(hub.asked('wifi')).toBe(false);
    // The status still says on: it goes on being shown as turning off.
    hub.settle();
    expect(hub.asked('wifi')).toBe(false);
    shell.s!.status.wifi = 'off';
    hub.settle();
    expect([hub.asked('wifi'), hub.radioOn('wifi')]).toEqual([null, false]);
  });

  it('ends after four seconds if the status never agrees, and shows what is so', async () => {
    const hub = new Hub();
    await hub.flip('bluetooth');
    expect([hub.asked('bluetooth'), hub.radioOn('bluetooth')]).toEqual([true, true]);
    await vi.advanceTimersByTimeAsync(SETTLE - 1);
    expect(hub.asked('bluetooth')).toBe(true);
    await vi.advanceTimersByTimeAsync(1);
    expect([hub.asked('bluetooth'), hub.radioOn('bluetooth')]).toEqual([null, false]);
    expect(SETTLE).toBe(4000);
  });

  it('is not pressed a second time while the first is under way', async () => {
    const hub = new Hub();
    const first = hub.flip('wifi');
    await hub.flip('wifi');
    await first;
    await hub.flip('wifi');
    expect(asked).toHaveLength(1);
    // The other radio is its own.
    await hub.flip('bluetooth');
    expect(asked).toHaveLength(2);
  });

  it('gives the note of a refusal, with the way to where something can be done, and none for one that is busy', async () => {
    const hub = new Hub();
    answer = () => Promise.reject(new Error('not-allowed'));
    await hub.flip('wifi');
    expect(hub.note).toEqual({ words: 'Windows does not let apps turn Wi-Fi on or off.', action: 'radio-settings' });
    expect(hub.asked('wifi')).toBeNull();
    // The next press begins with a clean place, whatever comes of it.
    answer = () => Promise.resolve();
    await hub.flip('wifi');
    expect(hub.note).toBeNull();
    shell.s!.status.wifi = 'off';
    hub.settle();
    answer = () => Promise.reject(new Error('busy'));
    await hub.flip('wifi');
    expect(hub.note).toBeNull();
    answer = () => Promise.reject(new Error('failed'));
    await hub.flip('bluetooth');
    expect(hub.note).toEqual({ words: 'Bluetooth could not be turned on.', action: 'bluetooth-settings' });
  });

  it('is not asked of the core when a switch on the computer holds it off, and the note says so', async () => {
    setState({ wifi: 'blocked' });
    const hub = new Hub();
    await hub.flip('wifi');
    expect(asked).toEqual([]);
    expect(hub.note?.words).toContain('switched off on the computer itself');
    expect(hub.asked('wifi')).toBeNull();
  });

  it('leaves the connections where they were when the network changes after it', async () => {
    setState({ network: { kind: 'ethernet', name: 'Office', bars: 4, internet: true } });
    const hub = new Hub();
    expect(hub.connections).toEqual(['network', 'wifi', 'bluetooth']);
    await hub.flip('wifi');
    // Without Wi-Fi the cable's network would be the only one, and take the place of the first.
    shell.s!.status.wifi = null;
    shell.s!.status.network = { kind: 'ethernet', name: 'Office', bars: 4, internet: true };
    expect(hub.connections).toEqual(['network', 'wifi', 'bluetooth']);
    expect(new Hub().connections).toEqual(['network', 'bluetooth']);
  });
});

describe('the page about sound', () => {
  const details = { outputs: [], apps: [] };

  it('is read from the moment it is asked for, and turns when its contents come', async () => {
    const hub = new Hub();
    hub.openSound();
    expect(asked).toEqual([{ command: 'watch_sound', on: true }]);
    expect([hub.page, hub.turned]).toEqual(['main', false]);
    // Nothing yet: the page waits.
    hub.arrive();
    expect(hub.page).toBe('main');
    shell.s!.status.sound = details;
    hub.arrive();
    expect([hub.page, hub.turned]).toEqual(['sound', true]);
    // The timer is over with it.
    await vi.advanceTimersByTimeAsync(PATIENCE * 3);
    expect(asked).toHaveLength(1);
  });

  it('turns after 300 ms if the contents do not come', async () => {
    const hub = new Hub();
    hub.openSound();
    await vi.advanceTimersByTimeAsync(PATIENCE - 1);
    expect(hub.page).toBe('main');
    await vi.advanceTimersByTimeAsync(1);
    expect(hub.page).toBe('sound');
    expect(PATIENCE).toBe(300);
  });

  it('is asked for once, however often the way to it is pressed', () => {
    const hub = new Hub();
    hub.openSound();
    hub.openSound();
    expect(asked).toHaveLength(1);
  });

  it('turns back, ends what the core reads for it, and takes the keyboard to what opened it', async () => {
    const hub = new Hub();
    const focus = vi.fn();
    const opener = { focus } as unknown as HTMLElement;
    const off = hub.opens(opener) as () => void;
    hub.openSound();
    await vi.advanceTimersByTimeAsync(PATIENCE);
    expect(hub.page).toBe('sound');
    await hub.back();
    expect(hub.page).toBe('main');
    expect(asked.at(-1)).toEqual({ command: 'watch_sound', on: false });
    expect(focus).toHaveBeenCalledWith({ preventScroll: true });
    // A control that has gone is not given the keyboard.
    off();
    focus.mockClear();
    await hub.back();
    expect(focus).not.toHaveBeenCalled();
  });

  it('is left by Backspace or Alt and the left arrow, and by nothing else', () => {
    const hub = new Hub();
    const key = (init: Partial<KeyboardEvent>) => ({ key: '', altKey: false, preventDefault: vi.fn(), ...init }) as unknown as KeyboardEvent;
    const main = key({ key: 'Backspace' });
    hub.onKey(main);
    expect(main.preventDefault).not.toHaveBeenCalled();
    hub.page = 'sound';
    for (const wrong of [key({ key: 'ArrowLeft' }), key({ key: 'a' }), key({ key: 'Escape' })]) {
      hub.onKey(wrong);
      expect(wrong.preventDefault).not.toHaveBeenCalled();
    }
    const backspace = key({ key: 'Backspace' });
    hub.onKey(backspace);
    expect(backspace.preventDefault).toHaveBeenCalled();
    expect(hub.page).toBe('main');
    hub.page = 'sound';
    hub.onKey(key({ key: 'ArrowLeft', altKey: true }));
    expect(hub.page).toBe('main');
  });

  it('is not turned to after the hub has gone', async () => {
    const hub = new Hub();
    hub.openSound();
    hub.stop();
    await vi.advanceTimersByTimeAsync(PATIENCE * 2);
    expect(hub.page).toBe('main');
  });
});

describe('the day as a tab', () => {
  const withReadings = [...MODULES, 'readings'] as HubModule[];
  const load = () => asked.filter((one) => one.command === 'watch_load').map((one) => one.on);

  it('is the page that the hub begins with when it was asked for, and the controls are when nothing was said', () => {
    setState({}, { today: 'tab' });
    expect(new Hub({ token: 7 }).page).toBe('main');
    expect(new Hub().page).toBe('main');
    const hub = new Hub({ token: 7, page: 'today' });
    // The page that was asked for comes with the panel: nothing slides in, and whoever asked for it knows which it is.
    expect([hub.page, hub.turned, asked]).toEqual(['today', false, []]);
  });

  it('is a page only while the person has it as a tab: without the tabs nothing would lead back from it', () => {
    const hub = new Hub({ token: 7, page: 'today' });
    expect([hub.tabbed, hub.page]).toEqual([false, 'main']);
    setState({}, { today: 'tab' });
    expect([hub.tabbed, hub.page]).toEqual([true, 'today']);
    // It gets its own panel again while the hub is open: the controls are there at once.
    setState({}, { today: 'apart' });
    expect([hub.tabbed, hub.page]).toEqual([false, 'main']);
  });

  it('turns by its tab, and the core is told which page shows, with the number of the panel and once for each turn', () => {
    setState({}, { today: 'tab' });
    const hub = new Hub({ token: 7 });
    hub.show('main');
    expect([hub.turned, asked]).toEqual([false, []]);
    hub.show('today');
    hub.show('today');
    expect([hub.page, hub.turned]).toEqual(['today', true]);
    hub.show('main');
    expect(hub.page).toBe('main');
    expect(asked).toEqual([
      { command: 'panel_page', token: 7, page: 'today' },
      { command: 'panel_page', token: 7, page: 'main' },
    ]);
  });

  it('has the load read only while the controls are on the screen', () => {
    setState({}, { modules: withReadings, today: 'tab' });
    const hub = new Hub({ token: 7 });
    for (const turn of [() => undefined, () => hub.show('today'), () => undefined, () => hub.show('main')]) {
      turn();
      hub.syncLoad();
    }
    expect(load()).toEqual([true, false, true]);
    // A hub that begins with the day does not ask for it at all.
    asked = [];
    new Hub({ token: 8, page: 'today' }).syncLoad();
    expect(asked).toEqual([]);
  });

  it('ends what is read for the page about sound when a tab is chosen while that page is on its way, and it does not come any more', async () => {
    setState({}, { today: 'tab' });
    for (const to of ['today', 'main'] as const) {
      asked = [];
      shell.s!.status.sound = null;
      const hub = new Hub({ token: 7 });
      hub.openSound();
      hub.show(to);
      expect(asked).toEqual([
        { command: 'watch_sound', on: true },
        { command: 'watch_sound', on: false },
        { command: 'panel_page', token: 7, page: to },
      ]);
      // Neither its contents nor the end of the wait turn the page.
      shell.s!.status.sound = { outputs: [], apps: [] };
      hub.arrive();
      await vi.advanceTimersByTimeAsync(PATIENCE * 2);
      expect(hub.page).toBe(to);
    }
  });

  it('goes on in the same hub when the core gives its panel another number, on the page that is asked for then', () => {
    setState({}, { modules: withReadings, today: 'tab' });
    const hub = new Hub({ token: 7 });
    hub.syncLoad();
    asked = [];
    // The panel that it is in already.
    hub.goOn({ token: 7, page: 'today' });
    expect([hub.page, asked]).toEqual(['main', []]);
    hub.goOn({ token: 8, page: 'today' });
    expect([hub.page, hub.turned]).toEqual(['today', true]);
    // The core ended the readings with the panel before, and whoever opened this one knows which page it asked for.
    expect(asked).toEqual([]);
    hub.goOn({ token: 9 });
    expect(hub.page).toBe('main');
    expect(asked).toEqual([{ command: 'watch_load', on: true }]);
    // It speaks for the new number from then on.
    hub.show('today');
    expect(asked.at(-1)).toEqual({ command: 'panel_page', token: 9, page: 'today' });
  });

  it('has the load read again for another number also when the page stays the same: the core stopped with the panel before', () => {
    setState({}, { modules: withReadings, today: 'tab' });
    const hub = new Hub({ token: 7 });
    hub.syncLoad();
    hub.goOn({ token: 8 });
    expect([hub.page, hub.turned]).toEqual(['main', false]);
    expect(load()).toEqual([true, true]);
    // The effect that follows the state has nothing left to ask.
    hub.syncLoad();
    expect(load()).toHaveLength(2);
  });

  it('is shown from the page about sound too, when the clock is pressed there, and ends nothing that the core has ended', async () => {
    setState({}, { today: 'tab' });
    const hub = new Hub({ token: 7 });
    hub.openSound();
    await vi.advanceTimersByTimeAsync(PATIENCE);
    expect(hub.page).toBe('sound');
    asked = [];
    hub.goOn({ token: 8, page: 'today' });
    expect(hub.page).toBe('today');
    expect(asked).toEqual([]);
    // And a page about sound that was on its way does not come after it.
    const other = new Hub({ token: 7 });
    other.openSound();
    other.goOn({ token: 8, page: 'today' });
    await vi.advanceTimersByTimeAsync(PATIENCE * 2);
    expect(other.page).toBe('today');
  });

  it('is not left by the keys that lead back from the page about sound: the tabs have keys of their own', () => {
    setState({}, { today: 'tab' });
    const hub = new Hub({ token: 7, page: 'today' });
    const back = { key: 'Backspace', altKey: false, preventDefault: vi.fn() } as unknown as KeyboardEvent;
    hub.onKey(back);
    expect(back.preventDefault).not.toHaveBeenCalled();
    expect(hub.page).toBe('today');
  });
});

describe('the readings', () => {
  const withReadings = [...MODULES, 'readings'] as HubModule[];

  it('are read only while the page of controls shows them, and once for each change', () => {
    setState({}, { modules: MODULES });
    const hub = new Hub();
    hub.syncLoad();
    expect(asked).toEqual([]);
    setState({}, { modules: withReadings });
    hub.syncLoad();
    hub.syncLoad();
    expect(asked).toEqual([{ command: 'watch_load', on: true }]);
    // The page of sound has none, and the controls have them again when they are back.
    hub.page = 'sound';
    hub.syncLoad();
    hub.syncLoad();
    expect(asked.slice(1)).toEqual([{ command: 'watch_load', on: false }]);
    hub.page = 'main';
    hub.syncLoad();
    expect(asked.slice(2)).toEqual([{ command: 'watch_load', on: true }]);
    // Taken out of the list while the hub is open.
    setState({}, { modules: MODULES });
    hub.syncLoad();
    expect(asked.slice(3)).toEqual([{ command: 'watch_load', on: false }]);
    expect(asked).toHaveLength(4);
  });

  it('are not wanted when the computer has nothing for the module that holds them', () => {
    // Processor and memory are never lacking; a hub without a battery still reads them.
    setState({ battery: { present: false, percent: 0, charging: false, saver: false } }, { modules: ['readings'] });
    const hub = new Hub();
    expect(hub.wantsLoad).toBe(true);
  });

  it('come with the core\u2019s figures, as dashes before there are any', () => {
    const hub = new Hub();
    expect(hub.readings.map((one) => one.text)).toEqual(['\u2013', '\u2013']);
    shell.s!.status.load = { processor: 12, memory: 46, used: 7.4, total: 16 };
    expect(hub.readings.map((one) => one.text)).toEqual(['12%', '46%']);
  });
});

describe('the quick switches', () => {
  it('turn Dark Mode with the action the core has, and Keep Awake with its own command', async () => {
    const hub = new Hub();
    await hub.press('dark');
    await hub.press('awake');
    expect(asked).toEqual([
      { command: 'run_action', id: 'toggle-theme' },
      { command: 'keep_awake', on: true },
    ]);
    shell.s!.status.awake = true;
    await hub.press('awake');
    expect(asked.at(-1)).toEqual({ command: 'keep_awake', on: false });
  });

  it('close the hub before Lock and Show Desktop act, so that it is gone first', async () => {
    const hub = new Hub();
    await hub.press('lock');
    await hub.press('desktop');
    expect(asked).toEqual([
      { command: 'close_panel' },
      { command: 'run_action', id: 'lock' },
      { command: 'close_panel' },
      { command: 'run_action', id: 'show-desktop' },
    ]);
  });

  it('act all the same when the hub could not be closed', async () => {
    const hub = new Hub();
    vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    answer = (command) => (command === 'close_panel' ? Promise.reject(new Error('no')) : Promise.resolve());
    await hub.press('lock');
    // The failure is a line in the log and not an error; the action goes on, as the core does what it is asked.
    expect(commands()).toEqual(['close_panel', 'run_action']);
  });

  it('open the page of Windows Settings for Night Light, Do Not Disturb and Mobile Hotspot, and do nothing else', async () => {
    const hub = new Hub();
    for (const id of ['nightLight', 'quiet', 'hotspot'] as const) await hub.press(id);
    expect(asked).toEqual([
      { command: 'open_uri', uri: 'ms-settings:nightlight' },
      { command: 'open_uri', uri: 'ms-settings:notifications' },
      { command: 'open_uri', uri: 'ms-settings:network-mobilehotspot' },
    ]);
  });

  it('open the page that goes with any of them, and with the places that are no quick switch', async () => {
    const hub = new Hub();
    for (const id of Object.keys(QUICK_PAGES) as HubSwitch[]) await hub.openPage(id);
    expect(asked.map((one) => one.uri)).toEqual(Object.values(QUICK_PAGES));
    asked = [];
    for (const id of ['network', 'wifi', 'bluetooth', 'battery', 'readings'] as const) await hub.openPage(id);
    expect(asked.map((one) => one.id)).toEqual(['network-settings', 'wifi-settings', 'bluetooth-settings', 'battery-settings', 'task-manager']);
    expect(commands().every((command) => command === 'run_action')).toBe(true);
  });

  it('are the person\u2019s, in the person\u2019s order, with what is on', () => {
    setState({ awake: true }, { switches: ['awake', 'lock', 'dark'] });
    const hub = new Hub();
    expect(hub.quick.map((one) => [one.id, one.on])).toEqual([
      ['awake', true],
      ['lock', false],
      ['dark', true],
    ]);
    shell.s!.appearance.theme = 'light';
    expect(hub.dark).toBe(false);
    expect(hub.quick.find((one) => one.id === 'dark')?.on).toBe(false);
  });
});

describe('the levels, what plays and the notes', () => {
  it('are asked of the core as the controls give them', async () => {
    const hub = new Hub();
    hub.setBrightness(0.4);
    hub.setVolume(0.25);
    hub.toggleMute();
    hub.media('previous');
    hub.media('toggle');
    hub.media('next');
    await settle();
    expect(asked).toEqual([
      { command: 'set_brightness', level: 0.4 },
      { command: 'set_volume', level: 0.25 },
      { command: 'toggle_mute' },
      { command: 'media_control', action: 'previous' },
      { command: 'media_control', action: 'toggle' },
      { command: 'media_control', action: 'next' },
    ]);
  });

  it('give a command that fails as a line in the log, and not as an error that nobody sees', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    answer = () => Promise.reject(new Error('refused'));
    const hub = new Hub();
    hub.setVolume(0.5);
    await expect(hub.act('lock')).resolves.toBeUndefined();
    await settle();
    expect(warn).toHaveBeenCalledTimes(2);
  });

  it('say what is shown from what the person chose and what the computer says, as they change', () => {
    const hub = new Hub();
    expect(hub.blocks.map((block) => block.parts)).toEqual([['connections', 'switches'], ['display', 'sound'], ['playing'], ['battery']]);
    shell.s!.status.brightness = null;
    shell.s!.settings.hub.modules = ['sound', 'switches'];
    expect(hub.blocks.map((block) => block.parts)).toEqual([['sound'], ['switches']]);
    shell.s!.settings.hub.switches = [];
    expect(hub.blocks.map((block) => block.parts)).toEqual([['sound']]);
    shell.s!.settings.hub.modules = [];
    expect(hub.blocks).toEqual([]);
  });
});
