import { describe, expect, it } from 'vitest';
import { CARD_GAP, CARD_PAD, MORE, PANEL_PAD, TITLE, TITLE_GAP, layoutPreviews, type PreviewLayout } from './previews';
import type { PreviewWindow } from './types';

const ROOM = { width: 1524, height: 794 };
let next = 1;
const window = (width: number, height: number): PreviewWindow => ({ id: next++, title: 'w', minimized: false, width, height });
const some = (count: number, width = 1296, height = 744) => Array.from({ length: count }, () => window(width, height));

/** The cards by row, from what is at the same height. */
function rowsOf({ cards }: PreviewLayout): number[] {
  const rows = new Map<number, number>();
  for (const { rect } of cards) rows.set(rect.y, (rows.get(rect.y) ?? 0) + 1);
  return [...rows.values()];
}

/** What has to hold for every layout: everything is inside, nothing lies over anything else, and every picture is in its card, below the title. */
function check(layout: PreviewLayout, room = ROOM) {
  expect(layout.width).toBeLessThanOrEqual(room.width);
  expect(layout.height).toBeLessThanOrEqual(room.height);
  const foot = layout.more > 0 ? MORE : 0;
  layout.cards.forEach(({ rect, picture }, i) => {
    expect(rect.x).toBeGreaterThanOrEqual(PANEL_PAD);
    expect(rect.y).toBeGreaterThanOrEqual(PANEL_PAD);
    expect(rect.x + rect.width).toBeLessThanOrEqual(layout.width - PANEL_PAD + 0.001);
    expect(rect.y + rect.height).toBeLessThanOrEqual(layout.height - PANEL_PAD - foot + 0.001);
    expect(picture.x).toBeGreaterThanOrEqual(rect.x + CARD_PAD - 0.001);
    expect(picture.x + picture.width).toBeLessThanOrEqual(rect.x + rect.width - CARD_PAD + 0.001);
    expect(picture.y).toBeGreaterThanOrEqual(rect.y + CARD_PAD + TITLE + TITLE_GAP - 1);
    expect(picture.y + picture.height).toBeLessThanOrEqual(rect.y + rect.height - CARD_PAD + 0.001);
    for (const other of layout.cards.slice(i + 1)) {
      const beside = rect.x + rect.width <= other.rect.x || other.rect.x + other.rect.width <= rect.x;
      const below = rect.y + rect.height <= other.rect.y || other.rect.y + other.rect.height <= rect.y;
      expect(beside || below).toBe(true);
    }
  });
}

describe('the previews of the windows of an app', () => {
  it('shows one window as large as a picture gets, with its shape kept', () => {
    const layout = layoutPreviews(some(1), ROOM);
    const { rect, picture } = layout.cards[0]!;
    expect(picture.width).toBe(216);
    expect(picture.width / picture.height).toBeCloseTo(1296 / 744, 1);
    expect(rect).toEqual({ x: PANEL_PAD, y: PANEL_PAD, width: 216 + CARD_PAD * 2, height: CARD_PAD * 2 + TITLE + TITLE_GAP + 124 });
    expect(layout.width).toBe(rect.width + PANEL_PAD * 2);
    expect(layout.height).toBe(rect.height + PANEL_PAD * 2);
    expect(layout.more).toBe(0);
  });

  it('never draws a window larger than it is', () => {
    const { picture } = layoutPreviews([window(150, 90)], ROOM).cards[0]!;
    expect(picture).toMatchObject({ width: 150, height: 90 });
  });

  it('leaves room for the title beside a tall and narrow window, and puts its picture in the middle', () => {
    const { rect, picture } = layoutPreviews([window(300, 1200)], ROOM).cards[0]!;
    expect(picture.height).toBe(124);
    expect(picture.width).toBe(31);
    expect(rect.width).toBe(132 + CARD_PAD * 2);
    // To half a pixel: its place is a whole one.
    expect(Math.abs(picture.x + picture.width / 2 - (rect.x + rect.width / 2))).toBeLessThanOrEqual(0.5);
  });

  it('gives a window without a picture a place for the icon of its app', () => {
    const { picture } = layoutPreviews([window(0, 0)], ROOM).cards[0]!;
    expect(picture).toMatchObject({ width: 132, height: 124 });
    // What the core sends is not to be trusted with the shape of the page.
    check(layoutPreviews([window(Number.NaN, 5), window(-3, 900)], ROOM));
  });

  it('puts up to four beside each other, and more in even rows', () => {
    expect(rowsOf(layoutPreviews(some(4), ROOM))).toEqual([4]);
    expect(rowsOf(layoutPreviews(some(5), ROOM))).toEqual([3, 2]);
    expect(rowsOf(layoutPreviews(some(6), ROOM))).toEqual([3, 3]);
    expect(rowsOf(layoutPreviews(some(9), ROOM))).toEqual([3, 3, 3]);
    expect(rowsOf(layoutPreviews(some(12), ROOM))).toEqual([4, 4, 4]);
    for (let count = 1; count <= 24; count++) check(layoutPreviews(some(count), ROOM));
  });

  it('keeps the windows in their order, and a row that is shorter in the middle', () => {
    const windows = some(5);
    const { cards, width } = layoutPreviews(windows, ROOM);
    expect(cards.map((card) => card.window.id)).toEqual(windows.map((one) => one.id));
    const last = cards.slice(3);
    expect(last[0]!.rect.x - PANEL_PAD).toBeCloseTo(width - PANEL_PAD - (last[1]!.rect.x + last[1]!.rect.width), 0);
    expect(cards[1]!.rect.x - (cards[0]!.rect.x + cards[0]!.rect.width)).toBe(CARD_GAP);
  });

  it('uses longer rows before it makes the pictures smaller, and smaller pictures before it leaves a window out', () => {
    const wide = layoutPreviews(some(18), ROOM);
    expect(rowsOf(wide)).toEqual([6, 6, 6]);
    expect(wide.cards[0]!.picture.width).toBe(216);
    const smaller = layoutPreviews(some(24), ROOM);
    expect(smaller.cards).toHaveLength(24);
    expect(smaller.more).toBe(0);
    expect(smaller.cards[0]!.picture.width).toBeLessThan(216);
  });

  it('says how many there is no room for', () => {
    const small = { width: 700, height: 330 };
    const layout = layoutPreviews(some(24), small);
    check(layout, small);
    expect(layout.cards.length).toBeGreaterThan(0);
    expect(layout.more).toBe(24 - layout.cards.length);
    // Those the core did not send are counted too.
    expect(layoutPreviews(some(2), ROOM, 1, 6).more).toBe(6);
    check(layoutPreviews(some(24), ROOM, 1, 6));
  });

  it('shows a row whatever the room', () => {
    const layout = layoutPreviews(some(3), { width: 300, height: 40 });
    expect(rowsOf(layout)).toEqual([1]);
    expect(layout.more).toBe(2);
    expect(layoutPreviews([], ROOM)).toMatchObject({ cards: [], more: 0 });
  });

  it('puts everything on whole device pixels, whatever the scale of the display', () => {
    for (const ratio of [1, 1.25, 1.5, 1.75, 2, 2.25]) {
      const windows = [window(1536, 912), window(800, 1000), window(333, 217), window(0, 0), window(1200, 90), window(640, 480)];
      const layout = layoutPreviews(windows, ROOM, ratio);
      check(layout);
      const numbers = [layout.width, layout.height, ...layout.cards.flatMap(({ rect, picture }) => [...Object.values(rect), ...Object.values(picture)])];
      for (const css of numbers) expect(Math.abs(css * ratio - Math.round(css * ratio))).toBeLessThan(1e-6);
    }
  });
});
