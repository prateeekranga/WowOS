// What the pages know of the settings table (`crates/wowos-shell/src/settings_table.json`): the words, the ranges and the names. The table is the
// one place where those are written, for the core and for the pages; the stand-in core and the tests of both languages are held to it.

import table from '../../../../crates/wowos-shell/src/settings_table.json';
import type { Settings, SettingsTableEntry } from '../types';

// The file is the contract and its shape is checked by the tests of both languages; a hand-made type says what is read.
export const settingsTable: readonly SettingsTableEntry[] = table as unknown as SettingsTableEntry[];

const byName = new Map(settingsTable.map((entry) => [entry.name, entry]));

/** The line of the table for a setting, or undefined for a name that is no setting (a row that opens a page of Windows has none). */
export function entryOf(name: string): SettingsTableEntry | undefined {
  return byName.get(name);
}

/** The words a `word` setting takes, or the words a `list` is made of, in the order of the table; empty for any other kind. */
export function wordsOf(name: string): readonly string[] {
  return byName.get(name)?.words ?? [];
}

/**
 * What a setting holds now, found by its dotted name (`dock.size`), or undefined for a name that leads nowhere. Settings are plain objects,
 * so this is a walk down; it is the same walk that `set_setting` makes in the core.
 */
export function valueOf(settings: Settings, name: string): unknown {
  let at: unknown = settings;
  for (const part of name.split('.')) {
    if (typeof at !== 'object' || at === null || !Object.hasOwn(at, part)) return undefined;
    at = (at as Record<string, unknown>)[part];
  }
  return at;
}
