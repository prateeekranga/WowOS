import { describe, expect, it } from 'vitest';
import { APART, TITLE_MOST, fit, type Room } from './fit';

// The numbers of the bar as it is drawn at 28 high: a logo, the app's name, five menus of about 40 to 50 pixels each, eight symbols and the clock.
const MENUS = [36, 38, 41, 59, 45];
const room = (more: Partial<Room>): Room => ({ total: 1000, left: 150, menus: MENUS, right: 360, title: 0, ...more });
const left = (r: Room, shown: number) => r.left + MENUS.slice(0, shown).reduce((a, b) => a + b, 0);

describe('what gives way', () => {
  it('is nothing while all fits', () => {
    expect(fit(room({}))).toEqual({ title: false, menus: 5 });
    expect(fit(room({ title: 160 }))).toEqual({ title: true, menus: 5 });
  });

  it('is the title of what plays first, before any menu', () => {
    // Everything with the title needs 150 + 219 + 360 + 160 + 24 = 913; without it 753.
    expect(fit(room({ title: 160, total: 913 }))).toEqual({ title: true, menus: 5 });
    expect(fit(room({ title: 160, total: 912 }))).toEqual({ title: false, menus: 5 });
    expect(fit(room({ title: 160, total: 753 }))).toEqual({ title: false, menus: 5 });
  });

  it('is then the menus, from Help backwards, one at a time', () => {
    // What stays needs 150 + 360 + 24 = 534; the menus add 36, 74, 115, 174 and 219.
    expect(fit(room({ total: 752 }))).toEqual({ title: false, menus: 4 });
    expect(fit(room({ total: 708 }))).toEqual({ title: false, menus: 4 });
    expect(fit(room({ total: 707 }))).toEqual({ title: false, menus: 3 });
    expect(fit(room({ total: 649 }))).toEqual({ title: false, menus: 3 });
    expect(fit(room({ total: 648 }))).toEqual({ title: false, menus: 2 });
    expect(fit(room({ total: 607 }))).toEqual({ title: false, menus: 1 });
    expect(fit(room({ total: 570 }))).toEqual({ title: false, menus: 1 });
    expect(fit(room({ total: 569 }))).toEqual({ title: false, menus: 0 });
    expect(fit(room({ total: 150 + 360 + APART }))).toEqual({ title: false, menus: 0 });
  });

  it('stays at the same menus when only the title was too much, so that a long title does not take the menus away', () => {
    expect(fit(room({ title: TITLE_MOST, total: 800 })).menus).toBe(5);
  });

  it('leaves what stays, and lets the name of the app be cut, when even that does not fit', () => {
    expect(fit(room({ total: 300 }))).toEqual({ title: false, menus: 0 });
    expect(fit(room({ total: 0, title: 160 }))).toEqual({ title: false, menus: 0 });
  });

  it('has nothing to give when the person switched the menus off, and still takes the title first', () => {
    expect(fit(room({ menus: [], title: 160, total: 150 + 360 + 160 + APART }))).toEqual({ title: true, menus: 0 });
    expect(fit(room({ menus: [], title: 160, total: 150 + 360 + APART }))).toEqual({ title: false, menus: 0 });
  });

  it('keeps the halves apart by the least space: 24 pixels', () => {
    expect(APART).toBe(24);
    const r = room({});
    const full = left(r, 5) + r.right + APART;
    expect(fit({ ...r, total: full }).menus).toBe(5);
    expect(fit({ ...r, total: full - 1 }).menus).toBe(4);
  });
});

describe('the halves never lie over each other, at the widths of displays', () => {
  // The bar has 6 pixels of padding at each side. A title, eight symbols with the widest spacing and the clock with its date and seconds are the worst right half.
  const worst = (total: number) => room({ total: total - 12, right: 520, title: TITLE_MOST });

  for (const width of [900, 1280, 1536, 1920]) {
    it(`at ${width} pixels, what is drawn and the least gap fit, or only what stays is left`, () => {
      const r = worst(width);
      const drawn = fit(r);
      const used = r.left + r.menus.slice(0, drawn.menus).reduce((a, b) => a + b, 0) + r.right + (drawn.title ? r.title : 0) + APART;
      expect(used <= r.total || (drawn.menus === 0 && !drawn.title)).toBe(true);
    });
  }

  it('at 900 pixels takes the title and the last menu away, and at 1920 nothing', () => {
    expect(fit(worst(900))).toEqual({ title: false, menus: 4 });
    expect(fit(worst(1920))).toEqual({ title: true, menus: 5 });
  });

  it('gives back what it took when the bar grows again, in the order it took it', () => {
    let last = { title: false, menus: -1 };
    for (let total = 600; total <= 1400; total += 10) {
      const now = fit(room({ total, title: 160 }));
      // More room never means less drawn.
      expect(now.menus).toBeGreaterThanOrEqual(last.menus);
      // The title comes back only when all the menus are there.
      if (now.title) expect(now.menus).toBe(5);
      last = now;
    }
  });
});
