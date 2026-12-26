import { describe, expect, it } from 'vitest';
import { initialState } from '../mock/data';
import type { DockApp, DockItem, WindowInfo } from '../types';
import { ACCENT_RING, BARE_RING, MOST_DOTS, bareRing, markFor, marksOf, ringFor } from './marks';

const win = (id: number): WindowInfo => ({ id, title: `window ${id}`, minimized: false, focused: false });
const app = (windows: number, running = windows > 0): DockApp => ({
  kind: 'app',
  id: 'notes',
  name: 'Notes',
  icon: 'notes',
  pinned: true,
  running,
  launching: false,
  attention: false,
  elevated: false,
  windows: Array.from({ length: windows }, (_, i) => win(i + 1)),
});

describe('how many marks an app has', () => {
  it('is none for an app that does not run, whatever the mark is', () => {
    for (const mark of ['dot', 'dash', 'windows'] as const) expect(marksOf(mark, app(0)), mark).toBe(0);
  });

  it('is one for a dot or a dash, however many windows the app has', () => {
    for (const windows of [1, 2, 7]) {
      expect(marksOf('dot', app(windows))).toBe(1);
      expect(marksOf('dash', app(windows))).toBe(1);
    }
  });

  it('is one for each window with the mark that counts them, and never more than three', () => {
    expect([1, 2, 3, 4, 9].map((windows) => marksOf('windows', app(windows)))).toEqual([1, 2, 3, MOST_DOTS, MOST_DOTS]);
  });

  it('is one for a running app that has no window yet (it is starting, or lives in the tray), which is still open', () => {
    expect(marksOf('windows', app(0, true))).toBe(1);
  });
});

describe('what the dock draws under an item', () => {
  it('is nothing under the dock’s own items, folders and separators', () => {
    const s = initialState();
    for (const item of s.dock.filter((i: DockItem) => i.kind !== 'app')) expect(markFor(item, true, 'dot'), item.kind).toEqual({ count: 0, running: false });
  });

  it('follows the switch of the page: with the marks off nothing is drawn, whichever mark and however many windows', () => {
    expect(markFor(app(3), false, 'windows')).toEqual({ count: 0, running: false });
    expect(markFor(app(3), true, 'windows')).toEqual({ count: 3, running: true });
    expect(markFor(app(0), true, 'dash')).toEqual({ count: 0, running: false });
  });
});

describe('the ring of a mark', () => {
  it('is the token of the glass for the usual colour, which is none where the tint holds the mark by itself', () => {
    expect(ringFor('auto', 'dark')).toBe('var(--mark-ring)');
    expect(ringFor('auto', 'light')).toBe('var(--mark-ring)');
  });

  it('is a stronger one of its own for the accent, of the opposite shade in each scheme', () => {
    expect(ringFor('accent', 'dark')).toBe(ACCENT_RING.dark);
    expect(ringFor('accent', 'light')).toBe(ACCENT_RING.light);
    expect(ACCENT_RING.dark).toMatch(/^rgb\(0 0 0/);
    expect(ACCENT_RING.light).toMatch(/^rgb\(255 255 255/);
  });

  it('is there on any ground without a shelf, and is left to the glass with one', () => {
    expect(bareRing('none', 'dark')).toBe(BARE_RING.dark);
    expect(bareRing('none', 'light')).toBe(BARE_RING.light);
    expect(bareRing('free', 'dark')).toBeUndefined();
    expect(bareRing('edge', 'light')).toBeUndefined();
  });
});
