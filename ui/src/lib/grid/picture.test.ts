import { describe, expect, it } from 'vitest';
import table from '../../../../crates/wowos-shell/src/glass_steps.json';
import { dockGeometry, reservedDepth } from '../dock/metrics';
import { defaultSettings } from '../mock/data';
import type { DisplayInfo, DockPosition, Settings } from '../types';
import { pictureOf, stripOf } from './picture';

const display = (scale = 1, width = 1536, height = 960): DisplayInfo => ({
  id: 'one',
  primary: true,
  scale,
  bounds: { x: 0, y: 0, width: width * scale, height: height * scale },
  work: { x: 0, y: 28 * scale, width: width * scale, height: (height - 28) * scale },
});
const settings = (over: Partial<Settings['appGrid']> = {}, dock: Partial<Settings['dock']> = {}): Settings => {
  const s = defaultSettings();
  return { ...s, appGrid: { ...s.appGrid, ...over }, dock: { ...s.dock, ...dock } };
};
const depthOf = (s: Settings) => reservedDepth(dockGeometry(s.dock, s.dock.position));

describe('the strip of the dock on the display', () => {
  it('lies along the edge it is at, below the menu bar and in the width that it reserves', () => {
    const s = settings();
    const depth = depthOf(s);
    expect(stripOf(display(), s.dock)).toMatchObject({ edge: 'bottom', rect: { x: 0, y: 960 - depth, width: 1536, height: depth } });
    for (const edge of ['left', 'right'] as DockPosition[]) {
      const strip = stripOf(display(), { ...s.dock, position: edge });
      expect(strip.edge).toBe(edge);
      expect(strip.rect).toMatchObject({ y: 28, width: depth, height: 932, x: edge === 'left' ? 0 : 1536 - depth });
    }
  });

  it('is in CSS pixels whatever the scale of the display is', () => {
    const s = settings();
    expect(stripOf(display(1.25), s.dock).rect).toEqual(stripOf(display(1), s.dock).rect);
    expect(stripOf(display(2), s.dock).rect.width).toBe(1536);
  });
});

describe('the picture of the grid', () => {
  it('is as large as the page that the grid has, and draws a whole page of icons that lie within it', () => {
    for (const scale of [1, 1.25, 2]) {
      const picture = pictureOf(display(scale), settings());
      expect([picture.width, picture.height]).toEqual([1536, 960]);
      expect(picture.cells).toHaveLength(picture.plan.lay.shape.perPage);
      for (const cell of picture.cells) {
        expect(cell.x).toBeGreaterThanOrEqual(0);
        expect(cell.x + cell.size).toBeLessThanOrEqual(1536);
        expect(cell.y + cell.size).toBeLessThanOrEqual(960);
        expect(cell.name).not.toBeNull();
      }
    }
  });

  it('leaves the dock its strip: nothing of the grid is lower than the shelf', () => {
    const s = settings();
    const picture = pictureOf(display(), s);
    const shelf = picture.shelf!;
    const lowest = Math.max(...picture.cells.map((cell) => (cell.name?.y ?? cell.y) + 16), ...picture.dots.map((dot) => dot.y + 4));
    expect(lowest).toBeLessThanOrEqual(shelf.rect.y);
    expect(shelf.icons).toHaveLength(7);
    for (const icon of shelf.icons) {
      expect(icon.x).toBeGreaterThanOrEqual(shelf.rect.x);
      expect(icon.x + icon.width).toBeLessThanOrEqual(shelf.rect.x + shelf.rect.width);
    }
    // In the middle of the display, as the dock is.
    expect(shelf.rect.x + shelf.rect.width / 2).toBeCloseTo(768, 5);
  });

  it('puts the shelf at the side where the dock is, and the icons in the middle of what it leaves', () => {
    const s = settings({}, { position: 'left' });
    const picture = pictureOf(display(), s);
    const shelf = picture.shelf!;
    expect(shelf.rect.height).toBeGreaterThan(shelf.rect.width);
    expect(Math.min(...picture.cells.map((cell) => cell.x))).toBeGreaterThanOrEqual(depthOf(s));
    expect(Math.min(...picture.cells.map((cell) => cell.x))).toBeGreaterThan(shelf.rect.x + shelf.rect.width);
  });

  it('is the number of columns and rows that were chosen, with the names or without them, and as large icons as were asked for', () => {
    const picture = pictureOf(display(), settings({ columns: 6, rows: 3, names: false, size: 'large' }));
    const { shape } = picture.plan.lay;
    expect([shape.columns, shape.rows]).toEqual([6, 3]);
    expect(picture.cells).toHaveLength(18);
    expect(picture.cells.every((cell) => cell.name === null)).toBe(true);
    expect(picture.cells[0]!.size).toBe(shape.icon);
    expect(shape.icon).toBe(90);
    expect(new Set(picture.cells.map((cell) => cell.y)).size).toBe(3);
    expect(new Set(picture.cells.map((cell) => cell.x)).size).toBe(6);
  });

  it('has one folder among the icons, and a field for the filter above them in the middle', () => {
    const picture = pictureOf(display(), settings());
    expect(picture.cells.filter((cell) => cell.folder)).toHaveLength(1);
    expect(picture.find.x + picture.find.width / 2).toBe(768);
    expect(picture.find.y + picture.find.height).toBeLessThan(Math.min(...picture.cells.map((cell) => cell.y)));
  });

  it('shows the window in the middle as the other frame, with everything of the grid in it', () => {
    const s = settings({ frame: 'screen' });
    const window = pictureOf(display(), s, 'window');
    const screen = pictureOf(display(), s);
    expect(screen.plan.lay.sheet).toBeNull();
    const sheet = window.plan.lay.sheet!;
    expect(sheet).not.toBeNull();
    for (const cell of window.cells) {
      expect(cell.x).toBeGreaterThanOrEqual(sheet.x);
      expect(cell.x + cell.size).toBeLessThanOrEqual(sheet.x + sheet.width);
      expect(cell.y).toBeGreaterThanOrEqual(sheet.y);
      expect(cell.y + cell.size).toBeLessThanOrEqual(sheet.y + sheet.height);
    }
    expect(window.cells.length).toBeLessThanOrEqual(screen.cells.length);
    // The choice of the settings is the frame of the picture unless it is told otherwise.
    expect(pictureOf(display(), settings({ frame: 'window' })).plan.lay.sheet).toEqual(sheet);
  });

  it('has no dock where the person keeps the grid clear of it, and the grid has the room', () => {
    const kept = pictureOf(display(), settings());
    const clear = pictureOf(display(), settings({ dock: false }));
    expect(clear.shelf).toBeNull();
    expect(clear.plan.lay.deep).toBeGreaterThan(kept.plan.lay.deep);
  });

  it('is darkened by the number the core cuts the wallpaper for, and not at all for a plain colour', () => {
    for (const word of ['less', 'usual', 'more'] as const) {
      expect(pictureOf(display(), settings({ darkness: word })).dim).toEqual({ top: table.grid[word].top, bottom: table.grid[word].bottom });
    }
    expect(pictureOf(display(), settings({ background: 'plain' })).dim).toBeNull();
  });

  it('has the usual display when the computer told of none', () => {
    const picture = pictureOf(undefined, settings());
    expect([picture.width, picture.height]).toEqual([1536, 960]);
    expect(picture.shelf).toBeNull();
    expect(picture.cells.length).toBeGreaterThan(10);
  });
});
