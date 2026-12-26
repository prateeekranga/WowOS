import { describe, expect, it } from 'vitest';
import { cleaned, dropped, lines, moved, sameList, stillLines, switchedBack, switchedOff, switchedOn, type Still } from './shown-list';

const usual = ['a', 'b', 'c', 'd', 'e'];

describe('cleaned', () => {
  it('keeps the person order and drops unknown words and repeats', () => {
    expect(cleaned(['d', 'x', 'a', 'd', 'b'], usual)).toEqual(['d', 'a', 'b']);
  });

  it('is empty for an empty list and for words that are all unknown', () => {
    expect(cleaned([], usual)).toEqual([]);
    expect(cleaned(['x', 'y'], usual)).toEqual([]);
  });

  it('does not change what it is given', () => {
    const given = ['d', 'x', 'a'];
    cleaned(given, usual);
    expect(given).toEqual(['d', 'x', 'a']);
  });
});

describe('lines', () => {
  it('draws the shown words in the person order, then the others in the usual order', () => {
    expect(lines(['d', 'a'], usual)).toEqual([
      { word: 'd', on: true },
      { word: 'a', on: true },
      { word: 'b', on: false },
      { word: 'c', on: false },
      { word: 'e', on: false },
    ]);
  });

  it('shows every word as off for an empty list, and as on for the whole list', () => {
    expect(lines([], usual).every((line) => !line.on)).toBe(true);
    expect(lines(['e', 'd', 'c', 'b', 'a'], usual).map((line) => line.word)).toEqual(['e', 'd', 'c', 'b', 'a']);
  });
});

describe('switchedOn', () => {
  it('puts a word behind the nearest shown word before it in the usual order', () => {
    expect(switchedOn(['e', 'a'], usual, 'c')).toEqual(['e', 'a', 'c']);
    expect(switchedOn(['a', 'b', 'e'], usual, 'd')).toEqual(['a', 'b', 'd', 'e']);
    expect(switchedOn(['e', 'b'], usual, 'd')).toEqual(['e', 'b', 'd']);
  });

  it('puts a word in front when no shown word comes before it', () => {
    expect(switchedOn(['e', 'c'], usual, 'a')).toEqual(['a', 'e', 'c']);
  });

  it('starts a list that was empty', () => {
    expect(switchedOn([], usual, 'c')).toEqual(['c']);
  });

  it('changes nothing for a word that is shown or unknown', () => {
    expect(switchedOn(['c', 'a'], usual, 'a')).toEqual(['c', 'a']);
    expect(switchedOn(['c', 'a'], usual, 'x')).toEqual(['c', 'a']);
  });
});

describe('switchedOff', () => {
  it('takes a word out and leaves the order of the rest', () => {
    expect(switchedOff(['d', 'a', 'b'], usual, 'a')).toEqual(['d', 'b']);
  });

  it('changes nothing for a word that is not shown', () => {
    expect(switchedOff(['d', 'a'], usual, 'b')).toEqual(['d', 'a']);
  });
});

describe('dropped and moved', () => {
  it('puts a word at a place counted among the shown words', () => {
    expect(dropped(['a', 'b', 'c'], usual, 'a', 2)).toEqual(['b', 'c', 'a']);
    expect(dropped(['a', 'b', 'c'], usual, 'c', 0)).toEqual(['c', 'a', 'b']);
    expect(dropped(['a', 'b', 'c'], usual, 'b', 1)).toEqual(['a', 'b', 'c']);
  });

  it('holds a place that is out of range inside the list', () => {
    expect(dropped(['a', 'b', 'c'], usual, 'a', 99)).toEqual(['b', 'c', 'a']);
    expect(dropped(['a', 'b', 'c'], usual, 'c', -4)).toEqual(['c', 'a', 'b']);
    expect(dropped(['a', 'b', 'c'], usual, 'c', Number.NaN)).toEqual(['c', 'a', 'b']);
  });

  it('moves a word one place up or down, and stays at either end', () => {
    expect(moved(['a', 'b', 'c'], usual, 'b', -1)).toEqual(['b', 'a', 'c']);
    expect(moved(['a', 'b', 'c'], usual, 'b', 1)).toEqual(['a', 'c', 'b']);
    expect(moved(['a', 'b', 'c'], usual, 'a', -1)).toEqual(['a', 'b', 'c']);
    expect(moved(['a', 'b', 'c'], usual, 'c', 1)).toEqual(['a', 'b', 'c']);
  });

  it('changes nothing for a word that is not shown', () => {
    expect(dropped(['a', 'b'], usual, 'c', 0)).toEqual(['a', 'b']);
    expect(moved(['a', 'b'], usual, 'c', 1)).toEqual(['a', 'b']);
  });

  it('keeps every word once whatever is asked', () => {
    for (const word of ['a', 'b', 'c']) {
      for (let to = -2; to < 6; to++) {
        expect([...dropped(['a', 'b', 'c'], usual, word, to)].sort()).toEqual(['a', 'b', 'c']);
      }
    }
  });
});

describe('sameList', () => {
  it('compares words and order', () => {
    expect(sameList(['a', 'b'], ['a', 'b'])).toBe(true);
    expect(sameList(['a', 'b'], ['b', 'a'])).toBe(false);
    expect(sameList(['a'], ['a', 'b'])).toBe(false);
  });
});

describe('a list that keeps still while lines are switched', () => {
  /** The list as it is drawn for `shown`, at the moment the first line is switched. */
  const drawn = (shown: string[]): Still => ({ order: lines(shown, usual).map((line) => line.word), on: shown });
  const words = (still: Still | null, shown: string[]) => stillLines(still, shown, usual).map((line) => (line.on ? line.word : `(${line.word})`)).join(' ');

  it('leaves every line where it was drawn, on or off, so that a second click at the same place meets the same line', () => {
    const still = drawn(['d', 'b', 'a']);
    expect(words(still, ['d', 'b', 'a'])).toBe('d b a (c) (e)');
    expect(words(still, switchedOff(['d', 'b', 'a'], usual, 'd'))).toBe('(d) b a (c) (e)');
    expect(words(still, ['d', 'b', 'a', 'c'])).toBe('d b a c (e)');
    expect(words(null, ['b', 'a']), 'and once it is let go, each goes to its place').toBe('b a (c) (d) (e)');
  });

  it('puts a line that is switched off and on again back to where the person had it', () => {
    const shown = ['d', 'b', 'a'];
    for (const word of shown) expect(switchedBack(drawn(shown), switchedOff(shown, usual, word), usual, word)).toEqual(shown);
    // All of them off and on again, in any order.
    for (const order of [['d', 'b', 'a'], ['a', 'b', 'd'], ['b', 'd', 'a']]) {
      expect(order.reduce<string[]>((now, word) => switchedBack(drawn(shown), now, usual, word), [])).toEqual(shown);
    }
  });

  it('puts a line that was off where it goes at any other time', () => {
    expect(switchedBack(drawn(['a', 'b', 'e']), ['a', 'b', 'e'], usual, 'd')).toEqual(switchedOn(['a', 'b', 'e'], usual, 'd'));
  });

  it('keeps nothing when the words to choose from are others than when it was drawn', () => {
    expect(stillLines({ order: ['a', 'b'], on: ['a'] }, ['c'], usual)).toEqual(lines(['c'], usual));
    expect(stillLines({ order: ['a', 'b', 'c', 'd', 'x'], on: ['a'] }, ['c'], usual)).toEqual(lines(['c'], usual));
  });
});
