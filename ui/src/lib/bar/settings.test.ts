// What the page of Settings for the bar says is what the bar says: the same names for the symbols, the same marks, the same height for two lines. The page
// has its own texts (only the Settings window loads them) and the bar has the common ones, so a test holds the two together.

import { describe, expect, it } from 'vitest';
import { placeOf } from '../settings/places';
import { t } from '../strings';
import { barEn } from '../strings/en/bar';
import { entryOf } from '../settings/table';
import { component } from '../settings/source';
import { DATE_FORMS, STACKED_HEIGHT } from './clock';
import { NAME, USUAL } from './items';
import { LOGOS, LOGO_GLYPH } from './logo';

const text = (key: string): string => (barEn as Record<string, string>)[key] ?? t(key as never);

describe('the names of the symbols', () => {
  it('are the same in the list in Settings and in the menu of a right-click on the bar', () => {
    for (const item of USUAL) {
      expect(text(`settings.barItems.${item}`), item).toBe(t(NAME[item]));
      expect(placeOf('bar.items')?.choices?.[item], item).toBe(`settings.barItems.${item}`);
    }
  });
});

describe('the forms of the date', () => {
  it('are the table`s and the clock`s, no more and no fewer, each with a name', () => {
    expect(Object.keys(DATE_FORMS)).toEqual(entryOf('bar.clockForm')?.words);
    expect(Object.keys(placeOf('bar.clockForm')?.choices ?? {})).toEqual(Object.keys(DATE_FORMS));
  });
});

describe('two lines', () => {
  it('say in their note the height at which the bar is tall enough, which is the one that the clock uses', () => {
    expect(text('settings.clockStacked.note')).toContain(String(STACKED_HEIGHT));
    expect(text('settings.clockStacked.low')).toContain(String(STACKED_HEIGHT));
    const height = entryOf('bar.height');
    expect(height?.min).toBeLessThan(STACKED_HEIGHT);
    expect(height?.max).toBeGreaterThanOrEqual(STACKED_HEIGHT);
  });
});

describe('the logo', () => {
  it('has a card with a name for each mark, and a mark that Glyph can draw', () => {
    const glyph = component('lib/ui/Glyph.svelte');
    const bar = component('lib/ui/shapes/bar.ts');
    expect(LOGOS).toEqual(entryOf('bar.logo')?.words);
    for (const word of LOGOS) {
      expect(placeOf('bar.logo')?.choices?.[word], word).toBe(`settings.barLogo.${word}`);
      expect(text(`settings.barLogo.${word}`), word).not.toBe('');
      const name = LOGO_GLYPH[word];
      expect(glyph.text.includes(`${name}:`) || bar.text.includes(`${name}:`), name).toBe(true);
    }
  });
});
