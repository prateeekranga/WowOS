import { describe, expect, it } from 'vitest';
import type { AppEntry, GridItem } from '../types';
import { entriesOf, gather, isByName, namesOf, put, rename, sortByName, spotAt, tilesOf, toKeep, ungroup, type Entry, type Tile } from './arrange';

const app = (id: string, name = id.toUpperCase()): AppEntry => ({ id, name });
const APPS = ['a', 'b', 'c', 'd', 'e'].map((id) => app(id));
const NAMES = namesOf(APPS);

/** `a [Work: b c] d`: what is drawn, in a line. */
const drawn = (tiles: readonly Tile[]): string => tiles.map((tile) => (tile.kind === 'app' ? tile.key : `[${tile.name}: ${tile.apps.map((one) => one.key).join(' ')}]`)).join(' ');
const shown = (entries: readonly Entry[], names = NAMES): string => drawn(tilesOf(entries, names));
/** The key of the first folder with this name. */
const keyOf = (entries: readonly Entry[], name: string): string => {
  for (const entry of entries) if (typeof entry !== 'string' && entry.name === name) return entry.key;
  throw new Error(`no folder ${name}`);
};
const work: GridItem = { name: 'Work', apps: ['b', 'c'] };

describe('what was kept, and the apps that are installed', () => {
  it('has all apps in the order in which they are told while nothing is arranged', () => {
    expect(shown(entriesOf([], APPS))).toBe('a b c d e');
  });

  it('has them by name as people sort, in whatever order it is told of them', () => {
    // By their letters alone "Zip" would come before "apple", "é" after "z" and 10 before 9.
    const given = [app('zip', 'Zip'), app('ten', 'Paper 10'), app('nine', 'Paper 9'), app('apple', 'apple'), app('eclair', 'Éclair'), app('echo', 'Echo')];
    const names = namesOf(given);
    const entries = entriesOf([], given);
    expect(shown(entries, names)).toBe('apple echo eclair nine ten zip');
    expect(isByName(entries, names)).toBe(true);
    expect(toKeep(entries, names)).toEqual([]);
  });

  it('keeps the order that the person made, and puts a new app at the end', () => {
    expect(shown(entriesOf(['d', 'a', 'b', 'c'], APPS))).toBe('d a b c e');
    expect(shown(entriesOf(['d', work, 'a'], APPS))).toBe('d [Work: b c] a e');
  });

  it('puts a new app where its name belongs while everything is by name', () => {
    const names = [app('a'), app('b'), app('m', 'Mail'), app('z', 'Zip')];
    const entries = entriesOf(['a', { name: 'Kitchen', apps: ['b'] }, 'z'], names);
    expect(shown(entries, namesOf(names))).toBe('a [Kitchen: b] m z');
  });

  it('does not show an app that is not installed, and has it at its place when it is back', () => {
    const kept: GridItem[] = ['d', 'gone', { name: 'Work', apps: ['b', 'away', 'c'] }, 'a', 'e'];
    const entries = entriesOf(kept, APPS);
    expect(shown(entries)).toBe('d [Work: b c] a e');
    // Something else was moved meanwhile.
    const moved = put(entries, 'e', { within: null, before: 'd' });
    expect(toKeep(moved, NAMES)).toEqual(['e', 'd', 'gone', { name: 'Work', apps: ['b', 'away', 'c'] }, 'a']);
    const back = [...APPS, app('gone'), app('away')];
    expect(shown(entriesOf(toKeep(moved, NAMES), back), namesOf(back))).toBe('e d gone [Work: b away c] a');
  });

  it('leaves the folders of this page the same ones when apps come or go', () => {
    const entries = entriesOf(['a', work, 'd'], APPS.slice(0, 4));
    const more = entriesOf(entries, APPS);
    expect(shown(more)).toBe('a [Work: b c] d e');
    expect(keyOf(more, 'Work')).toBe(keyOf(entries, 'Work'));
  });

  it('does not show a folder of which no app is installed, and keeps it', () => {
    const entries = entriesOf(['b', { name: 'Games', apps: ['x', 'y'] }, 'a', 'c', 'd', 'e'], APPS);
    expect(shown(entries)).toBe('b a c d e');
    expect(toKeep(entries, NAMES)[1]).toEqual({ name: 'Games', apps: ['x', 'y'] });
  });

  it('gives a folder without a name the usual one', () => {
    expect(shown(entriesOf([{ name: ' ', apps: ['a'] }, 'b', 'c', 'd', 'e'], APPS))).toBe('[Folder: a] b c d e');
  });

  it('keeps nothing while the grid is as it would be by itself', () => {
    expect(toKeep(entriesOf([], APPS), NAMES)).toEqual([]);
    const moved = put(entriesOf([], APPS), 'e', { within: null, before: 'a' });
    expect(toKeep(moved, NAMES)).toEqual(['e', 'a', 'b', 'c', 'd']);
    expect(toKeep(put(moved, 'e', { within: null, before: null }), NAMES)).toEqual([]);
    // A folder is always worth keeping.
    expect(toKeep(entriesOf(['a', { name: 'B', apps: ['b'] }, 'c', 'd', 'e'], APPS), NAMES)).toHaveLength(5);
  });
});

describe('moving', () => {
  const entries = entriesOf(['a', work, 'd', 'e'], APPS);
  const folder = keyOf(entries, 'Work');

  it('puts an app in front of another, or at the end', () => {
    expect(shown(put(entries, 'e', { within: null, before: 'a' }))).toBe('e a [Work: b c] d');
    expect(shown(put(entries, 'a', { within: null, before: null }))).toBe('[Work: b c] d e a');
    expect(shown(put(entries, 'e', { within: null, before: folder }))).toBe('a e [Work: b c] d');
  });

  it('moves a folder with all that is in it', () => {
    expect(shown(put(entries, folder, { within: null, before: 'a' }))).toBe('[Work: b c] a d e');
    expect(shown(put(entries, folder, { within: null, before: null }))).toBe('a d e [Work: b c]');
  });

  it('takes an app into a folder, moves it there, and takes it out again', () => {
    const inside = put(entries, 'e', { within: folder, before: 'c' });
    expect(shown(inside)).toBe('a [Work: b e c] d');
    expect(shown(put(inside, 'b', { within: folder, before: null }))).toBe('a [Work: e c b] d');
    expect(shown(put(inside, 'b', { within: null, before: 'd' }))).toBe('a [Work: e c] b d');
  });

  it('lets a folder go with its last app', () => {
    const one = put(entries, 'b', { within: null, before: null });
    expect(shown(one)).toBe('a [Work: c] d e b');
    expect(shown(put(one, 'c', { within: null, before: 'a' }))).toBe('c a d e b');
  });

  it('changes nothing when something cannot be done', () => {
    for (const to of [{ within: 'nowhere', before: null }, { within: null, before: 'd' }]) {
      expect(shown(put(entries, to.before === 'd' ? 'd' : 'a', to))).toBe('a [Work: b c] d e');
    }
    expect(shown(put(entries, folder, { within: folder, before: null }))).toBe('a [Work: b c] d e');
    expect(shown(put(entries, 'nobody', { within: null, before: 'a' }))).toBe('a [Work: b c] d e');
  });

  it('puts what goes in front of something that has gone at the end', () => {
    expect(shown(put(entries, 'a', { within: null, before: 'gone' }))).toBe('[Work: b c] d e a');
  });

  it('finds the spot for a place among those that can be seen', () => {
    const tiles = tilesOf(entries, NAMES);
    expect(shown(put(entries, 'e', spotAt(tiles, 'e', 0, null)))).toBe('e a [Work: b c] d');
    expect(shown(put(entries, 'a', spotAt(tiles, 'a', 1, null)))).toBe('[Work: b c] a d e');
    expect(shown(put(entries, 'a', spotAt(tiles, 'a', 3, null)))).toBe('[Work: b c] d e a');
    // Where it is.
    expect(shown(put(entries, 'd', spotAt(tiles, 'd', 2, null)))).toBe('a [Work: b c] d e');
  });
});

describe('folders', () => {
  it('are made of two apps, at the place of the one that was there', () => {
    const { entries, key } = gather(entriesOf([], APPS), 'a', 'd', 'New');
    expect(shown(entries)).toBe('b c [New: d a] e');
    expect(key).toBe(keyOf(entries, 'New'));
    expect(shown(gather(entriesOf([], APPS), 'e', 'b', 'New').entries)).toBe('a [New: b e] c d');
  });

  it('can be made of one app, or with one from another folder', () => {
    expect(shown(gather(entriesOf([], APPS), 'c', 'c', 'New').entries)).toBe('a b [New: c] d e');
    const before = entriesOf(['a', { name: 'Work', apps: ['b'] }, 'c', 'd', 'e'], APPS);
    expect(shown(gather(before, 'b', 'c', 'New').entries), 'the other one had no more').toBe('a [New: c b] d e');
  });

  it('are not made of what is in a folder already', () => {
    const before = entriesOf(['a', work, 'd', 'e'], APPS);
    expect(gather(before, 'a', 'b', 'New')).toEqual({ entries: before, key: null });
  });

  it('can have the same name and are still two', () => {
    const before = entriesOf([{ name: 'Work', apps: ['a'] }, { name: 'Work', apps: ['b'] }, 'c', 'd', 'e'], APPS);
    const [first, second] = before as { key: string }[];
    expect(first!.key).not.toBe(second!.key);
    expect(shown(rename(before, second!.key, ' Play '))).toBe('[Work: a] [Play: b] c d e');
    expect(shown(rename(before, second!.key, '  ')), 'none is no name').toBe('[Work: a] [Work: b] c d e');
  });

  it('give their place to their apps when they are taken apart', () => {
    const before = entriesOf(['a', work, 'd', 'e'], APPS);
    expect(shown(ungroup(before, keyOf(before, 'Work')))).toBe('a b c d e');
  });
});

describe('by name', () => {
  const names = namesOf([app('1', 'File 10'), app('2', 'file 9'), app('3', 'Écran'), app('4', 'Zebra'), app('5', 'Apple')]);

  it('sorts as people do, with the folders among the apps', () => {
    const entries = entriesOf(['4', '1', { name: 'Games', apps: ['5', '3'] }, '2'], []);
    const sorted = sortByName(entries, names);
    expect(shown(sorted, names)).toBe('2 1 [Games: 5 3] 4');
    expect(isByName(sorted, names)).toBe(true);
    expect(isByName(entries, names)).toBe(false);
  });

  it('sorts one folder and leaves the rest', () => {
    const entries = entriesOf(['4', { name: 'Games', apps: ['1', 'gone', '3', '5'] }, '2'], []);
    const sorted = sortByName(entries, names, keyOf(entries, 'Games'));
    expect(shown(sorted, names)).toBe('4 [Games: 5 3 1] 2');
    expect(toKeep(sorted, names)[1]).toEqual({ name: 'Games', apps: ['5', '3', '1', 'gone'] });
  });
});

describe('an app that is hidden from the grid', () => {
  // The page draws what its visible apps say and arranges with all of them: a hidden app is out of sight and keeps its place.
  const visible = namesOf(APPS.filter((one) => one.id !== 'c'));

  it('is not drawn, and is at its own place in a folder and between the others when it is shown again', () => {
    const entries = entriesOf(['d', work, 'a', 'e'], APPS);
    expect(drawn(tilesOf(entries, visible))).toBe('d [Work: b] a e');
    expect(drawn(tilesOf(entries, NAMES))).toBe('d [Work: b c] a e');
    // Something is moved while it is hidden, and it is kept with the others.
    const moved = put(entries, 'e', { within: null, before: 'd' });
    expect(toKeep(moved, NAMES)).toEqual(['e', 'd', { name: 'Work', apps: ['b', 'c'] }, 'a']);
    expect(shown(moved)).toBe('e d [Work: b c] a');
  });

  it('keeps its place when everything is sorted by name, as it would for any other app', () => {
    const entries = entriesOf(['e', 'c', 'a', 'd', 'b'], APPS);
    expect(shown(sortByName(entries, NAMES))).toBe('a b c d e');
    expect(drawn(tilesOf(sortByName(entries, NAMES), visible))).toBe('a b d e');
  });

  it('is found at the same place again after the grid was arranged in other shapes in between', () => {
    // The arrangement is a list of apps, whatever their number on a page: another shape cannot change it.
    const entries = entriesOf(['d', work, 'a', 'e'], APPS);
    const again = entriesOf(toKeep(entries, NAMES), APPS);
    expect(drawn(tilesOf(again, NAMES))).toBe(drawn(tilesOf(entries, NAMES)));
  });
});
