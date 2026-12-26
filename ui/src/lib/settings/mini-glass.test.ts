import { describe, expect, it } from 'vitest';
import type { GlassStep, Material, Scheme } from '../types';
import { filterOf, heldMatrix, limitMatrix, paneOfPiece, sharedFilters, wallOf, type Piece } from './mini-glass';
import { miniOf, styleMini } from './mini-of';
import { STYLE_NAMES } from './styles';

const pane = (material: Material, step: GlassStep, scheme: Scheme) => ({ material, step, scheme });
const PIECES: Piece[] = ['bar', 'menu', 'shelf'];

describe('the matrix that holds the wallpaper under a piece of glass to its limit', () => {
  /** What a matrix of colours makes of a colour, each from 0 to 1. */
  const through = (matrix: string, colour: readonly number[]) => {
    const m = matrix.trim().split(/\s+/).map(Number);
    expect(m).toHaveLength(20);
    return [0, 1, 2].map((row) => m[row * 5]! * colour[0]! + m[row * 5 + 1]! * colour[1]! + m[row * 5 + 2]! * colour[2]! + m[row * 5 + 4]!);
  };

  it('brings the bright parts down on dark glass, white without a colour, and leaves black black', () => {
    for (const piece of PIECES) {
      const matrix = limitMatrix(pane('liquid', 'clear', 'dark'), piece, 'day')!;
      const [r, g, b] = through(matrix, [1, 1, 1]);
      expect(r, piece).toBeLessThan(0.8);
      expect([g! - r!, b! - r!].every((apart) => Math.abs(apart) < 0.001), piece).toBe(true);
      expect(through(matrix, [0, 0, 0]), piece).toEqual([0, 0, 0]);
    }
  });

  it('gives a pale colour on dark glass a little more colour, the more the further it goes down, and none where nothing goes down', () => {
    const pale = [1, 0.88, 0.76];
    const colour = (matrix: string) => {
      const [r, , b] = through(matrix, pale);
      return (r! - b!) / r!;
    };
    expect(colour(heldMatrix('dark', 1, 0.9))).toBeCloseTo(0.24, 3);
    const [little, much, most] = [heldMatrix('dark', 0.8, 0.9), heldMatrix('dark', 0.45, 0.9), heldMatrix('dark', 0.1, 0.9)].map(colour);
    expect(little!).toBeGreaterThan(0.24);
    expect(much!).toBeGreaterThan(little!);
    expect(most!).toBeGreaterThan(much!);
    expect(most!).toBeLessThan(0.45);
    // A limit of nothing gives black, and no number that is none.
    expect(through(heldMatrix('dark', 0, 0.9), pale).every((c) => c === 0)).toBe(true);
  });

  it('lifts the dark parts towards white on light glass, so that a lift and a scale always make one again', () => {
    for (const piece of PIECES) {
      const [scale, , , , lift] = limitMatrix(pane('liquid', 'clear', 'light'), piece, 'night')!.split(/\s+/).map(Number);
      expect(scale! + lift!, piece).toBeCloseTo(1, 6);
    }
  });

  it('is none where the table holds nothing: frosted glass at the usual strength and denser', () => {
    expect(limitMatrix(pane('frosted', 'standard', 'dark'), 'shelf', 'night')).toBeNull();
    expect(limitMatrix(pane('frosted', 'dense', 'light'), 'menu', 'day')).toBeNull();
  });
});

describe('the filter of a piece', () => {
  it('is none for solid glass, which draws no picture under it', () => {
    for (const piece of PIECES) expect(filterOf(pane('liquid', 'solid', 'dark'), piece, 'night')).toBeNull();
  });

  it('blurs frosted glass hard and liquid glass hardly at all, and makes only liquid glass richer in colour', () => {
    expect(filterOf(pane('frosted', 'standard', 'dark'), 'bar', 'night')).toMatchObject({ liquid: false, blur: 2.4 });
    expect(filterOf(pane('liquid', 'standard', 'dark'), 'bar', 'night')).toMatchObject({ liquid: true, blur: 0.2 });
  });

  it('is the same, with the same id, for the same glass over the same wallpaper wherever it is asked for', () => {
    const a = filterOf(pane('liquid', 'thin', 'dark'), 'menu', 'night')!;
    const b = filterOf(pane('liquid', 'thin', 'dark'), 'menu', 'night')!;
    expect(b).toEqual(a);
    expect(a.id).toMatch(/^mini-l-[0-9a-z]+$/);
  });

  it('has an id of its own for each different filter, so that no piece borrows the glass of another', () => {
    const made = new Map<string, string>();
    for (const material of ['liquid', 'frosted'] as const) {
      for (const step of ['clear', 'thin', 'standard', 'dense'] as const) {
        for (const scheme of ['dark', 'light'] as const) {
          for (const wall of ['night', 'day'] as const) {
            for (const piece of PIECES) {
              const one = filterOf(pane(material, step, scheme), piece, wall)!;
              const what = JSON.stringify([one.liquid, one.blur, one.matrix]);
              // The same id may only ever stand for the same filter.
              expect(made.get(one.id) ?? what, one.id).toBe(what);
              made.set(one.id, what);
            }
          }
        }
      }
    }
    expect(made.size).toBeGreaterThan(8);
  });
});

describe('the pane of a piece', () => {
  it('has the strength of the piece where the card gives it one, and the strength of the card where it does not', () => {
    const props = { material: 'liquid', step: 'standard', schemes: { bar: 'dark', menu: 'light', shelf: 'dark' }, steps: { shelf: 'thin' } } as const;
    expect(paneOfPiece(props, 'shelf')).toEqual({ scheme: 'dark', material: 'liquid', step: 'thin' });
    expect(paneOfPiece(props, 'menu')).toEqual({ scheme: 'light', material: 'liquid', step: 'standard' });
  });

  it('has the night wallpaper behind a dark theme and the day wallpaper behind a light one', () => {
    expect(wallOf('dark')).toBe('night');
    expect(wallOf('light')).toBe('day');
  });
});

describe('the filters that a page of cards needs', () => {
  const chosen = { material: 'liquid', glass: 'standard', accent: 'blue', text: 'auto', appIcons: 'shape', motion: 'windows' } as const;

  it('are each one once, however many small desktops use them', () => {
    const one = miniOf('material', 'liquid', chosen, 'dark');
    const many = Array.from({ length: 12 }, () => one);
    expect(sharedFilters(many)).toHaveLength(sharedFilters([one]).length);
    const ids = sharedFilters(many).map((filter) => filter.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it('are far fewer on the page of the six styles and ten choices than the three pieces that each of the sixteen cards has', () => {
    const cards = [
      ...STYLE_NAMES.map((name) => styleMini(name, 'dark')),
      ...(['liquid', 'frosted'] as const).map((word) => miniOf('material', word, chosen, 'dark')),
      ...(['clear', 'thin', 'standard', 'dense', 'solid'] as const).map((word) => miniOf('glass', word, chosen, 'dark')),
      ...(['auto', 'light', 'dark'] as const).map((word) => miniOf('text', word, chosen, 'dark')),
    ];
    expect(cards).toHaveLength(16);
    expect(sharedFilters(cards).length).toBeLessThan(cards.length * 3 * 0.6);
  });

  it('hold nothing for a card of solid glass, and every id of a card is among them', () => {
    const solid = miniOf('glass', 'solid', chosen, 'dark');
    expect(sharedFilters([solid])).toEqual([]);
    const style = styleMini(STYLE_NAMES[0]!, 'dark');
    const ids = sharedFilters([style]).map((filter) => filter.id);
    for (const piece of PIECES) {
      const one = filterOf(paneOfPiece(style, piece), piece, wallOf(style.theme));
      if (one) expect(ids).toContain(one.id);
    }
  });
});
