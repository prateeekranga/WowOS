// Save Settings and Load Settings as the page asks them, and the sentences under the buttons. The core is a stand-in that answers as the real one does
// (`src-tauri/src/settings_file.rs`): what was written or read, a closed window, or a refusal with a short code that the problem line says in words.

import { beforeEach, describe, expect, it, vi } from 'vitest';
import { t } from '../strings';
import '../strings/settings';
import { session } from './change.svelte';
import { loadSettings, sayOf, saveSettings, type FileOutcome } from './file';

let asked: string[] = [];
let answer: () => Promise<unknown> = () => Promise.resolve({ did: 'cancelled' });

vi.mock('../bridge', () => ({
  bridge: () => ({
    invoke: (command: string, args?: unknown) => {
      asked.push(args === undefined ? command : `${command} ${JSON.stringify(args)}`);
      return answer();
    },
  }),
}));

beforeEach(() => {
  asked = [];
  answer = () => Promise.resolve({ did: 'cancelled' });
  session.problem = '';
});

/** The texts of the sentences, as the page shows them. */
const said = (outcome: FileOutcome | null) => sayOf(outcome).map((key) => t(key));

describe('the buttons', () => {
  it('ask the core to choose a file, and send it no path and nothing else', async () => {
    answer = () => Promise.resolve({ did: 'saved' });
    expect(await saveSettings()).toEqual({ did: 'saved' });
    answer = () => Promise.resolve({ did: 'loaded', came: 12, left: 3 });
    expect(await loadSettings()).toEqual({ did: 'loaded', came: 12, left: 3 });
    expect(asked).toEqual(['save_settings_file', 'load_settings_file']);
  });

  it('say a closed window was no answer worth a word, and leave the problem line empty', async () => {
    expect(await saveSettings()).toEqual({ did: 'cancelled' });
    expect(await loadSettings()).toEqual({ did: 'cancelled' });
    expect(session.problem).toBe('');
    expect(sayOf({ did: 'cancelled' })).toEqual([]);
  });

  it('put the refusal of the core, in words, on the problem line, and never reject', async () => {
    answer = () => Promise.reject('file:not-ours');
    expect(await loadSettings()).toEqual({ did: 'refused' });
    expect(session.problem).toBe(t('settings.file.notOurs'));
    answer = () => Promise.reject('file:newer');
    await loadSettings();
    expect(session.problem).toBe(t('settings.file.newer'));
    answer = () => Promise.reject('busy');
    expect(await saveSettings()).toEqual({ did: 'refused' });
    expect(session.problem).toBe(t('settings.file.busy'));
    expect(sayOf({ did: 'refused' })).toEqual([]);
  });

  it('clear an old problem before asking, so that a good answer leaves none', async () => {
    session.problem = 'something from before';
    answer = () => Promise.resolve({ did: 'saved' });
    await saveSettings();
    expect(session.problem).toBe('');
  });

  it('take any answer that is neither saved nor loaded for a closed window', async () => {
    answer = () => Promise.resolve({ did: 'chosen' });
    expect(await saveSettings()).toEqual({ did: 'cancelled' });
  });
});

describe('the sentences', () => {
  it('say nothing before a button has been used', () => {
    expect(sayOf(null)).toEqual([]);
  });

  it('say that the settings were saved', () => {
    expect(said({ did: 'saved' })).toEqual(['Your settings were saved in the file you chose.']);
  });

  it('say that the settings were loaded and, when some choices were not taken, why, and give no count that nobody ever saw', () => {
    const left = 'Some choices were left out because they stay on this computer.';
    expect(said({ did: 'loaded', came: 40, left: 2 })).toEqual(['Your settings were loaded.', left]);
    expect(said({ did: 'loaded', came: 1, left: 1 })).toEqual(['Your settings were loaded.', left]);
    expect(said({ did: 'loaded', came: 12, left: 0 })).toEqual(['Your settings were loaded.']);
    for (const line of said({ did: 'loaded', came: 40, left: 2 })) expect(line).not.toMatch(/\d/);
  });

  it('say only that a file of which nothing could be used gave nothing, and not how many values it had', () => {
    expect(said({ did: 'loaded', came: 0, left: 9 })).toEqual(['Nothing in that file could be used here.']);
    expect(said({ did: 'loaded', came: 0, left: 0 })).toEqual(['Nothing in that file could be used here.']);
  });
});
