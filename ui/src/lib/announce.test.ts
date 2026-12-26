import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ANNOUNCE_DELAY, SAY_AGAIN, createAnnouncer, gridWords, matchesText, searchWords } from './announce';

describe('matchesText', () => {
  it('says there are no results', () => {
    expect(matchesText(0, undefined, searchWords)).toBe('No results');
    expect(matchesText(0, 'Notes', searchWords)).toBe('No results');
  });

  it('says one result in the singular, with the best match', () => {
    expect(matchesText(1, 'Notes', searchWords)).toBe('1 result. Best match: Notes');
  });

  it('says how many, with the best match', () => {
    expect(matchesText(5, 'Notes', searchWords)).toBe('5 results. Best match: Notes');
  });

  it('leaves the best match out when there is none to name', () => {
    expect(matchesText(3, undefined, searchWords)).toBe('3 results');
    expect(matchesText(1, undefined, searchWords)).toBe('1 result');
  });

  it('uses the App Grid words for the grid', () => {
    expect(matchesText(0, undefined, gridWords)).toBe('No results');
    expect(matchesText(1, 'Mail', gridWords)).toBe('1 app. Best match: Mail');
    expect(matchesText(12, 'Mail', gridWords)).toBe('12 apps. Best match: Mail');
  });

  it('keeps a name that looks like a placeholder as it is', () => {
    expect(matchesText(2, '{count} Notes', searchWords)).toBe('2 results. Best match: {count} Notes');
  });
});

describe('createAnnouncer', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('waits for typing to pause before it says anything', () => {
    const said: string[] = [];
    const a = createAnnouncer((text) => said.push(text));
    a.later('2 results');
    vi.advanceTimersByTime(ANNOUNCE_DELAY - 1);
    expect(said).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(said).toEqual(['2 results']);
  });

  it('says only the newest text when several come before the pause ends', () => {
    const said: string[] = [];
    const a = createAnnouncer((text) => said.push(text), 100);
    a.later('9 results');
    vi.advanceTimersByTime(60);
    a.later('4 results');
    vi.advanceTimersByTime(60);
    a.later('1 result');
    vi.advanceTimersByTime(99);
    expect(said).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(said).toEqual(['1 result']);
  });

  it('says a message at once and drops the count that was waiting', () => {
    const said: string[] = [];
    const a = createAnnouncer((text) => said.push(text), 100);
    a.later('9 results');
    a.now('Page 2 of 3');
    expect(said).toEqual(['Page 2 of 3']);
    vi.advanceTimersByTime(1000);
    expect(said).toEqual(['Page 2 of 3']);
  });

  it('clears the line at once with an empty text', () => {
    const said: string[] = [];
    const a = createAnnouncer((text) => said.push(text), 100);
    a.later('9 results');
    vi.advanceTimersByTime(100);
    a.now('');
    expect(said).toEqual(['9 results', '']);
  });

  it('says the same words again when the same thing is done again, with nothing in the line for a moment', () => {
    const said: string[] = [];
    const a = createAnnouncer((text) => said.push(text), 100);
    a.now('Undone');
    a.now('Undone');
    expect(said).toEqual(['Undone', '']);
    vi.advanceTimersByTime(SAY_AGAIN);
    expect(said).toEqual(['Undone', '', 'Undone']);
    // A third time in the middle of the empty moment is one more only.
    a.now('Undone');
    a.now('Undone');
    vi.advanceTimersByTime(1000);
    expect(said.slice(3)).toEqual(['', 'Undone']);
    // The same count twice after typing is not said twice: there it is the page that says when the words are new.
    a.later('3 results');
    vi.advanceTimersByTime(100);
    a.now('');
    a.now('');
    vi.advanceTimersByTime(1000);
    expect(said.slice(5)).toEqual(['3 results', '', '']);
  });

  it('drops the words that were to be said again when something newer comes, or when it is cancelled', () => {
    const said: string[] = [];
    const a = createAnnouncer((text) => said.push(text), 100);
    a.now('Undone');
    a.now('Undone');
    a.now('Sorted by name');
    vi.advanceTimersByTime(1000);
    expect(said).toEqual(['Undone', '', 'Sorted by name']);
    // Two different things done within that moment are both said; what was to be said again is not said after them.
    said.length = 0;
    a.now('Sorted by name');
    a.now('Undone');
    a.now('Page 2 of 3');
    vi.advanceTimersByTime(1000);
    expect(said).toEqual(['', 'Undone', 'Page 2 of 3']);
    // The count after typing wins as well, after its own pause.
    said.length = 0;
    a.now('Page 2 of 3');
    a.later('4 results');
    vi.advanceTimersByTime(1000);
    expect(said).toEqual(['', '4 results']);
    said.length = 0;
    a.now('Sorted by name');
    a.now('Sorted by name');
    a.cancel();
    vi.advanceTimersByTime(1000);
    expect(said).toEqual(['Sorted by name', '']);
  });

  it('says nothing after it is cancelled', () => {
    const said: string[] = [];
    const a = createAnnouncer((text) => said.push(text), 100);
    a.later('9 results');
    a.cancel();
    vi.advanceTimersByTime(1000);
    expect(said).toEqual([]);
    a.later('again');
    vi.advanceTimersByTime(100);
    expect(said).toEqual(['again']);
  });
});
