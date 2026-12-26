import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { contrast, luminance, luminanceOf } from '../contrast';
import { readStylesheet } from '../tokens';
import { entryOf } from './table';
import { accentFor, accentsFor, MARK_CONTRAST, PANEL_SOLID, START_ACCENT, TEXT_CONTRAST, type Accent, type Scheme } from './accent';

/** WowOS's eight, from the table beside their words. */
const eight = Object.entries(entryOf('appearance.accent')!.colours!);

/** The colours Windows offers as an accent (Settings, Personalization, Colors). */
const windows = [
  '#FFB900', '#FF8C00', '#F7630C', '#CA5010', '#DA3B01', '#EF6950', '#D13438', '#FF4343', '#E74856', '#E81123',
  '#EA005E', '#C30052', '#E3008C', '#BF0077', '#C239B3', '#9A0089', '#0078D7', '#0063B1', '#8E8CD8', '#6B69D6',
  '#8764B8', '#744DA9', '#B146C2', '#881798', '#0099BC', '#2D7D9A', '#00B7C3', '#038387', '#00B294', '#018574',
  '#00CC6A', '#10893E', '#7A7574', '#5D5A58', '#68768A', '#515C6B', '#567C73', '#486860', '#498205', '#107C10',
  '#767676', '#4C4A48', '#69797E', '#4A5459', '#647C64', '#525E54', '#847545', '#7E735F',
];
/** The extremes, and a pale yellow, which is the colour that most needs to be darkened on light glass and that has the least room on dark. */
const odd = ['#000000', '#ffffff', '#ffffaa', '#fffacd', '#ffeb3b', '#00ff00', '#0000ff', '#ff00ff', '#00ffff', '#010101', '#fefefe'];

const schemes: Scheme[] = ['dark', 'light'];
const ratioOnPanel = (accent: Accent, scheme: Scheme) => contrast(luminance(accent.colour)!, luminanceOf(PANEL_SOLID[scheme]));
const ratioOfText = (accent: Accent) => contrast(accent.text === '#fff' ? 1 : 0, luminance(accent.colour)!);

describe('the solid panels', () => {
  it('are the ones app.css has, so that a change there is a change here', () => {
    const sheet = readStylesheet(fileURLToPath(new URL('../../app.css', import.meta.url)));
    const solid = (scheme: Scheme) => /rgb\((\d+) (\d+) (\d+)\)/.exec(sheet.tokens(`[data-scheme='${scheme}']`)['--panel-solid']!)!.slice(1).map(Number);
    for (const scheme of schemes) {
      expect(solid(scheme), scheme).toEqual([PANEL_SOLID[scheme].r, PANEL_SOLID[scheme].g, PANEL_SOLID[scheme].b]);
    }
  });
});

describe('the accent for each scheme of glass', () => {
  it("keeps WowOS's blue as it is on both, with white text", () => {
    expect(START_ACCENT).toBe('#2a6fe0');
    expect(accentsFor('#2a6fe0')).toEqual({ dark: { colour: '#2a6fe0', text: '#fff' }, light: { colour: '#2a6fe0', text: '#fff' } });
  });

  it('is the table\'s blue: the start is the first of the eight', () => {
    expect(eight[0]).toEqual(['blue', START_ACCENT]);
  });

  describe.each([
    ['the eight', eight.map(([, colour]) => colour)],
    ['the 48 Windows offers', windows],
    ['black, white, pale yellow and the rest of the odd ones', odd],
  ])('%s', (_name, colours) => {
    it.each(colours)('%s stands out by 3:1 and has text of 4.5:1, on dark and on light glass', (colour) => {
      for (const scheme of schemes) {
        const found = accentFor(colour, scheme);
        expect(found.colour, `${colour} on ${scheme}`).toMatch(/^#[0-9a-f]{6}$/);
        expect(ratioOnPanel(found, scheme), `${colour} on ${scheme}: ${found.colour}`).toBeGreaterThanOrEqual(MARK_CONTRAST);
        expect(ratioOfText(found), `${colour} on ${scheme}: text ${found.text}`).toBeGreaterThanOrEqual(TEXT_CONTRAST);
      }
    });
  });

  it('touches only what it has to: a colour that stands out already comes back unchanged, and one that does not is changed', () => {
    let changed = 0;
    for (const colour of [...eight.map(([, c]) => c), ...windows, ...odd]) {
      for (const scheme of schemes) {
        const found = accentFor(colour, scheme);
        const before = contrast(luminance(colour)!, luminanceOf(PANEL_SOLID[scheme]));
        if (before >= MARK_CONTRAST) expect(found.colour, `${colour} on ${scheme}`).toBe(colour.toLowerCase());
        else {
          changed++;
          expect(found.colour, `${colour} on ${scheme}`).not.toBe(colour.toLowerCase());
        }
      }
    }
    // Some of the colours Windows offers do need it (the review counted 15 for dark glass and 9 for light), so the walk is not idle.
    expect(changed).toBeGreaterThan(10);
  });

  it('goes towards white on dark glass and towards black on light glass, and keeps the hue', () => {
    const dark = accentFor('#515c6b', 'dark');
    const light = accentFor('#ffb900', 'light');
    expect(luminance(dark.colour)!).toBeGreaterThan(luminance('#515c6b')!);
    expect(luminance(light.colour)!).toBeLessThan(luminance('#ffb900')!);
    // A mix with black keeps the order of the channels: gold stays gold, not grey.
    const rgb = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
    const [r, g, b] = rgb(light.colour);
    expect(r).toBeGreaterThan(g!);
    expect(g!).toBeGreaterThan(b!);
  });

  it('is WowOS\'s blue for a colour it cannot read', () => {
    for (const bad of ['', 'red', 'undefined', 'var(--accent)', 'rgb(300 0 0)']) {
      expect(accentsFor(bad), bad).toEqual(accentsFor(START_ACCENT));
    }
  });

  it('reads the other notations a colour can have, and ignores transparency', () => {
    expect(accentFor('rgb(42 111 224)', 'dark').colour).toBe('#2a6fe0');
    expect(accentFor('#37e', 'dark').colour).toBe('#3377ee');
    expect(accentFor('rgb(42 111 224 / 0.3)', 'light').colour).toBe('#2a6fe0');
  });

  it('holds for every colour of a grid through the whole colour cube, both schemes', () => {
    const levels = [0, 51, 102, 153, 204, 255];
    let count = 0;
    for (const r of levels) {
      for (const g of levels) {
        for (const b of levels) {
          const colour = `#${[r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('')}`;
          for (const scheme of schemes) {
            const found = accentFor(colour, scheme);
            expect(ratioOnPanel(found, scheme), `${colour} on ${scheme}`).toBeGreaterThanOrEqual(MARK_CONTRAST);
            expect(ratioOfText(found), `${colour} on ${scheme}`).toBeGreaterThanOrEqual(TEXT_CONTRAST);
            count++;
          }
        }
      }
    }
    expect(count).toBe(432);
  });

  it('gives the same answer every time, and for both schemes at once', () => {
    expect(accentsFor('#ffb900')).toEqual({ dark: accentFor('#ffb900', 'dark'), light: accentFor('#ffb900', 'light') });
    expect(accentFor('#ffb900', 'light')).toEqual(accentFor('#ffb900', 'light'));
  });
});
