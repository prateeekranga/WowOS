import { describe, expect, it } from 'vitest';
import type { FileRow } from '../types';
import { answered, due, newFeed, reset, typed, type FileFeed } from './files';
import { AIM_TIME, chosenIndex, chosenKey, defaultKey, meant, point, pointerMoved, settle, shifted, stands, step, type Pick, type Row, type Shift } from './selection';
import { searchParts, type Result, type SearchContext } from './sources';

const rows = (...specs: string[]): Row[] => specs.map((spec) => ({ key: spec, kind: spec.startsWith('file:') ? 'file' : spec.split(':')[0]! }));

describe('defaultKey', () => {
  it('is the first row that is not a file, wherever the files stand', () => {
    expect(defaultKey(rows('app:a', 'app:b', 'file:1:0', 'web'), 't')).toBe('app:a');
    expect(defaultKey(rows('file:1:0', 'file:1:1', 'web'), 't')).toBe('web');
    expect(defaultKey(rows('file:1:0', 'file:1:1', 'address', 'web'), 't')).toBe('address');
  });

  it('is null when only files are left, so that Enter opens no file by itself, and null for nothing', () => {
    expect(defaultKey(rows('file:1:0'), 't')).toBeNull();
    expect(defaultKey(rows('file:1:0', 'file:1:1'), 't')).toBeNull();
    expect(defaultKey([], 't')).toBeNull();
  });

  it('is null while nothing is typed: the rows are then what is opened often, and none of them is for a stray Enter', () => {
    expect(defaultKey(rows('app:a', 'app:b'), '')).toBeNull();
    expect(defaultKey(rows('app:a', 'app:b'), '   ')).toBeNull();
  });
});

describe('chosenKey and chosenIndex', () => {
  const list = rows('app:a', 'app:b', 'file:1:0', 'file:1:1', 'web');

  it('is the default until something was chosen', () => {
    expect(chosenKey(list, null, 'no')).toBe('app:a');
    expect(chosenIndex(list, null, 'no')).toBe(0);
  });

  it('is what was chosen, found by its key wherever it stands now', () => {
    const pick: Pick = { text: 'no', key: 'web' };
    expect(chosenIndex(list, pick, 'no')).toBe(4);
    // The same choice when the files are gone: the key is the same, the position is not.
    expect(chosenIndex(rows('app:a', 'app:b', 'web'), pick, 'no')).toBe(2);
  });

  it('forgets a choice made for other text', () => {
    expect(chosenKey(list, { text: 'no', key: 'app:b' }, 'not')).toBe('app:a');
  });

  it('goes back to the default when the chosen row is gone, and never to the row that took its place', () => {
    const pick: Pick = { text: 'no', key: 'file:1:0' };
    // The files were replaced by a note, by nothing, or by the files of another list.
    expect(chosenKey(rows('app:a', 'app:b', 'web'), pick, 'no')).toBe('app:a');
    expect(chosenKey(rows('app:a', 'app:b', 'file:2:0', 'web'), pick, 'no')).toBe('app:a');
    expect(chosenIndex([], pick, 'no')).toBe(-1);
  });
});

describe('settle', () => {
  const list = rows('app:a', 'file:1:0', 'web');

  it('keeps the same pick while its row is there, so that nothing is drawn again', () => {
    const pick: Pick = { text: 'x', key: 'web' };
    expect(settle(list, pick, 'x')).toBe(pick);
  });

  it('makes a pick for the default when there is none, or when its row went, and then keeps that one', () => {
    const first = settle(list, null, 'x');
    expect(first).toEqual({ text: 'x', key: 'app:a' });
    expect(settle(list, first, 'x')).toBe(first);
    const gone = settle(rows('app:b', 'web'), { text: 'x', key: 'file:1:0' }, 'x');
    expect(gone).toEqual({ text: 'x', key: 'app:b' });
    // The row that went comes back: the choice does not jump back to it.
    expect(chosenKey(rows('app:b', 'file:1:0', 'web'), gone, 'x')).toBe('app:b');
  });

  it('is nothing for an empty list', () => {
    expect(settle([], { text: 'x', key: 'web' }, 'x')).toBeNull();
  });
});

describe('step and point', () => {
  const list = rows('app:a', 'app:b', 'file:1:0', 'web');

  it('goes down and up by key, and round at the ends', () => {
    let pick: Pick | null = null;
    const keys: (string | null)[] = [];
    for (let i = 0; i < 5; i++) {
      pick = step(list, pick, 't', 1);
      keys.push(chosenKey(list, pick, 't'));
    }
    expect(keys).toEqual(['app:b', 'file:1:0', 'web', 'app:a', 'app:b']);
    expect(chosenKey(list, step(list, null, 't', -1), 't')).toBe('web');
  });

  it('goes on from the default, which is the first row that is not a file', () => {
    const files = rows('file:1:0', 'file:1:1', 'web');
    // The default is the web row at the end: down goes round to the first file, up to the file before it.
    expect(chosenKey(files, step(files, null, 't', 1), 't')).toBe('file:1:0');
    expect(chosenKey(files, step(files, null, 't', -1), 't')).toBe('file:1:1');
  });

  it('takes the first row with the first Down and the last with the first Up where nothing is chosen', () => {
    const only = rows('file:1:0', 'file:1:1', 'file:1:2');
    expect(chosenKey(only, null, 't')).toBeNull();
    expect(chosenKey(only, step(only, null, 't', 1), 't')).toBe('file:1:0');
    expect(chosenKey(only, step(only, null, 't', -1), 't')).toBe('file:1:2');
    // The second key goes on from there, and round at the ends.
    const first = step(only, null, 't', 1);
    expect(chosenKey(only, step(only, first, 't', 1), 't')).toBe('file:1:1');
    expect(chosenKey(only, step(only, first, 't', -1), 't')).toBe('file:1:2');
    // The same for the rows that are shown while nothing is typed.
    const often = rows('app:a', 'app:b', 'app:c');
    expect(chosenKey(often, step(often, null, '', 1), '')).toBe('app:a');
    expect(chosenKey(often, step(often, null, '', -1), '')).toBe('app:c');
  });

  it('has nothing to step through in an empty list, and ignores a position that is no row', () => {
    expect(step([], null, 't', 1)).toBeNull();
    expect(point(list, 9, 't')).toBeNull();
    expect(point(list, -1, 't')).toBeNull();
    expect(point(list, 1.5, 't')).toBeNull();
    expect(point(list, 2, 't')).toEqual({ text: 't', key: 'file:1:0' });
  });

  it('counts a pointer event as a move only when the pointer is somewhere else than it was seen before', () => {
    // The first event says where the pointer is: Search may have opened under a pointer at rest.
    expect(pointerMoved(null, 5, 5)).toBe(false);
    expect(pointerMoved({ x: 5, y: 5 }, 5, 5)).toBe(false);
    expect(pointerMoved({ x: 5, y: 5 }, 6, 5)).toBe(true);
    expect(pointerMoved({ x: 5, y: 5 }, 5, 4)).toBe(true);
  });
});

describe('a click on a row that has just moved', () => {
  const never: Shift = { from: 0, at: -Infinity };
  const before = rows('app:a', 'address', 'web');
  const after = rows('app:a', 'file:1:0', 'file:1:1', 'address', 'web');

  it('is not meant for the row when files came in under it, and is once the person can have seen them', () => {
    const shift = shifted(stands(before, -1), stands(after, 1), never, 1000);
    expect(shift).toEqual({ from: 1, at: 1000 });
    // The press was aimed at the address, and the first file stands there now.
    expect(meant(1, shift, 1000)).toBe(false);
    expect(meant(1, shift, 1000 + AIM_TIME - 1)).toBe(false);
    expect(meant(1, shift, 1000 + AIM_TIME)).toBe(true);
    // The rows further down moved too; the row above the files did not.
    expect(meant(4, shift, 1100)).toBe(false);
    expect(meant(0, shift, 1000)).toBe(true);
    // A click that was made before the change and is only heard after it.
    expect(meant(1, shift, 990)).toBe(false);
  });

  it('counts the line over the files or in their place: what stands under it has moved although its number is the same', () => {
    const shift = shifted(stands(before, -1), stands(before, 1), never, 50);
    expect(shift).toEqual({ from: 1, at: 50 });
    expect(shifted(stands(before, 1), stands(before, -1), never, 60).from).toBe(1);
  });

  it('leaves everything as it was when no row that is there now has moved', () => {
    const last: Shift = { from: 2, at: 10 };
    expect(shifted(stands(after, 1), stands(after, 1), last, 99)).toBe(last);
    // Rows that went from the end moved nothing.
    expect(shifted(stands(before, -1), stands(before.slice(0, 2), -1), last, 99)).toBe(last);
    expect(shifted(stands(before, -1), [], last, 99)).toBe(last);
  });

  it('takes the files going away, another list of files, and a window that came or went, as moves too', () => {
    expect(shifted(stands(after, 1), stands(before, -1), never, 5).from).toBe(1);
    expect(shifted(stands(after, 1), stands(rows('app:a', 'file:2:0', 'file:2:1', 'address', 'web'), 1), never, 5).from).toBe(1);
    expect(shifted(stands(before, -1), stands(rows('app:a', 'window:7', 'address', 'web'), -1), never, 5).from).toBe(1);
    expect(shifted([], stands(before, -1), never, 5)).toEqual({ from: 0, at: 5 });
  });

  it('counts two changes close together from the higher place, and two far apart each for itself', () => {
    const first = shifted(stands(before, -1), stands(after, 1), never, 1000);
    const lower = stands([...after.slice(0, 4), { key: 'other', kind: 'other' }], 1);
    const second = shifted(stands(after, 1), lower, first, 1200);
    expect(second).toEqual({ from: 1, at: 1200 });
    expect(shifted(stands(after, 1), lower, first, 1000 + AIM_TIME)).toEqual({ from: 4, at: 1000 + AIM_TIME });
  });

  it('is meant for its row in a list that never changed', () => {
    expect(meant(3, never, 0)).toBe(true);
  });
});

// Every order of events, as the page lives them. The model below does what Search.svelte does, with the same functions and in the same
// order: the text changes (rows cleared), the pause ends (a request), an answer comes, a key is pressed, the list is drawn (the pick is settled).
// Enter takes the row the list shows as chosen at that moment.

const context = (over: Partial<SearchContext> = {}): SearchContext => ({
  apps: [
    { id: 'notes', name: 'Notes' },
    { id: 'notepad', name: 'Notepad' },
    { id: 'paint', name: 'Paint' },
  ],
  dock: [],
  engine: 'bing',
  theme: 'dark',
  locale: 'en-US',
  ...over,
});

const file = (row: number, name: string, over: Partial<FileRow> = {}): FileRow => ({
  row,
  name,
  place: '~\\Documents',
  path: `C:\\Users\\someone\\Documents\\${name}`,
  folder: false,
  modified: 1_700_000_000,
  ext: name.split('.').pop() ?? '',
  runs: false,
  icon: 'ext:txt',
  ...over,
});

class Page {
  constructor(private readonly over: Partial<SearchContext> = {}) {}
  text = '';
  feed: FileFeed = newFeed();
  pick: Pick | null = null;
  asks: { ask: number; query: string }[] = [];

  list(): Result[] {
    const { head, files, tail } = searchParts(this.text, context({ files: this.feed.rows, fileSet: this.feed.set, ...this.over }));
    return [...head, ...files, ...tail];
  }
  /** What the page does after every change: the list is read and the pick is settled. */
  private draw() {
    this.pick = settle(this.list(), this.pick, this.text);
  }
  type(text: string) {
    this.text = text;
    this.feed = typed(this.feed);
    this.draw();
  }
  pause() {
    const next = due(this.feed, this.text, true);
    if (next) {
      this.feed = next.feed;
      this.asks.push({ ask: next.ask, query: next.query });
    }
  }
  answer(ask: number, query: string, hits: FileRow[], over: Record<string, unknown> = {}) {
    this.feed = answered(this.feed, { ask, query, set: hits.length > 0 ? ask : 0, hits, note: null, ...over }, this.text);
    this.draw();
  }
  down() {
    this.pick = step(this.list(), this.pick, this.text, 1) ?? this.pick;
    this.draw();
  }
  hover(index: number) {
    this.pick = point(this.list(), index, this.text) ?? this.pick;
    this.draw();
  }
  hide() {
    this.feed = reset(this.feed);
    this.text = '';
    this.pick = null;
    this.draw();
  }
  /** The row Enter acts on now. */
  enter(): Result | undefined {
    const list = this.list();
    return list[chosenIndex(list, this.pick, this.text)];
  }
  /** What Enter would do, in a word: the key of the row. */
  target(): string | undefined {
    return this.enter()?.key;
  }
}

const three = [file(0, 'Notes.txt'), file(1, 'Notes from the trip.docx'), file(2, 'Notebook.md')];

describe('selection while file rows arrive', () => {
  it('keeps the web row when rows arrive before any key press, and nothing matched but the web', () => {
    const page = new Page();
    page.type('invoice');
    expect(page.target()).toBe('web');
    page.pause();
    page.answer(1, 'invoice', [file(0, 'invoice 1.pdf'), file(1, 'invoice 2.pdf')]);
    expect(page.list().map((r) => r.kind)).toEqual(['file', 'file', 'web']);
    // Enter, which a person types at once for a web search, still searches the web.
    expect(page.target()).toBe('web');
    expect(page.enter()?.run).toMatchObject({ do: 'uri' });
  });

  it('keeps the best match when rows arrive before any key press', () => {
    const page = new Page();
    page.type('note');
    expect(page.target()).toBe('app:notes');
    page.pause();
    page.answer(1, 'note', three);
    expect(page.target()).toBe('app:notes');
    expect(page.list().map((r) => r.kind)).toEqual(['app', 'app', 'file', 'file', 'file', 'web']);
  });

  it('keeps the row the arrow went to, which stays the same row although its position changes', () => {
    const page = new Page();
    page.type('note');
    page.down();
    expect(page.target()).toBe('app:notepad');
    page.pause();
    page.answer(1, 'note', three);
    expect(page.target()).toBe('app:notepad');
    page.down();
    page.down();
    expect(page.enter()?.kind).toBe('file');
  });

  it('keeps the last row, the web row, while the rows come in front of it', () => {
    const page = new Page();
    page.type('note');
    page.down();
    page.down();
    expect(page.target()).toBe('web');
    expect(chosenIndex(page.list(), page.pick, page.text)).toBe(2);
    page.pause();
    page.answer(1, 'note', three);
    expect(page.target()).toBe('web');
    expect(chosenIndex(page.list(), page.pick, page.text)).toBe(5);
  });

  it('keeps the row the pointer chose', () => {
    const page = new Page();
    page.type('note');
    page.hover(1);
    page.pause();
    page.answer(1, 'note', three);
    expect(page.target()).toBe('app:notepad');
  });

  it('does not hand the choice to a row of another list: a file chosen from one answer is not found in the next', () => {
    const page = new Page();
    page.type('note');
    page.pause();
    page.answer(1, 'note', three);
    page.down();
    page.down();
    expect(page.target()).toBe('file:1:0');
    // A second answer for the same text (the page asked again) is a new list: the row of the old one is not there any more.
    page.pause();
    page.answer(2, 'note', [file(0, 'Other.txt'), ...three.slice(1)]);
    // Its row is not the one the person chose, and the choice is not given to it: back to the best match.
    expect(page.target()).toBe('app:notes');
  });

  it('goes back to the best match, and not to a file or a neighbour, when an empty answer replaces the row that was chosen', () => {
    const page = new Page();
    page.type('note');
    page.pause();
    page.answer(1, 'note', three);
    page.down();
    page.down();
    page.down();
    expect(page.enter()?.kind).toBe('file');
    page.pause();
    page.answer(2, 'note', []);
    expect(page.list().map((r) => r.kind)).toEqual(['app', 'app', 'web']);
    expect(page.target()).toBe('app:notes');
    // And the rows coming back do not take the choice from the best match.
    page.pause();
    page.answer(3, 'note', three);
    expect(page.target()).toBe('app:notes');
  });

  it('goes back to the best match when a note replaces the rows', () => {
    const page = new Page();
    page.type('note');
    page.pause();
    page.answer(1, 'note', three);
    page.down();
    page.down();
    page.down();
    page.pause();
    page.answer(2, 'note', [], { note: 'slow', set: 0 });
    expect(page.feed.note).toBe('slow');
    expect(page.target()).toBe('app:notes');
  });

  it('drops an answer for older text: nothing changes', () => {
    const page = new Page();
    page.type('no');
    page.pause();
    page.type('not');
    // The answer for "no" comes after "not" was typed, before and after the pause for it.
    page.answer(1, 'no', three);
    expect(page.feed.rows).toEqual([]);
    page.pause();
    page.answer(1, 'no', three);
    expect(page.feed.rows).toEqual([]);
    expect(page.target()).toBe('app:notes');
    // The answer for "not" is taken.
    page.answer(2, 'not', three);
    expect(page.feed.rows).toHaveLength(3);
    expect(page.target()).toBe('app:notes');
  });

  it('drops an answer for the same text when it is for an older request', () => {
    const page = new Page();
    page.type('note');
    page.pause();
    page.type('notes');
    page.type('note');
    page.pause();
    // Request 1 was for the same text but is not the newest: only request 2 is believed.
    page.answer(1, 'note', three);
    expect(page.feed.rows).toEqual([]);
    page.answer(2, 'note', three.slice(0, 1), { set: 9 });
    expect(page.feed.rows).toHaveLength(1);
  });

  it('drops an answer that comes after Search was hidden and shown again, even for the same text', () => {
    const page = new Page();
    page.type('note');
    page.pause();
    page.hide();
    page.type('note');
    page.answer(1, 'note', three);
    expect(page.feed.rows).toEqual([]);
    expect(page.target()).toBe('app:notes');
    page.pause();
    expect(page.asks.at(-1)?.ask).toBe(3);
  });

  it('clears the rows the moment the text changes, so that a row for older text is never what Enter finds', () => {
    const page = new Page();
    page.type('note');
    page.pause();
    page.answer(1, 'note', three);
    page.down();
    page.down();
    page.down();
    expect(page.enter()?.kind).toBe('file');
    page.type('notep');
    expect(page.list().some((r) => r.kind === 'file')).toBe(false);
    expect(page.target()).toBe('app:notepad');
  });

  it('starts from the top again for new text, even when the row that was chosen is still in the list', () => {
    const page = new Page();
    page.type('note');
    page.down();
    page.down();
    expect(page.target()).toBe('web');
    // The web row is still there after the next letter, and Enter must not go on searching the web because of an arrow key for other text.
    page.type('notes');
    expect(page.list().some((r) => r.key === 'web')).toBe(true);
    expect(page.target()).toBe('app:notes');
    page.pause();
    page.answer(1, 'notes', [file(0, 'Notes.txt')]);
    expect(page.target()).toBe('app:notes');
  });

  it('never makes a file the default when the typed text matches nothing but files', () => {
    const page = new Page();
    page.type('zzz');
    page.pause();
    page.answer(1, 'zzz', three);
    expect(page.list().map((r) => r.kind)).toEqual(['file', 'file', 'file', 'web']);
    expect(page.enter()?.kind).toBe('web');
    expect(defaultKey(page.list(), 'zzz')).toBe('web');
  });

  it('does not let rows that arrive late move the choice at any moment of a typing session', () => {
    // A row of every kind at every moment: the key Enter would act on is the same before and after the files come.
    for (const downs of [0, 1, 2]) {
      const page = new Page();
      page.type('note');
      for (let i = 0; i < downs; i++) page.down();
      const before = page.target();
      page.pause();
      page.answer(1, 'note', three);
      expect(page.target(), `after ${downs} arrow keys`).toBe(before);
    }
  });
});

describe('selection with the web row off', () => {
  const off = { kinds: { web: false } };

  it('has no row for Enter to take when only files are left, and the first Down takes the first row', () => {
    const page = new Page(off);
    page.type('zzz');
    page.pause();
    page.answer(1, 'zzz', three);
    expect(page.list().map((r) => r.kind)).toEqual(['file', 'file', 'file']);
    expect(page.target()).toBeUndefined();
    expect(page.enter()).toBeUndefined();
    page.down();
    expect(page.target()).toBe('file:1:0');
    expect(page.enter()?.kind).toBe('file');
  });

  it('takes the last row for the first Up', () => {
    const page = new Page(off);
    page.type('zzz');
    page.pause();
    page.answer(1, 'zzz', three);
    page.pick = step(page.list(), page.pick, page.text, -1);
    expect(page.target()).toBe('file:1:2');
  });

  it('still takes the best match by itself when there is one, and does not let a file take the choice when files arrive', () => {
    const page = new Page(off);
    page.type('note');
    expect(page.target()).toBe('app:notes');
    page.pause();
    page.answer(1, 'note', three);
    expect(page.target()).toBe('app:notes');
  });

  it('chooses nothing again when the rows that were chosen are gone and only files are left', () => {
    const page = new Page(off);
    page.type('zzz');
    page.pause();
    page.answer(1, 'zzz', three);
    page.down();
    page.pause();
    page.answer(2, 'zzz', [file(0, 'Other.txt')]);
    expect(page.target()).toBeUndefined();
  });
});

describe('what the page asks', () => {
  it('asks once for the text after typing, not for a single character, and numbers its requests', () => {
    const page = new Page();
    page.type('n');
    page.pause();
    expect(page.asks).toEqual([]);
    page.type('no');
    page.pause();
    page.type('not');
    page.pause();
    expect(page.asks).toEqual([
      { ask: 1, query: 'no' },
      { ask: 2, query: 'not' },
    ]);
  });
});
