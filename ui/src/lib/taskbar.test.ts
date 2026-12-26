import { describe, expect, it } from 'vitest';
import { initialState } from './mock/data';
import { taskbarWay } from './taskbar';
import type { AppInfo } from './types';

const way = (over: Partial<AppInfo> | null, hideTaskbar = true) => {
  const s = initialState();
  s.settings.general.hideTaskbar = hideTaskbar;
  return taskbarWay(s, over && ({ mode: 'full', taskbar: 'hidden', ...over } as AppInfo));
};

describe('the way to the Windows taskbar and away from it', () => {
  it('brings it back while it is away, in either start', () => {
    expect(way({})).toBe('show-taskbar');
    expect(way({ mode: 'beside' })).toBe('show-taskbar');
  });

  it('hides it again after it was shown for now, in either start, and where the switch in Settings has it there', () => {
    expect(way({ taskbar: 'for-now' })).toBe('hide-taskbar');
    expect(way({ mode: 'beside', taskbar: 'for-now' })).toBe('hide-taskbar');
    expect(way({ taskbar: 'shown' }, false)).toBe('hide-taskbar');
  });

  it('leads to the row in Settings where hiding it asks a question, or was refused for a reason that stands there', () => {
    expect(way({ mode: 'beside', taskbar: 'shown' })).toBe('settings:general.inPlace');
    for (const taskbar of ['no-taskbar', 'not-at-bottom', 'no-record', 'no-guard', 'unwatched', 'auto-hide', 'ghost'] as const) expect(way({ taskbar }), taskbar).toBe('settings:general.hideTaskbar');
  });

  it('is none in safe mode, before the core has said how things stand, and while a start is still at it', () => {
    expect(way({ mode: 'safe', taskbar: 'shown' })).toBeNull();
    expect(way(null)).toBeNull();
    expect(way({ taskbar: 'shown' })).toBeNull();
  });
});
