// The pages of a panel that is open, as whoever opened it hears of them: the Control Hub turns to its other page by a tab, the core says so to the
// window that opened it (`panel://page`), and the menu bar lights the button of the page that shows. The bridge is stood in for, so that a report
// comes when the test says so. How a panel's end is paired with its opener is in `panel.test.ts`.

import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Anchor } from './types';

/** Who listens to what, the number of the next panel, and an event that the core refuses to tell of. */
let listening: Record<string, (payload: unknown) => void> = {};
let next = 1;
let refused: string | null = null;
vi.mock('./bridge', () => ({
  bridge: () => ({
    listen: (event: string, heard: (payload: unknown) => void) => {
      if (event === refused) return Promise.reject(new Error('refused'));
      listening[event] = heard;
      return Promise.resolve(() => undefined);
    },
    invoke: () => Promise.resolve(next++),
  }),
}));

const anchor: Anchor = { rect: { x: 0, y: 0, width: 30, height: 28 }, side: 'below', align: 'end' };
const tell = (event: string, payload: unknown) => listening[event]!(payload);
/** The calls of the core have been answered by then. */
const pause = () => new Promise((done) => setTimeout(done, 0));

// It listens once for as long as its page is up, so each test has a page of its own.
let openPanel: typeof import('./panel').openPanel;
beforeEach(async () => {
  listening = {};
  next = 1;
  refused = null;
  vi.resetModules();
  ({ openPanel } = await import('./panel'));
});

describe('the pages of a panel', () => {
  it('are told to whoever opened it, each time one is turned by a tab, until it has closed', async () => {
    const pages: string[] = [];
    const closed = openPanel({ kind: 'hub' }, anchor, (page) => void pages.push(page));
    await pause();
    tell('panel://page', { token: 1, page: 'today' });
    tell('panel://page', { token: 1, page: 'main' });
    // One of another panel.
    tell('panel://page', { token: 2, page: 'today' });
    expect(pages).toEqual(['today', 'main']);
    tell('panel://closed', { token: 1, value: null });
    expect(await closed).toBeNull();
    tell('panel://page', { token: 1, page: 'today' });
    expect(pages).toEqual(['today', 'main']);
  });

  it('are told for the panel that is open, and not for the one before it, which was opened with the other button', async () => {
    const pages: string[] = [];
    const first = openPanel({ kind: 'hub' }, anchor, (page) => void pages.push(`first ${page}`));
    await pause();
    void openPanel({ kind: 'hub', page: 'today' }, anchor, (page) => void pages.push(`second ${page}`));
    await pause();
    tell('panel://closed', { token: 1, value: null });
    await first;
    tell('panel://page', { token: 2, page: 'main' });
    expect(pages).toEqual(['second main']);
  });

  it('are listened to only from the first time that someone wants to know, and once', async () => {
    void openPanel({ kind: 'today' }, anchor);
    await pause();
    expect(Object.keys(listening)).toEqual(['panel://closed']);
    void openPanel({ kind: 'hub' }, anchor, () => undefined);
    await pause();
    expect(Object.keys(listening)).toEqual(['panel://closed', 'panel://page']);
    const heard = listening['panel://page'];
    void openPanel({ kind: 'hub' }, anchor, () => undefined);
    await pause();
    expect(listening['panel://page']).toBe(heard);
  });

  it('are nothing that a panel waits for: it opens and closes without them, and the log has one line', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    refused = 'panel://page';
    for (const token of [1, 2]) {
      const closed = openPanel({ kind: 'hub' }, anchor, () => undefined);
      await pause();
      tell('panel://closed', { token, value: null });
      expect(await closed).toBeNull();
    }
    expect(warn).toHaveBeenCalledOnce();
    warn.mockRestore();
  });
});
