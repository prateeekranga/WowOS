import { describe, expect, it } from 'vitest';
import type { DockApp, DockItem, WindowInfo } from '../types';
import { countsAsClick, firstClickOf, inFront } from './click';

const win = (id: number, more: Partial<WindowInfo> = {}): WindowInfo => ({ id, title: `window ${id}`, minimized: false, focused: false, ...more });
const app = (windows: WindowInfo[]): DockApp => ({
  kind: 'app',
  id: 'notes',
  name: 'Notes',
  icon: 'notes',
  pinned: true,
  running: windows.length > 0,
  launching: false,
  attention: false,
  elevated: false,
  windows,
});

describe('inFront', () => {
  it('is true for an app with a window that has the keyboard and can be seen', () => {
    expect(inFront(app([win(1), win(2, { focused: true })]))).toBe(true);
  });

  it('is false for an app behind another, for one that does not run, and for one whose window in front is minimised', () => {
    expect(inFront(app([win(1), win(2)]))).toBe(false);
    expect(inFront(app([]))).toBe(false);
    expect(inFront(app([win(1, { focused: true, minimized: true })]))).toBe(false);
  });

  it('is false for the dock’s own items and for no item', () => {
    expect(inFront({ kind: 'grid', id: 'grid', name: 'App Grid', icon: ':grid' } as DockItem)).toBe(false);
    expect(inFront(null)).toBe(false);
  });
});

describe('countsAsClick', () => {
  it('takes every first click', () => {
    for (const first of [null, { id: null, inFront: false }, { id: 'notes', inFront: true }, { id: 'mail', inFront: false }]) {
      expect(countsAsClick(1, 'notes', first)).toBe(true);
      // From the keyboard or a screen reader there is no count.
      expect(countsAsClick(0, 'notes', first)).toBe(true);
    }
  });

  it('does not take the second click of a double click that brought the app forward, started it or opened the grid', () => {
    for (const id of ['notes', 'grid', 'downloads']) {
      expect(countsAsClick(2, id, { id, inFront: false })).toBe(false);
      expect(countsAsClick(3, id, { id, inFront: false })).toBe(false);
    }
  });

  it('takes quick clicks on the app that was in front already, to step through its windows', () => {
    for (const detail of [2, 3, 4]) expect(countsAsClick(detail, 'notes', { id: 'notes', inFront: true })).toBe(true);
  });

  it('does not take a later click that lands on another icon because the dock moved under the pointer', () => {
    expect(countsAsClick(2, 'mail', { id: 'notes', inFront: true })).toBe(false);
    expect(countsAsClick(2, 'mail', { id: null, inFront: false })).toBe(false);
  });

  it('takes a click after the end of a drag, which was no click', () => {
    expect(countsAsClick(2, 'notes', null)).toBe(true);
  });
});

describe('firstClickOf', () => {
  const two = app([win(1, { focused: true }), win(2)]);
  const one = app([win(1, { focused: true })]);

  it('says an app in front was in front, with the usual choice of what a click does', () => {
    expect(firstClickOf(two, 'next')).toEqual({ id: 'notes', inFront: true });
    expect(firstClickOf(one, 'next')).toEqual({ id: 'notes', inFront: true });
    expect(firstClickOf(app([win(1)]), 'next')).toEqual({ id: 'notes', inFront: false });
  });

  it('never says so for an app with two windows or more when a click shows them to choose from: the second click of a double click would close the view', () => {
    const first = firstClickOf(two, 'choose');
    expect(first).toEqual({ id: 'notes', inFront: false });
    expect(countsAsClick(2, 'notes', first)).toBe(false);
  });

  it('keeps the usual way for an app with one window, which has nothing to choose', () => {
    expect(firstClickOf(one, 'choose')).toEqual({ id: 'notes', inFront: true });
  });

  it('has no id for the end of a drag, for a place with no item, and for the dock’s own items', () => {
    expect(firstClickOf(null, 'choose')).toEqual({ id: null, inFront: false });
    expect(firstClickOf({ kind: 'grid', id: 'grid', name: 'App Grid', icon: ':grid' } as DockItem, 'choose')).toEqual({ id: 'grid', inFront: false });
  });
});
