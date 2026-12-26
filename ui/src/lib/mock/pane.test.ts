import { describe, expect, it } from 'vitest';
import type { Appearance, Settings } from '../types';
import { defaultSettings, initialState } from './data';
import { chosenScheme, overlayPane, restPane, stepOf, stripPane } from './pane';

// The same sums as `Panes` of `crates/wowos-shell/src/model.rs`, which the real core is held to by its own tests.

const settings = (change: (settings: Settings) => void = () => undefined): Settings => {
  const made = defaultSettings();
  change(made);
  return made;
};
const appearance = (change: Partial<Appearance> = {}): Appearance => ({ ...initialState().appearance, theme: 'light', reduceTransparency: false, ...change });

describe('the text that is chosen', () => {
  it('is light text on dark glass, dark text on light glass, and none while it follows the picture', () => {
    expect([chosenScheme('light'), chosenScheme('dark'), chosenScheme('auto')]).toEqual(['dark', 'light', null]);
  });
});

describe('the strength of a surface', () => {
  it('is the one of everything, unless a strip has a step of its own', () => {
    const made = settings((s) => ((s.appearance.glass = 'dense'), (s.bar.glass = 'thin')));
    expect([stepOf(made, appearance()), stepOf(made, appearance(), 'same'), stepOf(made, appearance(), 'thin'), stepOf(made, appearance(), 'clear')]).toEqual([
      'dense',
      'dense',
      'thin',
      'clear',
    ]);
  });

  it('is solid for every surface while Windows has less transparency, whatever the person chose', () => {
    const made = settings((s) => (s.appearance.glass = 'clear'));
    const off = appearance({ reduceTransparency: true });
    expect([stepOf(made, off), stepOf(made, off, 'same'), stepOf(made, off, 'thin')]).toEqual(['solid', 'solid', 'solid']);
  });
});

describe('the pane of the rest', () => {
  it('says what the panels said before there were panes, and the two new fields', () => {
    expect(restPane(settings(), appearance({ theme: 'dark' }))).toEqual({ scheme: 'dark', material: 'liquid', step: 'standard' });
    expect(restPane(settings(), appearance({ theme: 'light' }))).toEqual({ scheme: 'light', material: 'liquid', step: 'standard' });
  });

  it('follows the theme, and the text only when it is chosen', () => {
    const light = settings((s) => (s.appearance.text = 'light'));
    expect(restPane(light, appearance({ theme: 'light' })).scheme).toBe('dark');
    const dark = settings((s) => (s.appearance.text = 'dark'));
    expect(restPane(dark, appearance({ theme: 'dark' })).scheme).toBe('light');
  });

  it('has the kind and the strength that were chosen, and is solid with transparency off', () => {
    const made = settings((s) => ((s.appearance.material = 'frosted'), (s.appearance.glass = 'thin')));
    expect(restPane(made, appearance())).toMatchObject({ material: 'frosted', step: 'thin' });
    expect(restPane(made, appearance({ reduceTransparency: true }))).toMatchObject({ material: 'frosted', step: 'solid' });
  });
});

describe('the pane of a strip', () => {
  it('takes its text from the picture behind it, and its step from its own setting', () => {
    const made = settings((s) => (s.dock.glass = 'dense'));
    expect(stripPane(made, appearance({ theme: 'dark' }), made.bar.glass, 'light')).toEqual({ scheme: 'light', material: 'liquid', step: 'standard' });
    expect(stripPane(made, appearance({ theme: 'dark' }), made.dock.glass, 'light')).toEqual({ scheme: 'light', material: 'liquid', step: 'dense' });
  });

  it('follows the theme when it is solid, since there is no picture to judge', () => {
    const made = settings((s) => (s.bar.glass = 'solid'));
    expect(stripPane(made, appearance({ theme: 'dark' }), made.bar.glass, 'light').scheme).toBe('dark');
    expect(stripPane(made, appearance({ theme: 'light' }), made.bar.glass, 'dark').scheme).toBe('light');
    // Or with every surface solid.
    expect(stripPane(settings(), appearance({ theme: 'light', reduceTransparency: true }), 'same', 'dark')).toMatchObject({ scheme: 'light', step: 'solid' });
  });

  it('has the text that was chosen over what the picture says', () => {
    const made = settings((s) => (s.appearance.text = 'dark'));
    expect(stripPane(made, appearance({ theme: 'dark' }), 'same', 'dark').scheme).toBe('light');
    const solid = settings((s) => ((s.appearance.text = 'light'), (s.dock.glass = 'solid')));
    expect(stripPane(solid, appearance({ theme: 'light' }), solid.dock.glass, 'light').scheme).toBe('dark');
  });
});

describe('the pane of what opens over the desktop', () => {
  it('has Search as the rest has it', () => {
    const made = settings((s) => ((s.appearance.material = 'frosted'), (s.appearance.glass = 'dense')));
    expect(overlayPane('search', made, appearance({ theme: 'light' }))).toEqual(restPane(made, appearance({ theme: 'light' })));
  });

  it('has the App Grid and the view of all windows dark, frosted and standard whatever the rest is, and solid only when the glass is', () => {
    for (const name of ['grid', 'overview'] as const) {
      expect(overlayPane(name, settings(), appearance({ theme: 'light' }))).toEqual({ scheme: 'dark', material: 'frosted', step: 'standard' });
      // No strength reaches them: clear and thin would hold them under a limit that they never had.
      for (const material of ['liquid', 'frosted'] as const) {
        for (const glass of ['clear', 'thin', 'standard', 'dense'] as const) {
          const made = settings((s) => ((s.appearance.text = 'dark'), (s.appearance.material = material), (s.appearance.glass = glass)));
          expect(overlayPane(name, made, appearance({ theme: 'light' }))).toEqual({ scheme: 'dark', material: 'frosted', step: 'standard' });
        }
      }
      expect(overlayPane(name, settings(), appearance({ reduceTransparency: true })).step).toBe('solid');
      const solid = settings((s) => (s.appearance.glass = 'solid'));
      expect(overlayPane(name, solid, appearance()).step).toBe('solid');
    }
  });

  it('has the App Grid in a window as a panel is: the glass of the rest, with light text, and solid only when the glass is', () => {
    const made = settings((s) => {
      s.appGrid.frame = 'window';
      s.appearance.text = 'dark';
      s.appearance.material = 'liquid';
      s.appearance.glass = 'dense';
    });
    expect(overlayPane('grid', made, appearance({ theme: 'light' }))).toEqual({ scheme: 'dark', material: 'liquid', step: 'dense' });
    // The view of all windows is not a window, and the grid over the whole display is as it was.
    expect(overlayPane('overview', made, appearance({ theme: 'light' }))).toEqual({ scheme: 'dark', material: 'frosted', step: 'standard' });
    expect(overlayPane('grid', { ...made, appGrid: { ...made.appGrid, frame: 'screen' } }, appearance())).toEqual({ scheme: 'dark', material: 'frosted', step: 'standard' });
    const solid = settings((s) => ((s.appGrid.frame = 'window'), (s.appearance.glass = 'solid')));
    expect(overlayPane('grid', solid, appearance()).step).toBe('solid');
    expect(overlayPane('grid', made, appearance({ reduceTransparency: true })).step).toBe('solid');
  });
});
