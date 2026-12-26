// What the stand-in core offers the App Switcher: a made-up list of open apps of any length, so that the page can be seen with 2, 7 or 20 of them
// and with names as long as untidy computers have them.

import type { SwitcherItem } from '../types';

/** The names of icons that the stand-in can draw (`icons.ts`), and names to go with them. */
const MADE_UP: [string, string][] = [
  ['browser', 'Browser'],
  ['mail', 'Mail'],
  ['notes', 'Notes'],
  ['code', 'Code Editor'],
  ['music', 'Music'],
  ['photos', 'Photos'],
  ['calendar', 'Calendar'],
  ['chat', 'Chat'],
  ['terminal', 'Terminal'],
  ['files', 'Files'],
  ['settings', 'Settings'],
  ['store', 'Store'],
];

const LONG = 'Untitled project for the autumn campaign (final, really final, copy 3) - Design Studio Professional Edition';

/**
 * `count` apps, the first being the one in front. The third has all its windows put away, and the fifth asks for attention. `long`: one of them
 * has a very long name, the one at `longAt`.
 */
export function mockSwitcherApps(count: number, long = false, longAt = 1): SwitcherItem[] {
  return Array.from({ length: Math.max(0, count) }, (_, i) => {
    const [icon, name] = MADE_UP[i % MADE_UP.length]!;
    const round = Math.floor(i / MADE_UP.length);
    return {
      id: `mock-${i}`,
      name: long && i === longAt ? LONG : round === 0 ? name : `${name} ${round + 1}`,
      icon,
      attention: i === 4,
      minimized: i === 2 && count > 3,
    };
  });
}
