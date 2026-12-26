import type { AppInfo, ShellState } from './types';

// What can be done about the Windows taskbar at this moment, for the line in the logo menu and for Search: one rule, so that the two never say different
// things. Each answer is an action of the core (`commands::act`).

/**
 * - `show-taskbar`: it is away, and comes back for now, for something that is only there (the small icons beside its clock, say). The next start is in
 *   its place again.
 * - `hide-taskbar`: it is there because the person wanted to see it, for now or by the switch in Settings, and goes again.
 * - `settings:…`: its row in Settings, where hiding it asks a question first (a start beside the taskbar), or where the reason stands why it was left
 *   alone.
 */
export type TaskbarWay = 'show-taskbar' | 'hide-taskbar' | 'settings:general.inPlace' | 'settings:general.hideTaskbar';

/** Null while nothing is known yet, in safe mode, which leaves the taskbar alone, and in the moments of a start before it has gone. */
export function taskbarWay(s: ShellState, info: AppInfo | null | undefined): TaskbarWay | null {
  if (!info || info.mode === 'safe') return null;
  if (info.taskbar === 'hidden') return 'show-taskbar';
  if (info.taskbar === 'for-now') return 'hide-taskbar';
  if (info.mode === 'beside') return 'settings:general.inPlace';
  if (!s.settings.general.hideTaskbar) return 'hide-taskbar';
  return info.taskbar === 'shown' ? null : 'settings:general.hideTaskbar';
}
