import { describe, expect, it } from 'vitest';
import { component } from '../settings/source';
import { wordsOf } from '../settings/table';
import { barShapes } from '../ui/shapes/bar';
import { en } from '../strings/en';
import { LOGOS, LOGO_GLYPH, OPENS_ACTION, OPENS_NAME } from './logo';

describe('the marks of the bar', () => {
  it('are the table`s six words, the arched window first', () => {
    expect([...LOGOS]).toEqual(wordsOf('bar.logo'));
    expect(Object.keys(LOGO_GLYPH)).toEqual([...LOGOS]);
    expect(LOGOS[0]).toBe('arch');
  });

  it('have a drawing each: the arch is `logo` as it has always been, and the other five are drawn in the file of the bar', () => {
    expect(LOGO_GLYPH.arch).toBe('logo');
    for (const mark of LOGOS.slice(1)) {
      expect(LOGO_GLYPH[mark]).toBe(mark);
      expect(Object.keys(barShapes), mark).toContain(mark);
    }
    // The file of the bar holds the five marks and the keyboard of the list in Settings, and nothing else.
    expect(Object.keys(barShapes).sort()).toEqual([...LOGOS.slice(1), 'keyboard'].sort());
    expect(component('lib/ui/Glyph.svelte').script).toContain('logo: `<path');
  });

  it('are drawn on the grid of 16, with no text and no picture in them', () => {
    for (const drawing of Object.values(barShapes)) {
      // Every number that is a coordinate lies inside the grid; a path may use `a`, `c`, `l` relative moves, so only absolute coordinates are held to the box.
      for (const m of drawing.matchAll(/[MLmlHhVv](-?[\d.]+)/g)) expect(Math.abs(Number(m[1]))).toBeLessThanOrEqual(16);
      expect(drawing).not.toMatch(/<text|<image|font/i);
    }
  });
});

describe('what a click on the mark opens', () => {
  it('is its menu, Search, the App Grid or All Windows: the table`s words, with the actions that exist', () => {
    expect(Object.keys(OPENS_ACTION)).toEqual(wordsOf('bar.logoOpens'));
    expect(OPENS_ACTION).toEqual({ menu: null, search: 'open-search', apps: 'open-grid', allWindows: 'open-overview' });
  });

  it('has a name for a screen reader wherever it is not the menu, in the common table', () => {
    expect(Object.keys(OPENS_NAME).sort()).toEqual(['allWindows', 'apps', 'search']);
    for (const key of Object.values(OPENS_NAME)) expect((en as Record<string, string>)[key], key).toMatch(/\w/);
  });
});
