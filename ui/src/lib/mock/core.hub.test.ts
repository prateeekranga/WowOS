// What the Control Hub changes: the stand-in core switches its radios, keeps awake, and has outputs and apps with sound as the real
// core does (`src-tauri/src/commands.rs`, `crates/wowos-shell/src/{radios,sound}.rs`), so that the hub can be tried in a browser.

import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { PanelClosed, PanelPage, PanelShow, ShellState, SystemStatus } from '../types';
import { startMockCore } from './core';
import { CONNECT_MS, LOAD_MS, SWITCH_MS, mockLoad, startOfRadios } from './hub';

let client: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();
let status: SystemStatus;
/** What the pages were told, in order. */
let told: { to: string; event: string; payload: unknown }[] = [];

beforeAll(async () => {
  startMockCore();
  client = new BroadcastChannel(MOCK_CHANNEL);
  client.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'result') waiting.get(m.id)?.(m);
    else if (m.t === 'event') {
      told.push({ to: m.to, event: m.event, payload: m.payload });
      if (m.event === 'shell://state') status = (m.payload as Partial<ShellState>).status ?? status;
    }
  };
  status = (await ask<ShellState>('get_state')).status;
});

beforeEach(() => ask('close_panel'));
afterEach(() => vi.unstubAllGlobals());
afterAll(() => client.close());

function ask<T = unknown>(command: string, args: Record<string, unknown> = {}, from = 'panel'): Promise<T> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value as T) : reject(new Error(String(m.value)))));
    client.postMessage({ t: 'invoke', id, from, command, args } as MockMessage);
  });
}

const anchor = { rect: { x: 900, y: 0, width: 30, height: 28 }, side: 'below', align: 'end' };
const openHub = (page?: 'today') => ask<number>('open_panel', { request: page ? { kind: 'hub', page } : { kind: 'hub' }, anchor }, 'bar');
const heard = <T>(to: string, event: string) => told.filter((e) => e.to === to && e.event === event).map((e) => e.payload as T);
const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));

describe('the radios', () => {
  it('take a moment, and Wi-Fi another one to find its network', async () => {
    expect([status.wifi, status.bluetooth, status.network.name]).toEqual(['on', 'off', 'Home']);
    const began = Date.now();
    const off = ask('set_radio', { radio: 'wifi', on: false });
    // The other one can be switched at the same time, and this one not twice.
    const blue = ask('set_radio', { radio: 'bluetooth', on: true });
    await expect(ask('set_radio', { radio: 'wifi', on: true })).rejects.toThrow('busy');
    expect(status.wifi).toBe('on');
    await Promise.all([off, blue]);
    expect(Date.now() - began).toBeGreaterThanOrEqual(SWITCH_MS - 20);
    expect([status.wifi, status.bluetooth, status.network.kind]).toEqual(['off', 'on', 'none']);
    await ask('set_radio', { radio: 'wifi', on: true });
    expect([status.wifi, status.network.kind]).toEqual(['on', 'none']);
    await sleep(CONNECT_MS + 100);
    expect(status.network).toMatchObject({ kind: 'wifi', name: 'Home' });
    await ask('set_radio', { radio: 'bluetooth', on: false });
  }, 10_000);

  it('are refused as Windows refuses them, when the address of the page says so', async () => {
    await expect(ask('set_radio', { radio: 'fm', on: true })).rejects.toThrow('failed');
    vi.stubGlobal('location', { search: '?radios=refused' });
    await expect(ask('set_radio', { radio: 'wifi', on: false })).rejects.toThrow('not-allowed');
    vi.stubGlobal('location', { search: '?radios=failed' });
    await expect(ask('set_radio', { radio: 'wifi', on: false })).rejects.toThrow('failed');
    expect(status.wifi).toBe('on');
  });

  it('can be other ones at the start', () => {
    expect(startOfRadios('none')).toMatchObject({ wifi: null, bluetooth: null, network: { kind: 'ethernet' } });
    expect(startOfRadios('held')).toMatchObject({ wifi: 'blocked', bluetooth: 'blocked', network: { kind: 'none' } });
    vi.stubGlobal('location', { search: '?radios=cable' });
    expect(startOfRadios()).toMatchObject({ wifi: 'on', network: { kind: 'ethernet' } });
    vi.stubGlobal('location', { search: '?radios=nonsense' });
    expect(startOfRadios()).toMatchObject({ wifi: 'on', bluetooth: 'off', network: { kind: 'wifi' } });
  });
});

describe('Keep Awake', () => {
  it('is on until it is switched off', async () => {
    expect(status.awake).toBe(false);
    await ask('keep_awake', { on: true });
    expect(status.awake).toBe(true);
    await ask('keep_awake', { on: false });
    expect(status.awake).toBe(false);
  });
});

describe('the outputs and the apps that have sound', () => {
  it('are read only while the hub is open and shows them', async () => {
    await ask('watch_sound', { on: true });
    expect(status.sound).toBeNull();
    // Another panel is not the hub.
    await ask('open_panel', { request: { kind: 'today' }, anchor }, 'bar');
    await ask('watch_sound', { on: true });
    expect(status.sound).toBeNull();
    await openHub();
    await ask('watch_sound', { on: true });
    expect(status.sound?.outputs).toHaveLength(3);
    expect(status.sound?.apps.map((app) => app.id)).toEqual(['browser', 'chat', 'music', 'windows']);
    await ask('watch_sound', { on: false });
    expect(status.sound).toBeNull();
    // It ends with the hub, whatever its page does.
    await ask('watch_sound', { on: true });
    await ask('close_panel');
    expect(status.sound).toBeNull();
  });

  it('change as they are asked to', async () => {
    await openHub();
    await ask('watch_sound', { on: true });
    await ask('choose_output', { id: 'out-2' });
    expect(status.output).toMatchObject({ id: 'out-2', name: 'Headphones' });
    expect(status.sound?.outputs.filter((output) => output.current).map((output) => output.id)).toEqual(['out-2']);
    await ask('choose_output', { id: 'out-9' });
    expect(status.output?.id).toBe('out-2');

    const app = (id: string) => status.sound!.apps.find((one) => one.id === id)!;
    await ask('set_app_volume', { id: 'music', level: 0.25 });
    expect(app('music')).toMatchObject({ level: 0.25, muted: false });
    await ask('mute_app', { id: 'music', muted: true });
    expect(app('music')).toMatchObject({ level: 0.25, muted: true });
    // Off zero is a request to hear something.
    await ask('set_app_volume', { id: 'music', level: 0.5 });
    expect(app('music')).toMatchObject({ level: 0.5, muted: false });
    await ask('set_app_volume', { id: 'nobody', level: 0.5 });
    expect(status.sound?.apps).toHaveLength(4);
  });
});

describe('the two pages of a hub that has the day as a tab', () => {
  it('are told to whoever opened it, for the panel that is open and for no other', async () => {
    const token = await openHub();
    told = [];
    await ask('panel_page', { token, page: 'today' });
    await ask('panel_page', { token: token - 1, page: 'main' });
    await ask('panel_page', { token, page: 'main' });
    expect(told.filter((e) => e.event === 'panel://page').map((e) => e.to)).toEqual(['bar', 'bar']);
    expect(heard<PanelPage>('bar', 'panel://page')).toEqual([
      { token, page: 'today' },
      { token, page: 'main' },
    ]);
    // The page about sound belongs to the controls: whoever opened the hub has no other button to light for it.
    await expect(ask('panel_page', { token, page: 'sound' })).rejects.toThrow('no page');
    await ask('close_panel');
    told = [];
    await ask('panel_page', { token, page: 'today' });
    expect(told.filter((e) => e.event === 'panel://page')).toEqual([]);
  });

  it('come into the window that is up when the other button is pressed: the first is said to be closed, and nothing is hidden', async () => {
    const first = await openHub();
    await ask('watch_sound', { on: true });
    expect(status.sound).not.toBeNull();
    told = [];
    const second = await openHub('today');
    expect(heard<PanelClosed>('bar', 'panel://closed')).toEqual([{ token: first, value: null }]);
    expect(heard('panel', 'panel://hide')).toEqual([]);
    expect(heard<PanelShow>('panel', 'panel://show')).toMatchObject([{ token: second, request: { kind: 'hub', page: 'today' } }]);
    // What was read for the one before has ended with it.
    expect(status.sound).toBeNull();
    await ask('close_panel');
    expect(heard('panel', 'panel://hide')).toHaveLength(1);
  });
});

describe('the load of the computer', () => {
  it('is read only while the hub is open and shows it, at once and then every tick', async () => {
    await ask('watch_load', { on: true });
    expect(status.load).toBeNull();
    // Another panel is not the hub.
    await ask('open_panel', { request: { kind: 'today' }, anchor }, 'bar');
    await ask('watch_load', { on: true });
    expect(status.load).toBeNull();
    await openHub();
    await ask('watch_load', { on: true });
    // The first reading has no processor, which needs two readings to be told.
    expect(status.load).toEqual(mockLoad(0));
    expect(status.load?.processor).toBeNull();
    await sleep(LOAD_MS + 150);
    expect(status.load).toEqual(mockLoad(1));
    expect(status.load?.processor).not.toBeNull();
    await ask('watch_load', { on: false });
    expect(status.load).toBeNull();
    await sleep(LOAD_MS + 150);
    expect(status.load).toBeNull();
  }, 10_000);

  it('ends with the hub, whatever its page does, and starts again from the first reading', async () => {
    await openHub();
    await ask('watch_load', { on: true });
    await sleep(LOAD_MS + 150);
    expect(status.load).toEqual(mockLoad(1));
    await ask('close_panel');
    expect(status.load).toBeNull();
    await sleep(LOAD_MS + 150);
    expect(status.load).toBeNull();
    await openHub();
    await ask('watch_load', { on: true });
    expect(status.load).toEqual(mockLoad(0));
  }, 10_000);

  it('is made of numbers that the hub can show: whole percents, and gigabytes with one decimal', () => {
    for (let reading = 0; reading < 200; reading += 1) {
      const { processor, memory, used, total } = mockLoad(reading);
      for (const percent of processor === null ? [memory] : [processor, memory]) {
        expect(Number.isInteger(percent)).toBe(true);
        expect(percent).toBeGreaterThanOrEqual(0);
        expect(percent).toBeLessThanOrEqual(100);
      }
      expect(Math.round(used * 10) / 10).toBe(used);
      expect(used).toBeLessThanOrEqual(total);
    }
    expect(mockLoad(0).processor).toBeNull();
    expect(mockLoad(1).processor).not.toBeNull();
  });

  it('is never read when the stand-in is told it cannot be, as when Windows will not say', async () => {
    vi.stubGlobal('location', { search: '?load=none' });
    await openHub();
    await ask('watch_load', { on: true });
    await sleep(LOAD_MS + 150);
    expect(status.load).toBeNull();
    vi.stubGlobal('location', { search: '?load=nonsense' });
    await ask('watch_load', { on: true });
    expect(status.load).toEqual(mockLoad(0));
    await ask('close_panel');
  }, 10_000);
});

describe('what the person chose for the hub', () => {
  const hubSettings = async () => (await ask<ShellState>('get_state')).settings.hub;

  it('starts as the table says: Tiles, the usual modules and the two switches', async () => {
    expect(await hubSettings()).toEqual({
      look: 'tiles',
      modules: ['connections', 'switches', 'display', 'sound', 'playing', 'battery'],
      switches: ['dark', 'awake'],
      today: 'apart',
    });
  });

  it('is cleaned as the core cleans a list: known words, each once, in the order given, and nothing is allowed', async () => {
    await ask('change_settings', { changes: [{ path: 'hub.modules', value: ['sound', 'weather', 'sound', 'readings', 'display'] }] });
    expect((await hubSettings()).modules).toEqual(['sound', 'readings', 'display']);
    await ask('change_settings', { changes: [{ path: 'hub.switches', value: ['lock', 'nothing', 'dark', 'lock'] }] });
    expect((await hubSettings()).switches).toEqual(['lock', 'dark']);
    await ask('change_settings', { changes: [{ path: 'hub.modules', value: [] }, { path: 'hub.switches', value: [] }] });
    expect(await hubSettings()).toMatchObject({ modules: [], switches: [] });
  });

  it('takes a look that the table has, and refuses one that it has not', async () => {
    for (const look of ['list', 'board', 'rings', 'tiles']) {
      await ask('change_settings', { changes: [{ path: 'hub.look', value: look }] });
      expect((await hubSettings()).look).toBe(look);
    }
    await expect(ask('change_settings', { changes: [{ path: 'hub.look', value: 'deck' }] })).rejects.toThrow();
    expect((await hubSettings()).look).toBe('tiles');
  });

  it('gives back the usual when the hub\u2019s page is reset', async () => {
    await ask('change_settings', { changes: [{ path: 'hub.look', value: 'rings' }, { path: 'hub.modules', value: ['sound'] }] });
    await ask('reset_settings', { paths: ['hub.look', 'hub.modules', 'hub.switches'] });
    expect(await hubSettings()).toEqual({
      look: 'tiles',
      modules: ['connections', 'switches', 'display', 'sound', 'playing', 'battery'],
      switches: ['dark', 'awake'],
      today: 'apart',
    });
  });
});

