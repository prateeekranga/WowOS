import { describe, expect, it, vi } from 'vitest';
import type { Bridge } from './bridge';
import { forceQuit, forceQuitWords } from './force-quit';
import { en } from './strings/en';

/** Only `invoke` is used, and the real one is generic, so a fake needs this much help to be accepted. */
const bridgeWith = (invoke: (command: string, args?: Record<string, unknown>) => Promise<unknown>) =>
  ({ invoke }) as unknown as Pick<Bridge, 'invoke'>;

describe('forceQuitWords', () => {
  it('names the app in the question', () => {
    const words = forceQuitWords('Notes');
    expect(words.title).toBe('Force Quit');
    expect(words.question).toBe('Force Notes to quit? Anything you have not saved in it will be lost.');
  });

  it('leaves {others} for the core to fill', () => {
    expect(forceQuitWords('Notes').shared).toBe('This also ends: {others}.');
    expect(en['forceQuit.shared']).toContain('{others}');
  });

  it('passes an app name through as it is, even one that looks like a placeholder', () => {
    expect(forceQuitWords('{others}').question).toContain('Force {others} to quit?');
  });
});

describe('forceQuit', () => {
  it('sends quit_app with force and the words', async () => {
    const invoke = vi.fn(async () => undefined);
    await forceQuit(bridgeWith(invoke), 'notes', 'Notes');
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith('quit_app', {
      id: 'notes',
      force: true,
      words: {
        title: 'Force Quit',
        question: 'Force Notes to quit? Anything you have not saved in it will be lost.',
        shared: 'This also ends: {others}.',
      },
    });
  });

  it('passes on a refusal from the core', async () => {
    const invoke = vi.fn(async () => {
      throw new Error('Force Quit needs its question');
    });
    await expect(forceQuit(bridgeWith(invoke), 'notes', 'Notes')).rejects.toThrow('needs its question');
  });
});
