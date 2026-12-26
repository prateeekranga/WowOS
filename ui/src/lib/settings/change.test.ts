import { beforeEach, describe, expect, it, vi } from 'vitest';
import { askInfoAgain, change, endTrial, keepTrial, learnInfo, reset, session, set, startTrial, undo } from './change.svelte';
import type { AppInfo } from '../types';

/** What the core was asked, in order, and what it answers to each command. */
let asked: { command: string; args: Record<string, unknown> | undefined }[] = [];
let answers: Record<string, () => Promise<unknown>> = {};
/** The handlers that listen for an event, and how many were taken away. */
let handlers: Record<string, (payload: unknown) => void> = {};
let removed = 0;

vi.mock('../bridge', () => ({
  bridge: () => ({
    invoke: (command: string, args?: Record<string, unknown>) => {
      asked.push({ command, args });
      return (answers[command] ?? (() => Promise.resolve()))();
    },
    listen: (event: string, handler: (payload: unknown) => void) => {
      handlers[event] = handler;
      return Promise.resolve(() => void removed++);
    },
  }),
}));

const info = (over: Partial<AppInfo> = {}): AppInfo => ({
  version: '1.0.0',
  safe: false,
  mode: 'full',
  taskbar: 'hidden',
  shortcut: 'on',
  overviewShortcut: 'on',
  appShortcut: 'on',
  winKey: true,
  undo: null,
  ...over,
});

beforeEach(() => {
  asked = [];
  answers = {};
  handlers = {};
  removed = 0;
  session.problem = '';
  session.info = null;
});

describe('writing', () => {
  it('sends one setting by its name and says the core made the change', async () => {
    expect(await set('dock.size', 40)).toBe(true);
    expect(asked).toEqual([{ command: 'set_setting', args: { path: 'dock.size', value: 40 } }]);
    expect(session.problem).toBe('');
  });

  it('sends several at once, all or none, in the order given', async () => {
    const changes = [
      { path: 'dock.size', value: 40 },
      { path: 'dock.magnify', value: false },
    ];
    expect(await change(changes)).toBe(true);
    expect(asked).toEqual([{ command: 'change_settings', args: { changes } }]);
  });

  it('says `style` to the core only when a style asks, so that a run of styles is one step to take back', async () => {
    const changes = [{ path: 'dock.size', value: 44 }];
    expect(await change(changes, 'style')).toBe(true);
    expect(await change(changes)).toBe(true);
    expect(asked).toEqual([
      { command: 'change_settings', args: { changes, undo: 'style' } },
      { command: 'change_settings', args: { changes } },
    ]);
  });

  it('sends the names to reset, and asks to take the last reset back', async () => {
    expect(await reset(['dock.size', 'dock.position'])).toBe(true);
    expect(await undo()).toBe(true);
    expect(asked).toEqual([
      { command: 'reset_settings', args: { paths: ['dock.size', 'dock.position'] } },
      { command: 'undo_settings', args: {} },
    ]);
  });
});

describe('the trial of the taskbar', () => {
  it('sends start, keep and put back each as a command of its own, with no value: the core counts, and the page only answers', async () => {
    expect(await startTrial()).toBe(true);
    expect(await keepTrial()).toBe(true);
    expect(await endTrial()).toBe(true);
    expect(asked).toEqual([
      { command: 'start_taskbar_trial', args: {} },
      { command: 'keep_taskbar_trial', args: {} },
      { command: 'end_taskbar_trial', args: {} },
    ]);
  });

  it('says the codes of a refusal in words, and never rejects', async () => {
    answers['start_taskbar_trial'] = () => Promise.reject('taskbar-trial:starting');
    expect(await startTrial()).toBe(false);
    expect(session.problem).toMatch(/still starting/i);
    answers['keep_taskbar_trial'] = () => Promise.reject(new Error('taskbar-trial:over'));
    expect(await keepTrial()).toBe(false);
    expect(session.problem).toMatch(/20 seconds were over/i);
    answers['start_taskbar_trial'] = () => Promise.reject(new Error('a plain start hides the taskbar by its own switch, without a trial'));
    expect(await startTrial()).toBe(false);
    expect(session.problem).toBe('a plain start hides the taskbar by its own switch, without a trial');
  });
});

describe('Keep', () => {
  it('asks the core what became of the trial when it is refused as too late, and not when it was made', async () => {
    answers['get_info'] = () => Promise.resolve(info({ taskbar: 'hidden', mode: 'beside', trialLeft: 1 }));
    const stop = learnInfo();
    await vi.waitFor(() => expect(session.info?.trialLeft).toBe(1));
    const asks = () => asked.filter((one) => one.command === 'get_info').length;
    expect(await keepTrial()).toBe(true);
    expect(asks(), 'the core says by itself that a kept trial is over').toBe(1);

    answers['keep_taskbar_trial'] = () => Promise.reject(new Error('taskbar-trial:over'));
    answers['get_info'] = () => Promise.resolve(info({ taskbar: 'shown', mode: 'beside', trialLeft: null }));
    expect(await keepTrial()).toBe(false);
    await vi.waitFor(() => expect(session.info?.trialLeft).toBeNull());
    expect(asks()).toBe(2);
    stop();
  });
});

describe('a refusal', () => {
  it('is shown as the problem, and never rejects', async () => {
    answers['set_setting'] = () => Promise.reject(new Error('dock.size: 400 is more than 96'));
    expect(await set('dock.size', 400)).toBe(false);
    expect(session.problem).toBe('dock.size: 400 is more than 96');
  });

  it('says a code in words, for a writing that is not a plain set', async () => {
    answers['change_settings'] = () => Promise.reject('start-at-login:safe');
    expect(await change([{ path: 'general.startAtLogin', value: true }])).toBe(false);
    expect(session.problem).toMatch(/safe mode/i);
    answers['reset_settings'] = () => Promise.reject('start-at-login:registry');
    expect(await reset(['general.startAtLogin'])).toBe(false);
    expect(session.problem).not.toBe('start-at-login:registry');
  });

  it('is cleared by the next writing, whichever it is', async () => {
    answers['set_setting'] = () => Promise.reject(new Error('no'));
    await set('dock.size', 1);
    expect(session.problem).toBe('no');
    answers = {};
    await undo();
    expect(session.problem).toBe('');
  });
});

describe('what the core says about the program', () => {
  it('is asked for at once, asked again whenever the core says it changed, and let go of when the window goes', async () => {
    answers['get_info'] = () => Promise.resolve(info({ saveFailed: false }));
    const stop = learnInfo();
    await vi.waitFor(() => expect(session.info?.saveFailed).toBe(false));
    expect(asked.filter((one) => one.command === 'get_info')).toHaveLength(1);

    answers['get_info'] = () => Promise.resolve(info({ saveFailed: true }));
    handlers['info://changed']?.(null);
    await vi.waitFor(() => expect(session.info?.saveFailed).toBe(true));
    expect(asked.filter((one) => one.command === 'get_info')).toHaveLength(2);

    stop();
    await vi.waitFor(() => expect(removed).toBe(1));
  });

  it('has the moment of each answer with it, from which the seconds of the trial are counted', async () => {
    const clock = vi.spyOn(Date, 'now').mockReturnValue(5_000);
    try {
      answers['get_info'] = () => Promise.resolve(info({ trialLeft: 20 }));
      const stop = learnInfo();
      await vi.waitFor(() => expect(session.info?.trialLeft).toBe(20));
      expect(session.learnedAt).toBe(5_000);
      // The same number again is a new answer: it counts from when it came.
      clock.mockReturnValue(9_000);
      handlers['info://changed']?.(null);
      await vi.waitFor(() => expect(session.learnedAt).toBe(9_000));
      expect(session.info?.trialLeft).toBe(20);
      stop();
    } finally {
      clock.mockRestore();
    }
  });

  it('is asked again by a part that waited for the core in vain, while the window listens, and by no one after it has gone', async () => {
    answers['get_info'] = () => Promise.resolve(info({ trialLeft: 9 }));
    const stop = learnInfo();
    await vi.waitFor(() => expect(session.info?.trialLeft).toBe(9));
    answers['get_info'] = () => Promise.resolve(info({ trialLeft: null }));
    askInfoAgain();
    await vi.waitFor(() => expect(session.info?.trialLeft).toBeNull());
    expect(asked.filter((one) => one.command === 'get_info')).toHaveLength(2);
    stop();
    askInfoAgain();
    expect(asked.filter((one) => one.command === 'get_info')).toHaveLength(2);
  });

  it('keeps what it knew when the core does not answer', async () => {
    session.info = info({ mode: 'beside' });
    answers['get_info'] = () => Promise.reject(new Error('gone'));
    learnInfo();
    await Promise.resolve();
    await Promise.resolve();
    expect(session.info?.mode).toBe('beside');
  });
});
