import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppEntry } from '../types';

// The bridge stand-in: what the page asks the core, and the events the core sends.
let apps: AppEntry[] = [];
const calls: [string, unknown][] = [];
let tell: (() => void) | null = null;
let off = 0;
let fails = false;
vi.mock('../bridge', () => ({
  bridge: () => ({
    invoke: async (command: string, args?: unknown) => {
      calls.push([command, args]);
      if (fails) throw new Error('no answer');
      return command === 'app_grid' ? { apps, items: [] } : undefined;
    },
    listen: async (event: string, handler: () => void) => {
      if (event === 'apps://changed') tell = handler;
      return () => void off++;
    },
  }),
}));

const { showAgain, watchHidden } = await import('./hidden');
const flush = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
};

beforeEach(() => {
  apps = [{ id: 'a', name: 'A' }, { id: 'b', name: 'B', hidden: true }, { id: 'c', name: 'C' }, { id: 'd', name: 'D', hidden: true }];
  calls.length = 0;
  tell = null;
  off = 0;
  fails = false;
});

describe('the hidden apps', () => {
  it('are the apps that the core says are, in the order that it gave them, at once and again when the apps change', async () => {
    const seen: string[][] = [];
    const stop = watchHidden((list) => seen.push(list.map((app) => app.id)));
    await flush();
    expect(seen).toEqual([['b', 'd']]);
    apps = apps.map((app) => (app.id === 'b' ? { id: 'b', name: 'B' } : app));
    tell!();
    await flush();
    expect(seen).toEqual([['b', 'd'], ['d']]);
    stop();
  });

  it('are not told after the page has stopped asking, and the listener is let go of', async () => {
    const seen: string[][] = [];
    const stop = watchHidden((list) => seen.push(list.map((app) => app.id)));
    await flush();
    stop();
    await flush();
    expect(off).toBe(1);
    tell!();
    await flush();
    expect(seen).toHaveLength(1);
  });

  it('leave the list as it was when the core does not answer', async () => {
    fails = true;
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const seen: unknown[] = [];
    const stop = watchHidden((list) => seen.push(list));
    await flush();
    expect(seen).toEqual([]);
    expect(warn).toHaveBeenCalled();
    stop();
    warn.mockRestore();
  });

  it('are shown again with the name of the app and nothing else', async () => {
    showAgain('b');
    await flush();
    expect(calls).toEqual([['grid_hide', { id: 'b', hidden: false }]]);
  });
});
