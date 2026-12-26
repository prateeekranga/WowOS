import { describe, expect, it } from 'vitest';
import { dockGeometry, reservedDepth } from '../dock/metrics';
import { defaultSettings } from '../mock/data';
import type { DisplayInfo, Settings } from '../types';
import { DOCK_GAP, LIST_PAD, PANE_WIDTH, SIZES } from './box';
import { CLOSE_RATIO, pictureOf } from './picture';

const display = (scale = 1, width = 1536, height = 960): DisplayInfo => ({
  id: 'one',
  primary: true,
  scale,
  bounds: { x: 0, y: 0, width: width * scale, height: height * scale },
  work: { x: 0, y: 28 * scale, width: width * scale, height: (height - 28) * scale },
});
const settings = (over: Partial<Settings['search']> = {}, dock: Partial<Settings['dock']> = {}): Pick<Settings, 'bar' | 'search' | 'dock'> => {
  const s = defaultSettings();
  return { bar: s.bar, search: { ...s.search, ...over }, dock: { ...s.dock, ...dock } };
};

describe('the picture of Search', () => {
  it('is the box that Search always drew for a person who has chosen nothing: 680 wide, a field of 56 and ten rows of 44, in the middle and a fifth down', () => {
    const picture = pictureOf(display(), settings());
    expect(picture.width).toBe(1536);
    expect(picture.box).toEqual({ x: (1536 - 680) / 2, y: Math.round(960 * 0.19), width: 680, height: 56 + 10 * 44 + 12 });
    expect(picture.field).toEqual({ x: picture.box.x, y: picture.box.y, width: 680, height: 56 });
    expect(picture.lines).toHaveLength(10);
    expect(picture.pane).toBeNull();
    // The first row is the one that Enter takes, and the rows follow each other under the field without a gap.
    expect(picture.lines.map((line) => line.chosen)).toEqual([true, ...Array(9).fill(false)]);
    expect(picture.lines[0]!.rect.y).toBe(picture.box.y + 56 + 6);
    expect(picture.lines[1]!.rect.y - picture.lines[0]!.rect.y).toBe(44);
  });

  it('follows the size, the rows and the place, by the table the core is held to', () => {
    for (const size of ['small', 'usual', 'large'] as const) {
      const picture = pictureOf(display(), settings({ size, rows: 8 }));
      expect(picture.box.width).toBe(SIZES[size].width);
      expect(picture.box.height).toBe(SIZES[size].field + 8 * SIZES[size].row + 12);
      expect(picture.lines[1]!.rect.y - picture.lines[0]!.rect.y).toBe(SIZES[size].row);
    }
    const at = (place: Settings['search']['place']) => pictureOf(display(), settings({ place })).box.y;
    expect(at('bar')).toBe(28 + 12);
    expect(at('high')).toBe(Math.round(960 * 0.19));
    expect(at('middle')).toBe(Math.round(960 * 0.36));
  });

  it('puts the pane beside the list for the look that has it, and makes the box wider by what the pane is wide', () => {
    const list = pictureOf(display(), settings({ look: 'list' }));
    const preview = pictureOf(display(), settings({ look: 'preview' }));
    expect(preview.box.width - list.box.width).toBe(PANE_WIDTH);
    expect(preview.pane).toEqual({ x: preview.box.x + 680, y: preview.box.y + 56, width: PANE_WIDTH, height: preview.box.height - 56 });
    // The rows keep to the list, and the middle of the box stays where it was.
    for (const line of preview.lines) expect(line.rect.x + line.rect.width).toBeLessThanOrEqual(preview.pane!.x);
    expect(preview.box.x + preview.box.width / 2).toBe(list.box.x + list.box.width / 2);
  });

  it('draws either look when asked, whichever is set, and both close-ups have the same frame, as wide for its height as a card is', () => {
    const set = settings({ look: 'list' });
    const asPreview = pictureOf(display(), set, 'preview');
    expect(asPreview.pane).not.toBeNull();
    expect(pictureOf(display(), set).close).toEqual(asPreview.close);
    const close = asPreview.close;
    expect(close.width / close.height).toBeCloseTo(CLOSE_RATIO, 5);
    // The widest box is inside it, with room for its shadow, and so is the top of the box.
    expect(close.x).toBeLessThan(asPreview.box.x);
    expect(close.x + close.width).toBeGreaterThan(asPreview.box.x + asPreview.box.width);
    expect(close.y).toBeLessThan(asPreview.box.y);
  });

  it('holds the frame of the close-up on the display, and the tallest box in it, at each size', () => {
    for (const size of ['small', 'usual', 'large'] as const) {
      for (const place of ['bar', 'high', 'middle'] as const) {
        const { close, box } = pictureOf(display(), settings({ size, place, rows: 12, look: 'preview' }));
        expect(close.y, `${size} ${place}`).toBeGreaterThanOrEqual(0);
        expect(close.y + close.height, `${size} ${place}`).toBeLessThanOrEqual(960);
        expect(box.y + box.height, `${size} ${place}`).toBeLessThanOrEqual(close.y + close.height);
      }
    }
  });

  it('is in CSS pixels whatever the scale of the display is', () => {
    // A whole pixel of the display is a fraction of a CSS pixel at 1.25, so the top may differ by less than one.
    const [at1, at125] = [pictureOf(display(1), settings()).box, pictureOf(display(1.25), settings()).box];
    expect(at125).toMatchObject({ x: at1.x, width: at1.width, height: at1.height });
    expect(Math.abs(at125.y - at1.y)).toBeLessThan(1);
    expect(pictureOf(display(2), settings()).width).toBe(1536);
    expect(pictureOf(display(1.5), settings({ place: 'bar' })).box.y).toBeCloseTo(40, 0);
  });

  it('gives way with its rows on a display with little room, as the list does, and keeps the field', () => {
    const picture = pictureOf(display(1, 1280, 560), settings({ place: 'middle', rows: 12, size: 'large' }));
    expect(picture.lines.length).toBeGreaterThan(0);
    expect(picture.lines.length).toBeLessThan(12);
    expect(picture.box.y + picture.box.height).toBeLessThanOrEqual(560);
    expect(picture.field.height).toBe(64);
  });

  it('ends the list above the dock, with whole rows, as Search does, where the largest box in the middle would grow over it', () => {
    const asked = settings({ size: 'large', place: 'middle', rows: 12 });
    const picture = pictureOf(display(1, 1280, 800), asked);
    const dockTop = 800 - reservedDepth(dockGeometry(asked.dock));
    // The room above the dock (75 deep, and the air that the shadow needs) holds six whole rows of 50, and not eight: the rest would be hidden behind the dock.
    expect(picture.lines).toHaveLength(6);
    expect(picture.box.y + picture.box.height).toBeLessThanOrEqual(dockTop - DOCK_GAP);
    expect(picture.box.height).toBe(64 + 6 * 50 + LIST_PAD * 2);
    // With the dock at a side, or the display so high that the box does not reach it, nothing is taken away.
    expect(pictureOf(display(1, 1280, 800), settings({ size: 'large', place: 'middle', rows: 12 }, { position: 'left' })).lines).toHaveLength(8);
    expect(pictureOf(display(1, 1280, 1400), asked).lines).toHaveLength(12);
    // The usual box does not reach the dock on the usual display, so a person who changes nothing sees nothing change.
    expect(pictureOf(display(), settings()).lines).toHaveLength(10);
  });

  it('draws a computer that has told us of no display on the one of the stand-in', () => {
    const picture = pictureOf(undefined, settings());
    expect([picture.width, picture.height]).toEqual([1536, 960]);
    expect(picture.lines).toHaveLength(10);
  });
});
