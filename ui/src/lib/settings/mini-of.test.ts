import { describe, expect, it } from 'vitest';
import type { GlassStep, Settings } from '../types';
import { miniNow, miniOf, schemeOfText, strengthForKind, styleMini } from './mini-of';
import { STYLE_NAMES, valuesOf } from './styles';

const chosen = (over: Partial<Settings['appearance']> = {}): Settings['appearance'] => ({
  material: 'liquid',
  glass: 'standard',
  accent: 'blue',
  text: 'auto',
  appIcons: 'shape',
  motion: 'windows',
  ...over,
});

describe('the glass that a text colour asks for', () => {
  it('puts light text on dark glass and dark text on light glass, and follows Windows for automatic', () => {
    expect(schemeOfText('light', 'light')).toBe('dark');
    expect(schemeOfText('light', 'dark')).toBe('dark');
    expect(schemeOfText('dark', 'dark')).toBe('light');
    expect(schemeOfText('dark', 'light')).toBe('light');
    expect(schemeOfText('auto', 'dark')).toBe('dark');
    expect(schemeOfText('auto', 'light')).toBe('light');
  });
});

describe('the strength of a card of the kind of glass', () => {
  it('is the strength that is chosen, so that a person sees what the kind does to what they have', () => {
    for (const step of ['clear', 'thin', 'standard', 'dense'] as GlassStep[]) expect(strengthForKind(step)).toBe(step);
  });

  it('is the usual one for solid, which has no kind to show: two flat panels would look the same, and the cards are there to be told apart', () => {
    expect(strengthForKind('solid')).toBe('standard');
  });
});

describe('what each card draws', () => {
  it('draws the card of a kind in that kind, at the strength and in the glass that are chosen', () => {
    const now = chosen({ glass: 'dense', text: 'dark' });
    expect(miniOf('material', 'frosted', now, 'dark')).toEqual({
      material: 'frosted',
      step: 'dense',
      schemes: { bar: 'light', menu: 'light', shelf: 'light' },
      theme: 'dark',
    });
    expect(miniOf('material', 'liquid', now, 'dark').material).toBe('liquid');
  });

  it('draws the card of a strength at that strength, in the kind and the glass that are chosen, solid too', () => {
    const now = chosen({ material: 'frosted', text: 'light' });
    for (const step of ['clear', 'thin', 'standard', 'dense', 'solid'] as GlassStep[]) {
      expect(miniOf('glass', step, now, 'light')).toEqual({ material: 'frosted', step, schemes: { bar: 'dark', menu: 'dark', shelf: 'dark' }, theme: 'light' });
    }
  });

  it('draws the cards of the text colour in the kind and strength that are chosen', () => {
    const now = chosen({ material: 'frosted', glass: 'thin' });
    expect(miniOf('text', 'light', now, 'light')).toMatchObject({ material: 'frosted', step: 'thin', schemes: { bar: 'dark', menu: 'dark', shelf: 'dark' } });
    expect(miniOf('text', 'dark', now, 'dark')).toMatchObject({ schemes: { bar: 'light', menu: 'light', shelf: 'light' } });
  });

  it('draws automatic with both kinds of glass, the dock in the one that the menus are not in', () => {
    expect(miniOf('text', 'auto', chosen(), 'dark').schemes).toEqual({ bar: 'dark', menu: 'dark', shelf: 'light' });
    expect(miniOf('text', 'auto', chosen(), 'light').schemes).toEqual({ bar: 'light', menu: 'light', shelf: 'dark' });
  });

  it('draws the three cards of the text colour differently from each other in either theme', () => {
    for (const theme of ['dark', 'light'] as const) {
      const cards = ['auto', 'light', 'dark'].map((word) => JSON.stringify(miniOf('text', word, chosen(), theme).schemes));
      expect(new Set(cards).size, theme).toBe(3);
    }
  });

  it('keeps the wallpaper of the page behind every card: the theme of the page, whatever the glass is', () => {
    for (const theme of ['dark', 'light'] as const) {
      expect(miniOf('material', 'liquid', chosen({ text: 'dark' }), theme).theme).toBe(theme);
      expect(miniOf('glass', 'clear', chosen({ text: 'light' }), theme).theme).toBe(theme);
      expect(miniOf('text', 'dark', chosen(), theme).theme).toBe(theme);
    }
  });
});

describe('the small desktop as the person has it now', () => {
  it('is the glass, the strength and the text colour that are chosen, on the wallpaper of the scheme of Windows', () => {
    expect(miniNow(chosen({ material: 'frosted', glass: 'dense', text: 'dark' }), 'light')).toEqual({
      material: 'frosted',
      step: 'dense',
      schemes: { bar: 'light', menu: 'light', shelf: 'light' },
      theme: 'light',
    });
    expect(miniNow(chosen({ text: 'auto' }), 'dark').schemes).toEqual({ bar: 'dark', menu: 'dark', shelf: 'dark' });
    // Light text is for dark glass, and dark text for light glass, whatever the theme of Windows is.
    expect(miniNow(chosen({ text: 'light' }), 'light').schemes).toEqual({ bar: 'dark', menu: 'dark', shelf: 'dark' });
    expect(miniNow(chosen({ text: 'dark' }), 'dark').schemes).toEqual({ bar: 'light', menu: 'light', shelf: 'light' });
  });

  it('keeps solid, which a card of the kind of glass does not (it would show two panels that look alike): this is not a card, it is what they have', () => {
    expect(miniNow(chosen({ glass: 'solid' }), 'dark').step).toBe('solid');
    expect(miniOf('material', 'liquid', chosen({ glass: 'solid' }), 'dark').step).toBe('standard');
  });
});

describe('what a card of a style draws', () => {
  it('draws the glass, the bar, the dock and the accent that the style gives, whatever the page has now', () => {
    const ink = styleMini('ink', 'light');
    expect(ink).toMatchObject({
      material: 'liquid',
      step: 'dense',
      bar: { look: 'full', height: 28 },
      dock: { size: 44, shelf: 'free', edgeGap: 6, roundness: 32, spacing: 1 },
    });
    expect(ink.accents).toBeDefined();
    const clear = styleMini('clearDay', 'light');
    expect(clear).toMatchObject({ step: 'clear', bar: { look: 'rounded' }, dock: { shelf: 'free', edgeGap: 10, roundness: 50, spacing: 1.5 } });
    expect(styleMini('large', 'light')).toMatchObject({ bar: { height: 34 }, dock: { size: 72 } });
  });

  it('gives a piece of its own strength only when the style says one, and leaves the rest to the glass of the page', () => {
    expect(styleMini('asItComes', 'dark').steps).toBeUndefined();
    expect(styleMini('ink', 'dark').steps).toBeUndefined();
    expect(styleMini('clearDay', 'dark').steps).toEqual({ shelf: 'thin' });
    expect(styleMini('quiet', 'dark').steps).toBeUndefined();
  });

  it('puts light text on dark glass and dark text on light glass, and follows the page for automatic', () => {
    expect(styleMini('ink', 'light').schemes).toEqual({ bar: 'dark', menu: 'dark', shelf: 'dark' });
    expect(styleMini('paper', 'dark').schemes).toEqual({ bar: 'light', menu: 'light', shelf: 'light' });
    expect(styleMini('asItComes', 'dark').schemes.bar).toBe('dark');
    expect(styleMini('asItComes', 'light').schemes.bar).toBe('light');
  });

  it('paints each card on the scene its style is made for, tick or no tick: a day for Clear Day and Paper, a night for Ink, the page’s own for the rest', () => {
    for (const theme of ['dark', 'light'] as const) {
      expect(styleMini('clearDay', theme).theme, theme).toBe('light');
      expect(styleMini('paper', theme).theme, theme).toBe('light');
      expect(styleMini('ink', theme).theme, theme).toBe('dark');
      // A picture that follows the theme, and a style with no picture, leave the page’s own.
      for (const style of ['asItComes', 'quiet', 'large'] as const) expect(styleMini(style, theme).theme, `${style} ${theme}`).toBe(theme);
    }
  });

  it('follows the scene for text that follows the wallpaper: Clear Day is light glass by day, whatever the page is', () => {
    expect(styleMini('clearDay', 'dark').schemes).toEqual({ bar: 'light', menu: 'light', shelf: 'light' });
  });

  it('shows what Quiet changes that can be seen: no panel under the icons, smaller icons and a graphite accent, as well as thinner glass', () => {
    const quiet = styleMini('quiet', 'dark');
    expect(quiet).toMatchObject({ step: 'thin', dock: { shelf: 'none', size: 44 } });
    const comes = styleMini('asItComes', 'dark');
    expect(comes.dock?.shelf).toBe('free');
    expect(quiet.accents).not.toEqual(comes.accents);
  });

  it('draws the six cards differently from each other, in either theme', () => {
    for (const theme of ['dark', 'light'] as const) {
      const cards = STYLE_NAMES.map((style) => JSON.stringify(styleMini(style, theme)));
      expect(new Set(cards).size, theme).toBe(STYLE_NAMES.length);
    }
  });

  it('draws every card from the values of its style and nothing the style does not list', () => {
    for (const style of STYLE_NAMES) {
      const mini = styleMini(style, 'dark');
      const values = valuesOf(style);
      expect(mini.material, style).toBe(values['appearance.material']);
      expect(mini.step, style).toBe(values['appearance.glass']);
      expect(mini.dock?.size, style).toBe(values['dock.size']);
      expect(mini.bar?.height, style).toBe(values['bar.height']);
    }
  });
});
