// The shortcuts on offer for what can have one, by the setting that holds it. The empty one means none. These are keys to press, not words of
// the table: the core accepts any chord that it can register, and the page offers the few that are likely to be free.

import { chordText } from '../chord';
import { t } from '../strings';

export const CHORDS = {
  'search.shortcut': ['Alt+Space', 'Ctrl+Alt+Space', 'Win+Alt+Space', ''],
  'overview.shortcut': ['Win+Ctrl+Up', 'Alt+F3', ''],
  'overview.appShortcut': ['Win+Ctrl+Down', 'Ctrl+Alt+F3', ''],
} as const;

/** The segments for a row of shortcuts, each named by its keys, and the empty one by the word for none. */
export function chordOptions(path: keyof typeof CHORDS): { value: string; text: string }[] {
  return CHORDS[path].map((one) => ({ value: one, text: chordText(one) || t('settings.shortcut.none') }));
}
