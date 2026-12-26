import { describe, expect, it } from 'vitest';
import { t } from '../strings';
import type { FileRow } from '../types';
import {
  accepts,
  answered,
  ASK_DELAY,
  canReveal,
  due,
  fileResult,
  kindWords,
  MAX_QUERY,
  awaiting,
  newFeed,
  noteKey,
  openProblem,
  plain,
  queryOf,
  readAnswer,
  refused,
  reset,
  rowKey,
  shouldAsk,
  spokenFile,
  typed,
} from './files';

const row = (over: Partial<FileRow> = {}): FileRow => ({
  row: 0,
  name: 'Budget.xlsx',
  place: '~\\Documents\\Finance',
  path: 'C:\\Users\\someone\\Documents\\Finance\\Budget.xlsx',
  folder: false,
  modified: 1_700_000_000,
  ext: 'xlsx',
  runs: false,
  icon: 'ext:xlsx',
  ...over,
});

const answer = (over: Record<string, unknown> = {}) => ({ ask: 1, query: 'bud', set: 1, hits: [row()], note: null, ...over });

describe('when to ask', () => {
  it('asks from two characters after trimming, counted as characters and not as UTF-16 units', () => {
    expect(shouldAsk('a', true)).toBe(false);
    expect(shouldAsk('  a  ', true)).toBe(false);
    expect(shouldAsk('ab', true)).toBe(true);
    expect(shouldAsk(' ab ', true)).toBe(true);
    // One astral character is two UTF-16 units and one character.
    expect(shouldAsk('😀', true)).toBe(false);
    expect(shouldAsk('😀😀', true)).toBe(true);
    // A combining sequence is two characters here, as it is to the core, which counts what Rust calls `chars`.
    expect(shouldAsk('e\u0301', true)).toBe(true);
    expect(shouldAsk('', true)).toBe(false);
    expect(shouldAsk('   ', true)).toBe(false);
  });

  it('never asks while the setting is off', () => {
    expect(shouldAsk('budget', false)).toBe(false);
  });

  it('trims as the core does and cuts at 256 characters, so that the echo can be compared', () => {
    expect(queryOf('  budget \t')).toBe('budget');
    // U+0085 is white space to the core but not to `trim()`.
    expect(queryOf('\u0085budget\u0085')).toBe('budget');
    expect(queryOf('a'.repeat(300))).toHaveLength(MAX_QUERY);
    const astral = '😀'.repeat(300);
    expect(Array.from(queryOf(astral))).toHaveLength(MAX_QUERY);
    expect(queryOf(astral)).toBe('😀'.repeat(MAX_QUERY));
    // A pasted megabyte is cut without building an array of it.
    expect(queryOf('x'.repeat(1_000_000))).toHaveLength(MAX_QUERY);
  });

  it('sends nothing that the core would trim again: a cut that falls behind a space leaves no space', () => {
    const text = `${'a'.repeat(MAX_QUERY - 1)} ${'b'.repeat(10)}`;
    expect(queryOf(text)).toBe('a'.repeat(MAX_QUERY - 1));
    expect(queryOf(queryOf(text))).toBe(queryOf(text));
    expect(accepts({ ask: 1, query: 'a'.repeat(MAX_QUERY - 1) }, 1, text)).toBe(true);
  });

  it('takes no longer for a page of spaces than for a page of letters', () => {
    // A pattern that ends in "white space up to the end" needs billions of steps for this one.
    const text = `a${' '.repeat(400_000)}b`;
    const began = performance.now();
    expect(queryOf(text)).toBe('a');
    expect(performance.now() - began).toBeLessThan(500);
  });

  it('waits a short pause in typing before it asks', () => {
    expect(ASK_DELAY).toBe(150);
  });
});

describe('which answer is believed', () => {
  it('takes the newest request when the echoed text is the text in the box, trimmed', () => {
    expect(accepts({ ask: 4, query: 'budget' }, 4, 'budget')).toBe(true);
    expect(accepts({ ask: 4, query: 'budget' }, 4, '  budget ')).toBe(true);
  });

  it('drops an answer for an older request or for other text', () => {
    expect(accepts({ ask: 3, query: 'budget' }, 4, 'budget')).toBe(false);
    expect(accepts({ ask: 5, query: 'budget' }, 4, 'budget')).toBe(false);
    expect(accepts({ ask: 4, query: 'budg' }, 4, 'budget')).toBe(false);
    expect(accepts({ ask: 4, query: 'Budget' }, 4, 'budget')).toBe(false);
  });
});

describe('readAnswer', () => {
  it('reads what the core sends', () => {
    const read = readAnswer(answer({ hits: [row({ row: 0 }), row({ row: 1, name: 'Notes.txt', ext: 'txt', icon: 'ext:txt' })] }));
    expect(read?.set).toBe(1);
    expect(read?.hits.map((h) => h.name)).toEqual(['Budget.xlsx', 'Notes.txt']);
    expect(read?.note).toBeNull();
  });

  it('takes a missing note and a missing date as none', () => {
    const { note: _note, ...bare } = answer({ hits: [{ ...row(), modified: undefined }] });
    const read = readAnswer(bare);
    expect(read?.note).toBeNull();
    expect(read?.hits[0]?.modified).toBeNull();
  });

  it('ignores whatever is not an answer', () => {
    for (const payload of [null, undefined, 3, 'files', [], {}, { ask: 1 }]) expect(readAnswer(payload)).toBeNull();
  });

  it('ignores an answer with a wrong field, and does not show half of one', () => {
    const wrong: Record<string, unknown>[] = [
      { ask: '1' },
      { ask: Number.NaN },
      { ask: Number.POSITIVE_INFINITY },
      { query: 4 },
      { set: -1 },
      { set: 1.5 },
      { set: '1' },
      { hits: 'none' },
      { hits: [row(), null] },
      { hits: [row(), { ...row({ row: 1 }), name: 4 }] },
      { hits: [{ ...row(), row: -1 }] },
      { hits: [{ ...row(), row: 0.5 }] },
      { hits: [{ ...row(), folder: 'no' }] },
      { hits: [{ ...row(), runs: 1 }] },
      { hits: [{ ...row(), modified: 'yesterday' }] },
      { hits: [{ ...row(), modified: Number.NaN }] },
      // Two rows with one number could not be told apart when one is opened.
      { hits: [row({ row: 2 }), row({ row: 2, name: 'Other.txt' })] },
      // Rows of "no set" could never be opened.
      { set: 0 },
      { note: 'angry' },
      { note: 4 },
    ];
    for (const over of wrong) expect(readAnswer(answer(over)), JSON.stringify(over)).toBeNull();
  });

  it('keeps the first five rows and no more', () => {
    const hits = Array.from({ length: 8 }, (_, i) => row({ row: i, name: `File ${i}.txt` }));
    expect(readAnswer(answer({ hits }))?.hits).toHaveLength(5);
  });

  it('never passes on an icon key the icon protocol would not know', () => {
    const icon = (key: unknown, over: Partial<FileRow> = {}) => readAnswer(answer({ hits: [{ ...row(over), icon: key }] }))?.hits[0]?.icon;
    expect(icon('folder', { folder: true })).toBe('folder');
    expect(icon('ext:xlsx')).toBe('ext:xlsx');
    expect(icon('ext:')).toBe('ext:');
    expect(icon('ext:c++')).toBe('ext:c++');
    expect(icon('C:\\Windows\\notepad.exe')).toBe('ext:');
    expect(icon('ext:Odd!')).toBe('ext:');
    expect(icon('ext:' + 'a'.repeat(21))).toBe('ext:');
    expect(icon('app-id', { folder: true })).toBe('folder');
    expect(icon(undefined)).toBe('ext:');
  });
});

describe('the feed of files', () => {
  it('asks once typing has paused, with a number of its own, for the trimmed text', () => {
    const asked = due(newFeed(), '  budget ', true);
    expect(asked).toMatchObject({ ask: 1, query: 'budget' });
    expect(asked?.feed.ask).toBe(1);
    expect(due(asked!.feed, 'budget x', true)?.ask).toBe(2);
  });

  it('does not ask for one character, with the setting off, or after the file search said it is not there', () => {
    expect(due(newFeed(), 'b', true)).toBeNull();
    expect(due(newFeed(), 'budget', false)).toBeNull();
    const gone = answered({ ...newFeed(), ask: 1 }, answer({ query: 'bud', hits: [], set: 0, note: 'unavailable' }), 'bud');
    expect(gone.gaveUp).toBe(true);
    expect(gone.note).toBe('unavailable');
    expect(due(gone, 'budget', true)).toBeNull();
  });

  it('shows the rows of an answer that is for the newest request and the text in the box', () => {
    const asked = due(newFeed(), 'bud', true)!;
    const shown = answered(asked.feed, answer(), 'bud');
    expect(shown.rows).toHaveLength(1);
    expect(shown.set).toBe(1);
    expect(shown.note).toBeNull();
  });

  it('is left as it was by an answer it does not take', () => {
    const asked = due(newFeed(), 'bud', true)!;
    // For other text, for an older request, and of the wrong shape.
    expect(answered(asked.feed, answer({ query: 'budg' }), 'bud')).toBe(asked.feed);
    expect(answered(asked.feed, answer({ ask: 0 }), 'bud')).toBe(asked.feed);
    expect(answered(asked.feed, answer(), 'budg')).toBe(asked.feed);
    expect(answered(asked.feed, 'rows', 'bud')).toBe(asked.feed);
  });

  it('clears rows and note at once when the text changes, and keeps the number', () => {
    const asked = due(newFeed(), 'bud', true)!;
    const shown = answered(asked.feed, answer(), 'bud');
    const cleared = typed(shown);
    expect(cleared.rows).toEqual([]);
    expect(cleared.set).toBe(0);
    expect(cleared.note).toBeNull();
    expect(cleared.ask).toBe(shown.ask);
    // Nothing to clear: the same object, so that nothing is drawn again.
    expect(typed(cleared)).toBe(cleared);
  });

  it('shows a note instead of rows, and rows win over a note that comes with them', () => {
    const asked = due(newFeed(), 'bud', true)!;
    for (const note of ['busy', 'slow', 'failed'] as const) {
      const noted = answered(asked.feed, answer({ hits: [], set: 0, note }), 'bud');
      expect(noted.note).toBe(note);
      expect(noted.rows).toEqual([]);
      expect(noted.gaveUp).toBe(false);
    }
    const both = answered(asked.feed, answer({ note: 'slow' }), 'bud');
    expect(both.rows).toHaveLength(1);
    expect(both.note).toBeNull();
  });

  it('says nothing for `off`, and for an answer with no rows and no note', () => {
    const asked = due(newFeed(), 'bud', true)!;
    expect(answered(asked.feed, answer({ hits: [], set: 0, note: 'off' }), 'bud').note).toBeNull();
    const empty = answered(asked.feed, answer({ hits: [], set: 0 }), 'bud');
    expect(empty.note).toBeNull();
    expect(empty.rows).toEqual([]);
  });

  it('takes a number when Search is shown or hidden, so that an answer for the last showing is dropped, and may ask again', () => {
    const asked = due(newFeed(), 'bud', true)!;
    const shown = answered(asked.feed, answer({ hits: [], set: 0, note: 'unavailable' }), 'bud');
    const next = reset(shown);
    expect(next.ask).toBe(shown.ask + 1);
    expect(next.rows).toEqual([]);
    expect(next.gaveUp).toBe(false);
    // The answer that was on its way when Search was hidden comes in the new showing, with the same text typed again.
    expect(answered(next, answer(), 'bud')).toBe(next);
  });
});

describe('what a row says', () => {
  it('turns the characters that reverse a name into the replacement character, and leaves real right-to-left names alone', () => {
    expect(plain('invoice\u202Etxt.exe')).toBe('invoice\ufffdtxt.exe');
    expect(plain('a\u202Ab\u202Bc\u202Cd\u202De')).toBe('a\ufffdb\ufffdc\ufffdd\ufffde');
    expect(plain('a\u2066b\u2067c\u2068d\u2069e')).toBe('a\ufffdb\ufffdc\ufffdd\ufffde');
    expect(plain('line\nbreak\u0000\u009f')).toBe('line\ufffdbreak\ufffd\ufffd');
    expect(plain('تقرير.pdf')).toBe('تقرير.pdf');
    expect(plain('דוח.docx')).toBe('דוח.docx');
    // The marks that only set a direction by themselves are what mixed names need.
    expect(plain('a\u200Eb\u200Fc')).toBe('a\u200Eb\u200Fc');
  });

  it('has a key of its own for each row of each set', () => {
    expect(rowKey(3, 0)).toBe('file:3:0');
    expect(rowKey(3, 0)).not.toBe(rowKey(4, 0));
  });

  it('turns a file into a result that names the set and the row and never carries a path in what it runs', () => {
    const result = fileResult(row({ row: 2 }), 7);
    expect(result).toMatchObject({ key: 'file:7:2', kind: 'file', title: 'Budget.xlsx', icon: 'ext:xlsx', run: { do: 'file', set: 7, row: 2 } });
    expect(JSON.stringify(result.run)).not.toContain('Users');
    expect(result.file).toMatchObject({ place: '~\\Documents\\Finance', folder: false, runs: false, ext: 'xlsx' });
  });

  it('offers Ctrl+Enter only where it does something that Enter does not', () => {
    const can = (over: Partial<FileRow>) => canReveal(fileResult(row(over), 1).file!);
    expect(can({})).toBe(true);
    // A folder is opened either way, and what is never started is shown in its folder either way.
    expect(can({ folder: true, ext: '' })).toBe(false);
    expect(can({ runs: true, ext: 'exe' })).toBe(false);
  });

  it('writes the kind at the right: the ending in capitals, Folder, Show in folder for what is never started, File for no ending', () => {
    const kind = (over: Partial<FileRow>) => kindWords(fileResult(row(over), 1).file!);
    expect(kind({})).toBe('XLSX');
    expect(kind({ ext: 'gz' })).toBe('GZ');
    expect(kind({ folder: true, ext: '' })).toBe(t('search.kind.folder'));
    expect(kind({ runs: true, ext: 'exe' })).toBe(t('search.files.reveal'));
    expect(kind({ ext: '' })).toBe(t('search.kind.file'));
    // Made upper case the same way in every language: no dotted Turkish capital.
    expect(kind({ ext: 'html' })).toBe('HTML');
  });

  it('is read aloud as its name, its kind and its place, and says what Enter does for what is never started', () => {
    expect(spokenFile(fileResult(row(), 1))).toBe('Budget.xlsx, File, in ~\\Documents\\Finance');
    expect(spokenFile(fileResult(row({ name: 'Reports', folder: true, ext: '', place: '~' }), 1))).toBe('Reports, Folder, in ~');
    expect(spokenFile(fileResult(row({ name: 'setup.exe', runs: true, ext: 'exe' }), 1))).toBe(
      `setup.exe, File, in ~\\Documents\\Finance. ${t('search.files.revealSpoken')}`,
    );
    expect(spokenFile(fileResult(row({ place: '' }), 1))).toBe('Budget.xlsx, File');
    // A name with an override is read without it.
    expect(spokenFile(fileResult(row({ name: 'a\u202Eb.exe' }), 1))).toBe('a\ufffdb.exe, File, in ~\\Documents\\Finance');
  });

  it('has a sentence for every note it draws a line for, and none for the rest', () => {
    for (const note of ['busy', 'slow', 'unavailable', 'failed'] as const) {
      const key = noteKey(note)!;
      expect(t(key).length).toBeGreaterThan(10);
    }
    expect(noteKey(null)).toBeNull();
  });

  it('reads the four words open_file rejects with, in a message or as plain text, and takes anything else for a failure', () => {
    expect(openProblem('stale')).toBe('stale');
    expect(openProblem(new Error('gone'))).toBe('gone');
    expect(openProblem(' off ')).toBe('off');
    expect(openProblem('failed')).toBe('failed');
    expect(openProblem(new Error('something else'))).toBe('failed');
    expect(openProblem(undefined)).toBe('failed');
  });
});

describe('whether an answer about files is still to come', () => {
  it('is awaited from the text typed until its answer is taken, and not when none would be asked for', () => {
    // One character, or the setting off, or a file search that is not there: nothing is asked, so nothing is awaited.
    expect(awaiting(newFeed(), 'b', true)).toBe(false);
    expect(awaiting(newFeed(), 'budget', false)).toBe(false);
    const gone = answered({ ...newFeed(), ask: 1 }, answer({ query: 'bud', hits: [], set: 0, note: 'unavailable' }), 'bud');
    expect(awaiting(typed(gone), 'budget', true)).toBe(false);
    // Typed, and asked: awaited, also in the pause before the request is made.
    const feed = newFeed();
    expect(awaiting(feed, 'bud', true)).toBe(true);
    const asked = due(feed, 'bud', true)!;
    expect(awaiting(asked.feed, 'bud', true)).toBe(true);
    // The answer, with rows, with a note or with nothing, ends the wait; the next letter begins it again.
    for (const one of [answer(), answer({ hits: [], set: 0, note: 'slow' }), answer({ hits: [], set: 0 }), answer({ hits: [], set: 0, note: 'off' })]) {
      const taken = answered(asked.feed, one, 'bud');
      expect(taken.settled).toBe(true);
      expect(awaiting(taken, 'bud', true)).toBe(false);
      expect(awaiting(typed(taken), 'budg', true)).toBe(true);
    }
  });

  it('is not ended by an answer that is not taken, nor by an answer to an older text', () => {
    const asked = due(newFeed(), 'bud', true)!;
    expect(answered(asked.feed, answer({ query: 'budg' }), 'bud').settled).toBe(false);
    expect(answered(asked.feed, answer({ ask: 0 }), 'bud').settled).toBe(false);
    const again = typed(answered(asked.feed, answer({ hits: [], set: 0 }), 'bud'));
    expect(again.settled).toBe(false);
    // Hiding or showing Search begins afresh.
    expect(reset(answered(asked.feed, answer({ hits: [], set: 0 }), 'bud')).settled).toBe(false);
  });

  it('is ended for a request that the core refused, and only for that request', () => {
    const asked = due(newFeed(), 'bud', true)!;
    const refusedOne = refused(asked.feed, asked.ask);
    expect(awaiting(refusedOne, 'bud', true)).toBe(false);
    expect(refused(asked.feed, asked.ask + 1)).toBe(asked.feed);
    expect(refused(asked.feed, asked.ask - 1)).toBe(asked.feed);
    // A newer request has been made since: the refusal of the old one says nothing of it.
    const newer = due(asked.feed, 'budg', true)!;
    expect(refused(newer.feed, asked.ask)).toBe(newer.feed);
  });
});
