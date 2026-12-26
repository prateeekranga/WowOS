import { describe, expect, it } from 'vitest';
import { AROUND, ROW_GAP, TILE, hintOfNewest, newestShape, spokenNewest } from './newest';

/** How high the panel is with so many rows. */
const high = (rows: number) => AROUND + rows * TILE.height + (rows - 1) * ROW_GAP;

describe('newestShape', () => {
  it('puts the files in as few rows as it takes, all of about the same length', () => {
    const shapes = Array.from({ length: 16 }, (_, count) => newestShape(count, 2000));
    expect(shapes.map(({ columns }) => columns)).toEqual([3, 3, 3, 3, 4, 5, 3, 4, 4, 5, 5, 4, 4, 5, 5, 5]);
    expect(shapes.map(({ shown }) => shown)).toEqual(Array.from({ length: 16 }, (_, count) => Math.min(15, count)));
  });

  it('shows no more rows than fit above the icon', () => {
    expect(newestShape(15, high(3))).toEqual({ shown: 15, columns: 5 });
    expect(newestShape(15, high(3) - 1)).toEqual({ shown: 10, columns: 5 });
    expect(newestShape(15, high(2) - 1)).toEqual({ shown: 5, columns: 5 });
    // Twelve files in two rows are ten files.
    expect(newestShape(12, high(2))).toEqual({ shown: 10, columns: 5 });
    expect(newestShape(6, high(2) - 1)).toEqual({ shown: 5, columns: 5 });
  });

  it('shows one row where there is no room at all, and three when the core has not said how much there is', () => {
    expect(newestShape(15, 0)).toEqual({ shown: 5, columns: 5 });
    for (const unknown of [null, undefined, Number.NaN, Number.POSITIVE_INFINITY]) expect(newestShape(15, unknown).shown).toBe(15);
  });
});

describe('what is said about a file', () => {
  const file = (name: string, over = {}) => ({ name, folder: false, runs: false, ...over });

  it('names it and its kind to a screen reader, and says what Enter does with one that is never started', () => {
    expect(spokenNewest(file('Letter.pdf'))).toBe('Letter.pdf, File');
    expect(spokenNewest(file('Letters', { folder: true }))).toBe('Letters, Folder');
    expect(spokenNewest(file('setup.exe', { runs: true }))).toBe('setup.exe, File. Enter shows it in its folder');
  });

  it('has the whole name beside the pointer, and what a click does that cannot be seen', () => {
    expect(hintOfNewest(file('Letter.pdf'))).toBe('Letter.pdf\nCtrl+click shows it in its folder');
    expect(hintOfNewest(file('setup.exe', { runs: true }))).toBe('setup.exe\nA click shows it in its folder');
    expect(hintOfNewest(file('Letters', { folder: true }))).toBe('Letters');
  });

  it('does not let a name pretend to be another', () => {
    const trick = file('invoice\u202Etxt.exe', { runs: true });
    for (const text of [spokenNewest(trick), hintOfNewest(trick)]) expect(text).toContain('invoice\ufffdtxt.exe');
  });
});
