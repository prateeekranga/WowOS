// What Save Settings and Load Settings ask of the core, and what the line under their buttons says of the answer. The core shows Windows' own window for
// choosing the file and tells the page only what came of it, never a path (`src-tauri/src/settings_file.rs`); a refusal reaches the problem line of the
// window as any refused setting does. Plain functions, so that a test can try each answer without a screen.

import { bridge } from '../bridge';
import { settingProblem } from '../setting-error';
import type { StringKey } from '../strings';
import type { ChooseDone } from '../types';
import { session } from './change.svelte';

/** What came of a button: the file was written or read, the person closed the window, or the core refused (and the problem line says why). */
export type FileOutcome = { did: 'saved' } | { did: 'loaded'; came: number; left: number } | { did: 'cancelled' } | { did: 'refused' };

async function ask(command: 'save_settings_file' | 'load_settings_file'): Promise<FileOutcome> {
  session.problem = '';
  try {
    const done = await bridge().invoke<ChooseDone>(command);
    return done.did === 'saved' || done.did === 'loaded' ? done : { did: 'cancelled' };
  } catch (error) {
    session.problem = settingProblem(error);
    return { did: 'refused' };
  }
}

/** Has the person choose a file to write the settings that may travel into. Never rejects. */
export function saveSettings(): Promise<FileOutcome> {
  return ask('save_settings_file');
}

/** Has the person choose a settings file to read, and takes from it name by name what may be taken; Undo takes that back. Never rejects. */
export function loadSettings(): Promise<FileOutcome> {
  return ask('load_settings_file');
}

/**
 * The sentences under the buttons for an answer, as texts: that the file was written, or that the settings were loaded and, when the file held values
 * that were not taken (what is no setting, stays on this computer or was refused), that some choices were left out and why. No count is said: a person
 * never saw how many settings there are. A file of which nothing came says only that. Nothing for a window that was closed and for a refusal, which
 * the problem line says.
 */
export function sayOf(outcome: FileOutcome | null): StringKey[] {
  if (outcome === null) return [];
  if (outcome.did === 'saved') return ['settings.file.saved'];
  if (outcome.did !== 'loaded') return [];
  if (outcome.came === 0) return ['settings.file.loaded.none'];
  return outcome.left === 0 ? ['settings.file.loaded'] : ['settings.file.loaded', 'settings.file.left'];
}
