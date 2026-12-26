import { describe, expect, it } from 'vitest';
import { contrast, luminance, luminanceOf, over, parseColour, readableOn, textContrast } from './contrast';

/** The colours Windows offers as an accent (Settings, Personalisation, Colours). The review counted 49; the list it gives holds 48. */
const swatches = [
  '#FFB900', '#FF8C00', '#F7630C', '#CA5010', '#DA3B01', '#EF6950', '#D13438', '#FF4343', '#E74856', '#E81123',
  '#EA005E', '#C30052', '#E3008C', '#BF0077', '#C239B3', '#9A0089', '#0078D7', '#0063B1', '#8E8CD8', '#6B69D6',
  '#8764B8', '#744DA9', '#B146C2', '#881798', '#0099BC', '#2D7D9A', '#00B7C3', '#038387', '#00B294', '#018574',
  '#00CC6A', '#10893E', '#7A7574', '#5D5A58', '#68768A', '#515C6B', '#567C73', '#486860', '#498205', '#107C10',
  '#767676', '#4C4A48', '#69797E', '#4A5459', '#647C64', '#525E54', '#847545', '#7E735F',
];

/** The ratio of a foreground chosen by `readableOn` against its background. */
function chosenRatio(hex: string): number {
  const fg = readableOn(hex) === '#fff' ? 1 : 0;
  return contrast(fg, luminance(hex)!);
}

describe('luminance', () => {
  it('is 0 for black and 1 for white', () => {
    expect(luminance('#000000')).toBe(0);
    expect(luminance('#ffffff')).toBeCloseTo(1, 10);
  });

  it('reads upper case, lower case and a missing #', () => {
    expect(luminance('#FFB900')).toBe(luminance('#ffb900'));
    expect(luminance('ffb900')).toBe(luminance('#ffb900'));
  });

  it('follows the WCAG weights', () => {
    expect(luminance('#ff0000')).toBeCloseTo(0.2126, 4);
    expect(luminance('#00ff00')).toBeCloseTo(0.7152, 4);
    expect(luminance('#0000ff')).toBeCloseTo(0.0722, 4);
  });

  it('is null for anything that is not #rrggbb', () => {
    for (const bad of ['', '#fff', '#12345', '#1234567', 'red', 'rgb(0 0 0)', '#gggggg', 'transparent']) {
      expect(luminance(bad), bad).toBeNull();
    }
  });
});

describe('contrast', () => {
  it('is 21 for black on white, either way round, and 1 for the same colour', () => {
    expect(contrast(1, 0)).toBeCloseTo(21, 10);
    expect(contrast(0, 1)).toBeCloseTo(21, 10);
    expect(contrast(0.3, 0.3)).toBe(1);
  });

  it('gives the well-known figure for white on #767676', () => {
    // The lightest grey that passes 4.5:1 on white.
    expect(contrast(1, luminance('#767676')!)).toBeCloseTo(4.54, 2);
  });
});

describe('readableOn', () => {
  it('keeps white on the blues people actually have', () => {
    // Windows 11's own default (white is 4.53:1), the next blue in the palette, and the app's own accent.
    expect(readableOn('#0078d4')).toBe('#fff');
    expect(readableOn('#0063b1')).toBe('#fff');
    expect(readableOn('#2a6fe0')).toBe('#fff');
  });

  it('does not stretch the rule: #0078D7 is 4.499:1 under white, so it gets black (4.67:1)', () => {
    expect(contrast(1, luminance('#0078D7')!)).toBeLessThan(4.5);
    expect(readableOn('#0078D7')).toBe('#000');
  });

  it('turns to black on the light colours where white fails', () => {
    for (const hex of ['#ffb900', '#00cc6a', '#ff8c00', '#00b7c3', '#00b294']) expect(readableOn(hex), hex).toBe('#000');
  });

  it('turns to black on the old accent, where white is 3.94:1', () => {
    expect(readableOn('#2f7cf6')).toBe('#000');
  });

  it('gives white for anything it cannot read, which is what the surfaces draw without an accent', () => {
    for (const bad of ['', 'red', '#fff', 'rgb(0 120 212)', 'undefined']) expect(readableOn(bad), bad).toBe('#fff');
  });

  it('chooses a foreground that reads at 4.5:1 on every Windows swatch', () => {
    expect(swatches).toHaveLength(48);
    for (const hex of swatches) expect(chosenRatio(hex), hex).toBeGreaterThanOrEqual(4.5);
  });

  it('changes the colour of only those swatches where white fails', () => {
    for (const hex of swatches) {
      const whiteFails = contrast(1, luminance(hex)!) < 4.5;
      expect(readableOn(hex) === '#000', hex).toBe(whiteFails);
    }
  });

  it('finds 13 of the 48 swatches too light for white (the review said 14 of 49), 5 of them under 3:1, and gold the worst at 1.72', () => {
    const ratios = swatches.map((hex) => contrast(1, luminance(hex)!));
    expect(ratios.filter((r) => r < 4.5)).toHaveLength(13);
    expect(ratios.filter((r) => r < 3)).toHaveLength(5);
    expect(Math.min(...ratios)).toBeCloseTo(1.72, 2);
    expect(contrast(1, luminance('#FFB900')!)).toBeCloseTo(1.72, 2);
  });
});

describe('parseColour', () => {
  it('reads hex in both lengths', () => {
    expect(parseColour('#fff')).toEqual({ r: 255, g: 255, b: 255, a: 1 });
    expect(parseColour('#2a6fe0')).toEqual({ r: 42, g: 111, b: 224, a: 1 });
    expect(parseColour(' #2A6FE0 ')).toEqual({ r: 42, g: 111, b: 224, a: 1 });
  });

  it('reads rgb() with spaces, with and without alpha', () => {
    expect(parseColour('rgb(34 37 45)')).toEqual({ r: 34, g: 37, b: 45, a: 1 });
    expect(parseColour('rgb(34 37 45 / 0.84)')).toEqual({ r: 34, g: 37, b: 45, a: 0.84 });
    expect(parseColour('rgb(0 0 0 / .5)')).toEqual({ r: 0, g: 0, b: 0, a: 0.5 });
    expect(parseColour('rgb(0 0 0 / 50%)')).toEqual({ r: 0, g: 0, b: 0, a: 0.5 });
  });

  it('reads the comma forms', () => {
    expect(parseColour('rgba(12, 14, 20, 0.6)')).toEqual({ r: 12, g: 14, b: 20, a: 0.6 });
    expect(parseColour('rgb(12,14,20)')).toEqual({ r: 12, g: 14, b: 20, a: 1 });
  });

  it('is null for what it does not know, so a test fails loudly instead of measuring the wrong thing', () => {
    for (const bad of ['', 'transparent', 'Highlight', 'var(--accent)', 'rgb(300 0 0)', 'rgb(0 0 0 / 2)', '#ggg', '#12345', 'hsl(0 0% 0%)']) {
      expect(parseColour(bad), bad).toBeNull();
    }
  });
});

describe('over and textContrast', () => {
  const white = { r: 255, g: 255, b: 255 };
  const black = { r: 0, g: 0, b: 0 };

  it('puts a translucent colour over a solid one', () => {
    expect(over({ r: 0, g: 0, b: 0, a: 0.5 }, white)).toEqual({ r: 127.5, g: 127.5, b: 127.5 });
    expect(over({ r: 10, g: 20, b: 30, a: 1 }, white)).toEqual({ r: 10, g: 20, b: 30 });
    expect(over({ r: 10, g: 20, b: 30, a: 0 }, white)).toEqual(white);
  });

  it('measures solid text like the plain ratio', () => {
    expect(textContrast({ r: 0, g: 0, b: 0, a: 1 }, white)).toBeCloseTo(21, 10);
    expect(textContrast({ ...white, a: 1 }, black)).toBeCloseTo(21, 10);
  });

  it('measures translucent text on what it is laid over', () => {
    // Black at 62% on white is a grey of 96.9: its own ratio against white.
    const grey = luminanceOf({ r: 96.9, g: 96.9, b: 96.9 });
    expect(textContrast({ r: 0, g: 0, b: 0, a: 0.62 }, white)).toBeCloseTo(contrast(grey, 1), 6);
  });

  it('is 1 for text that is invisible', () => {
    expect(textContrast({ r: 0, g: 0, b: 0, a: 0 }, white)).toBe(1);
  });
});
