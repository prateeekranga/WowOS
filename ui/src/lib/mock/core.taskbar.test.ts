// The taskbar row in the stand-in core: the trial of a start with `--beside` as a page sees it through the commands (`start_taskbar_trial`,
// `keep_taskbar_trial`, `end_taskbar_trial`) and `get_info`, and what is refused. The play itself (the clock, each refusal) is tried in
// `taskbar.test.ts`; this keeps the commands honest: who may ask, what a page may write, what the other pages are told.

import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import type { AppInfo, StatePatch } from '../types';
import { startMockCore, type MockCore } from './core';
import { IN_PLACE_REFUSED } from './settings';
import { TRIAL_MS, TRIAL_OVER } from './taskbar';

let core: MockCore;
let client: BroadcastChannel;
let nextId = 1;
const waiting = new Map<number, (m: Extract<MockMessage, { t: 'result' }>) => void>();
const events: { event: string; payload: unknown }[] = [];

beforeAll(() => {
  core = startMockCore();
  client = new BroadcastChannel(MOCK_CHANNEL);
  client.onmessage = (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'result') waiting.get(m.id)?.(m);
    else if (m.t === 'event') events.push({ event: m.event, payload: m.payload });
  };
});
afterAll(() => client.close());

/** The stand-in plays on the clock of the test, except the one that carries its messages. */
beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] });
  events.length = 0;
});
afterEach(async () => {
  // Whatever a test left running must not reach the next one.
  vi.stubGlobal('location', { search: '?mode=beside' });
  await ask('end_taskbar_trial').catch(() => undefined);
  if (core.state.settings.general.inPlace) await ask('set_setting', { path: 'general.inPlace', value: false });
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function ask(command: string, args: Record<string, unknown> = {}, from = 'settings'): Promise<unknown> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    waiting.set(id, (m) => (m.ok ? resolve(m.value) : reject(new Error(String(m.value)))));
    client.postMessage({ t: 'invoke', id, from, command, args } as MockMessage);
  });
}
const info = () => ask('get_info') as Promise<AppInfo>;
const refused = async (command: string, args: Record<string, unknown> = {}, from = 'settings') => {
  try {
    await ask(command, args, from);
  } catch (error) {
    return (error as Error).message;
  }
  throw new Error(`${command} was not refused`);
};
/** Lets the messages that are on their way arrive. */
const settle = () => new Promise<void>((done) => setImmediate(done));
const told = () => events.filter((e) => e.event === 'info://changed').length;
const beside = () => vi.stubGlobal('location', { search: '?mode=beside' });

describe('get_info', () => {
  it('says the start the address names, `full` when it names none, and no trial', async () => {
    vi.stubGlobal('location', { search: '' });
    expect(await info()).toMatchObject({ mode: 'full', safe: false, taskbar: 'hidden', trialLeft: null });
    vi.stubGlobal('location', { search: '?mode=safe' });
    expect(await info()).toMatchObject({ mode: 'safe', safe: true, taskbar: 'shown', trialLeft: null, winKey: false });
    beside();
    expect(await info()).toMatchObject({ mode: 'beside', safe: false, taskbar: 'shown', trialLeft: null, winKey: false });
  });
});

describe('the trial', () => {
  beforeEach(beside);

  it('hides the taskbar for the seconds of the trial, tells every page once, and the Windows key opens Search meanwhile', async () => {
    await ask('start_taskbar_trial');
    await settle();
    expect(await info()).toMatchObject({ taskbar: 'hidden', trialLeft: 20, winKey: true });
    expect(told()).toBe(1);
    vi.advanceTimersByTime(7_300);
    expect((await info()).trialLeft).toBe(13);
  });

  it('puts the taskbar back by itself when the time is up, and Keep is then too late', async () => {
    await ask('start_taskbar_trial');
    vi.advanceTimersByTime(TRIAL_MS);
    await settle();
    expect(await info()).toMatchObject({ taskbar: 'shown', trialLeft: null, winKey: false });
    expect(await refused('keep_taskbar_trial')).toBe(TRIAL_OVER);
    expect(core.state.settings.general.inPlace).toBe(false);
  });

  it('is put back by Put It Back, which with nothing to put back is nothing', async () => {
    await ask('end_taskbar_trial');
    await settle();
    expect(told()).toBe(0);
    await ask('start_taskbar_trial');
    await ask('end_taskbar_trial');
    await settle();
    expect(await info()).toMatchObject({ taskbar: 'shown', trialLeft: null });
    expect(core.state.settings.general.inPlace).toBe(false);
  });

  it('is kept by Keep, which writes the setting and tells the pages of it with the settings', async () => {
    await ask('start_taskbar_trial');
    await ask('keep_taskbar_trial');
    await settle();
    expect(core.state.settings.general.inPlace).toBe(true);
    expect(await info()).toMatchObject({ taskbar: 'hidden', trialLeft: null });
    expect(events.some((e) => e.event === 'shell://state' && (e.payload as StatePatch).settings?.general.inPlace === true)).toBe(true);
    vi.advanceTimersByTime(TRIAL_MS * 3);
    expect((await info()).taskbar).toBe('hidden');
    // Switched off, the taskbar is back at once and nothing is asked.
    await ask('set_setting', { path: 'general.inPlace', value: false });
    expect(await info()).toMatchObject({ taskbar: 'shown', trialLeft: null });
  });

  it('is refused by a core that does not run the desk yet, with the code that the page words, and by the start that has no trial', async () => {
    vi.stubGlobal('location', { search: '?mode=beside&refuse=starting' });
    expect(await refused('start_taskbar_trial')).toBe('taskbar-trial:starting');
    vi.stubGlobal('location', { search: '?mode=full' });
    expect(await refused('start_taskbar_trial')).toBe('a plain start hides the taskbar by its own switch, without a trial');
    vi.stubGlobal('location', { search: '?mode=safe' });
    expect(await refused('start_taskbar_trial')).toBe('the taskbar is left alone in safe mode');
    expect(told()).toBe(0);
  });

  it('is turned down by Windows or the core with the reason in get_info, the switch off again, and nothing written', async () => {
    vi.stubGlobal('location', { search: '?mode=beside&refuse=not-at-bottom' });
    await ask('start_taskbar_trial');
    await settle();
    expect(await info()).toMatchObject({ taskbar: 'not-at-bottom', trialLeft: null, winKey: false });
    expect(told()).toBe(1);
    expect(core.state.settings.general.inPlace).toBe(false);
  });

  it('is for the Settings window only: the other pages have no words for what comes of it', async () => {
    for (const command of ['start_taskbar_trial', 'keep_taskbar_trial', 'end_taskbar_trial']) {
      for (const from of ['bar', 'dock', 'search', 'panel']) expect(await refused(command, {}, from), `${command} from ${from}`).toBe('settings only');
    }
    expect((await info()).trialLeft).toBeNull();
  });
});

describe('the way to the taskbar and away from it in the logo menu', () => {
  const act = (id: string) => ask('run_action', { id }, 'bar');
  const plain = () => vi.stubGlobal('location', { search: '' });

  it('shows it for now, writes nothing down, and hides it again; the pages hear of each', async () => {
    plain();
    expect(await info()).toMatchObject({ mode: 'full', taskbar: 'hidden', winKey: true });
    await act('show-taskbar');
    expect(core.state.settings.general.hideTaskbar, 'the next start is in its place again').toBe(true);
    expect(await info()).toMatchObject({ taskbar: 'for-now', winKey: false });
    await settle();
    const shown = told();
    expect(shown).toBeGreaterThan(0);
    await act('hide-taskbar');
    expect(await info()).toMatchObject({ taskbar: 'hidden', winKey: true });
    await settle();
    expect(told()).toBeGreaterThan(shown);
  });

  it('gives way to the switch in Settings, whichever way that is turned, and hides for good what was switched off there', async () => {
    plain();
    await act('show-taskbar');
    await ask('set_setting', { path: 'general.hideTaskbar', value: false });
    expect(await info()).toMatchObject({ taskbar: 'shown' });
    await ask('set_setting', { path: 'general.hideTaskbar', value: true });
    expect(await info(), 'nothing is left of the look for now').toMatchObject({ taskbar: 'hidden' });
    await ask('set_setting', { path: 'general.hideTaskbar', value: false });
    await act('hide-taskbar');
    expect(core.state.settings.general.hideTaskbar).toBe(true);
    expect(await info()).toMatchObject({ taskbar: 'hidden' });
  });

  it('beside the taskbar ends a trial, shows for now one that is kept away, and hides none without the question', async () => {
    beside();
    await ask('start_taskbar_trial');
    expect(await info()).toMatchObject({ mode: 'beside', taskbar: 'hidden' });
    await act('show-taskbar');
    expect(await info()).toMatchObject({ taskbar: 'shown', trialLeft: null });
    expect(await refused('run_action', { id: 'hide-taskbar' }, 'bar')).toContain('by a trial');
    await ask('start_taskbar_trial');
    await ask('keep_taskbar_trial');
    await act('show-taskbar');
    expect(core.state.settings.general).toMatchObject({ inPlace: true });
    expect(await info()).toMatchObject({ taskbar: 'for-now' });
    await act('hide-taskbar');
    expect(await info()).toMatchObject({ taskbar: 'hidden' });
  });
});

describe('what a page may write', () => {
  beforeEach(beside);

  it('is no yes for general.inPlace, by one change or by a batch, with the sentence of the core; a no is always taken', async () => {
    expect(await refused('set_setting', { path: 'general.inPlace', value: true })).toBe(IN_PLACE_REFUSED);
    expect(await refused('change_settings', { changes: [{ path: 'dock.size', value: 60 }, { path: 'general.inPlace', value: true }] })).toBe(IN_PLACE_REFUSED);
    expect(core.state.settings.general.inPlace, 'a batch is all or none').toBe(false);
    expect(core.state.settings.dock.size).not.toBe(60);
    await ask('set_setting', { path: 'general.inPlace', value: false });
    await ask('change_settings', { changes: [{ path: 'general.inPlace', value: false }] });
  });
});
