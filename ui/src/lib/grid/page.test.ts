import { describe, expect, it } from 'vitest';
import type { Tile } from './arrange';
import { firstInView, pageOfApp } from './page';

const app = (key: string): Tile => ({ kind: 'app', key, name: key.toUpperCase() });
const folder = (key: string, ...inside: string[]): Tile => ({ kind: 'folder', key, name: key, apps: inside.map(app) as Extract<Tile, { kind: 'app' }>[] });
// Three to a page: `a b c | [f: x y] d e | g`
const tiles = [app('a'), app('b'), app('c'), folder('f', 'x', 'y'), app('d'), app('e'), app('g')];

describe('the page that the person left', () => {
  it('is told by the app that was first in view', () => {
    expect(firstInView(tiles, 0, 3)).toBe('a');
    expect(firstInView(tiles, 1, 3)).toBe('x');
    expect(firstInView(tiles, 2, 3)).toBe('g');
  });

  it('is nothing for a page that is not there, or for no tiles', () => {
    expect(firstInView(tiles, 3, 3)).toBeNull();
    expect(firstInView([], 0, 3)).toBeNull();
    expect(firstInView([folder('empty')], 0, 3)).toBeNull();
    // Odd numbers do not break it.
    expect(firstInView(tiles, -2, 3)).toBe('a');
    expect(firstInView(tiles, 1, 0)).toBe('b');
  });

  it('is found again by that app, in whatever shape the pages have by then', () => {
    expect(pageOfApp(tiles, 'x', 3)).toBe(1);
    expect(pageOfApp(tiles, 'g', 3)).toBe(2);
    // With more to a page it is on the first, with fewer further on.
    expect(pageOfApp(tiles, 'g', 10)).toBe(0);
    expect(pageOfApp(tiles, 'g', 2)).toBe(3);
    expect(pageOfApp(tiles, 'x', 2)).toBe(1);
    // The folder itself is a place too.
    expect(pageOfApp(tiles, 'f', 3)).toBe(1);
  });

  it('is the first page for an app that is not there any more', () => {
    expect(pageOfApp(tiles, 'gone', 3)).toBe(0);
    expect(pageOfApp([], 'a', 3)).toBe(0);
    expect(pageOfApp(tiles, 'g', 0)).toBe(6);
  });
});
