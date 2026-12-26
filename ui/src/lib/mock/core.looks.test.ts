// What the address of a page can say of Appearance, so that the page can be seen in a case that a browser does not give by itself: the accent that is
// chosen, the colour of the text, and what Windows has set (transparency off, animations off, its own accent). The stand-in takes only the words of the
// table, and what it makes of them is in force from the first state on: a page opened with `?accent=violet` is violet at once.

import { afterEach, describe, expect, it, vi } from 'vitest';
import type { MockHost } from './core';
import { defaultSettings, initialState, mockLooks, mockWindows } from './data';
import { entryOf } from './settings';

afterEach(() => vi.unstubAllGlobals());
const asked = (search: string) => vi.stubGlobal('location', { search });

const DESK = { x: 0, y: 28, width: 1536, height: 850 };
const host: MockHost = {
  showPanel: () => 'data:glass',
  hidePanel: () => undefined,
  screen: () => ({ width: 1536, height: 960, dock: { x: 0, y: 820, width: 1536, height: 140 } }),
  showPreviews: (shown) => shown && 'data:glass',
  windowRect: () => DESK,
  workArea: () => DESK,
  showQuick: (shown) => shown && 'data:glass',
  showOverview: () => undefined,
  openSurface: () => undefined,
  showSurface: () => undefined,
  backdropFor: () => 'data:glass',
  closeSurface: () => undefined,
  themeChanged: () => undefined,
  fileWords: () => undefined,
};

describe('what the address says is chosen', () => {
  it('takes an accent and a colour of text, from the words of the table', () => {
    asked('?accent=violet&text=dark');
    expect(mockLooks()).toEqual({ accent: 'violet', text: 'dark' });
    expect(initialState().settings.appearance).toMatchObject({ accent: 'violet', text: 'dark', material: 'liquid', glass: 'standard' });
  });

  it('takes nothing else: `?accent=none` is the wallpaper without a colour, and words that are not the table\'s are no choice', () => {
    for (const search of ['?accent=none', '?accent=purple', '?text=Dark', '?text=', '?accent=', '']) {
      asked(search);
      expect(mockLooks(), search).toEqual({});
    }
  });

  it('leaves what a reset gives alone: the table\'s blue and automatic text', () => {
    asked('?accent=red&text=light');
    expect(defaultSettings().appearance).toMatchObject({ accent: 'blue', text: 'auto' });
  });
});

describe('what the address says Windows has set', () => {
  it('is nothing for a page with no such words, and WowOS\'s own blue for the accent of Windows', () => {
    asked('');
    expect(mockWindows()).toEqual({ reduceTransparency: false, reduceMotion: false, windowsReduceMotion: false, windowsAccent: '#2a6fe0' });
  });

  it('has transparency off, animations off and an accent of its own, when it is asked for', () => {
    asked('?transparency=off&motion=off&windows=0A2A6E');
    expect(mockWindows()).toEqual({ reduceTransparency: true, reduceMotion: true, windowsReduceMotion: true, windowsAccent: '#0a2a6e' });
    expect(initialState().appearance).toMatchObject({ reduceTransparency: true, windowsAccent: '#0a2a6e' });
  });

  it('takes only what it is told exactly: six digits for a colour, `off` for the switches', () => {
    for (const search of ['?windows=0a2a6', '?windows=0a2a6e0', '?windows=#0a2a6e', '?windows=blue', '?transparency=on', '?motion=yes']) {
      asked(search);
      expect(mockWindows(), search).toEqual({ reduceTransparency: false, reduceMotion: false, windowsReduceMotion: false, windowsAccent: '#2a6fe0' });
    }
  });
});

describe('the first state of the stand-in core', () => {
  /** A core of its own for each address: it is one for the page, which is started once. */
  async function started(search: string) {
    vi.resetModules();
    asked(search);
    const { startMockCore } = await import('./core');
    return startMockCore(host).state.appearance;
  }

  it('has the accent that was chosen in force', async () => {
    expect((await started('?accent=teal')).accent).toBe(entryOf('appearance.accent')!.colours!.teal);
  });

  it('has the accent of Windows in force when that is what was chosen, and the wallpaper\'s when that is', async () => {
    expect((await started('?accent=windows&windows=0078d4')).accent).toBe('#0078d4');
    const wallpaper = await started('?accent=wallpaper');
    expect(wallpaper.accent).toBe(wallpaper.wallpaperAccent);
    expect(wallpaper.accent).not.toBe('#2a6fe0');
  });

  it('has animations off in force when Windows has them off', async () => {
    expect(await started('?motion=off')).toMatchObject({ reduceMotion: true, windowsReduceMotion: true });
  });

  it('is WowOS\'s blue for a page that asks for nothing', async () => {
    expect(await started('')).toMatchObject({ accent: '#2a6fe0', windowsAccent: '#2a6fe0', reduceMotion: false, reduceTransparency: false });
  });
});
