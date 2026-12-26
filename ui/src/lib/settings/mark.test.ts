import { describe, expect, it } from 'vitest';
import { entryOf } from './table';
import { MARK_WORDS, isMark, markChanges, markOf } from './mark';

describe('the word of the row for the way open apps are marked', () => {
  it('is None while the dock marks nothing, whichever way it marked before', () => {
    for (const mark of ['dot', 'dash', 'windows'] as const) expect(markOf({ showRunningDots: false, mark })).toBe('none');
  });

  it('is the way itself while the dock marks', () => {
    for (const mark of ['dot', 'dash', 'windows'] as const) expect(markOf({ showRunningDots: true, mark })).toBe(mark);
  });
});

describe('what a choice writes', () => {
  it('writes only the switch for None, so that the way that was chosen before comes back with the next choice', () => {
    expect(markChanges('none')).toEqual([{ path: 'dock.showRunningDots', value: false }]);
  });

  it('writes the switch and the way for each of the others, in one command', () => {
    for (const way of ['dot', 'dash', 'windows'] as const) {
      expect(markChanges(way)).toEqual([
        { path: 'dock.showRunningDots', value: true },
        { path: 'dock.mark', value: way },
      ]);
    }
  });

  it('writes only words that the table takes', () => {
    const words = entryOf('dock.mark')!.words!;
    for (const word of MARK_WORDS.filter((one) => one !== 'none')) expect(words).toContain(word);
  });
});

describe('the words of the row', () => {
  it('are None and then the three ways of the table, in the order of the table', () => {
    expect([...MARK_WORDS]).toEqual(['none', ...entryOf('dock.mark')!.words!]);
    expect(isMark('dash')).toBe(true);
    expect(isMark('none')).toBe(true);
    expect(isMark('ring')).toBe(false);
  });
});
