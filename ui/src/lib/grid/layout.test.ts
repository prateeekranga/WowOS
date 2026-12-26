import { describe, expect, it } from 'vitest';
import type { GridSize } from '../types';
import {
  aim,
  CELL_TOP,
  cellAt,
  DOTS,
  EDGE,
  edgeTurn,
  folderShape,
  gridShape,
  layOut,
  paginate,
  SHEET_DOTS,
  SHEET_LEAST_MARGIN,
  SHEET_MARGIN,
  SHEET_MOST,
  SHEET_SIDE,
  SHEET_TOP,
  SMALLEST_ICON,
  step,
  TOP,
  USUAL_GRID,
  type Aim,
  type GridShape,
  type GridWishes,
  type Taken,
} from './layout';

describe('gridShape', () => {
  it('fits a sensible grid on a laptop display', () => {
    const g = gridShape(1400, 700);
    expect(g).toMatchObject({ icon: 72, columns: 8, rows: 5, perPage: 40 });
  });

  it('uses smaller icons where there is little room, and never fewer than three in a row', () => {
    expect(gridShape(900, 500).icon).toBe(56);
    expect(gridShape(200, 100)).toMatchObject({ columns: 3, rows: 1 });
  });

  it('has no row that is cut off: on a low display two rows are closer together, and then there is one', () => {
    for (let height = 118; height < 900; height++) {
      const { rows, cellHeight, icon } = gridShape(1000, height);
      expect(rows * cellHeight, `${height}`).toBeLessThanOrEqual(height);
      expect(cellHeight, `${height}`).toBeGreaterThanOrEqual(icon + 40);
      if (height >= 192) expect(rows, `${height}`).toBeGreaterThanOrEqual(2);
    }
    expect(gridShape(1000, 220)).toMatchObject({ rows: 2, cellHeight: 110 });
    expect(gridShape(1000, 240)).toMatchObject({ rows: 2, cellHeight: 118 });
  });

  it('stops growing on very large displays', () => {
    expect(gridShape(5000, 3000)).toMatchObject({ columns: 8, rows: 6, icon: 84 });
  });
});

describe('paginate', () => {
  it('splits a list into pages', () => {
    expect(paginate([1, 2, 3, 4, 5], 2)).toEqual([[1, 2], [3, 4], [5]]);
  });

  it('gives one empty page for an empty list', () => {
    expect(paginate([], 10)).toEqual([[]]);
  });
});

describe('step', () => {
  // 3 columns, 6 to a page, 8 items: page one is 0..5, page two is 6 and 7.
  const go = (index: number, how: Parameters<typeof step>[4]) => step(index, 8, 3, 6, how);

  it('runs left and right through the whole list', () => {
    expect(go(2, 'right')).toBe(3);
    expect(go(5, 'right')).toBe(6);
    expect(go(7, 'right')).toBe(7);
    expect(go(6, 'left')).toBe(5);
    expect(go(0, 'left')).toBe(0);
  });

  it('keeps up and down on the page', () => {
    expect(go(1, 'down')).toBe(4);
    expect(go(4, 'down')).toBe(4);
    expect(go(4, 'up')).toBe(1);
    expect(go(1, 'up')).toBe(1);
    expect(go(6, 'up')).toBe(6);
  });

  it('lands on the end of a short last row', () => {
    // 3 columns, 9 to a page, 5 items: rows are 0 1 2 / 3 4.
    expect(step(2, 5, 3, 9, 'down')).toBe(4);
    expect(step(0, 5, 3, 9, 'down')).toBe(3);
  });

  it('starts from an end when nothing is selected', () => {
    expect(go(-1, 'right')).toBe(0);
    expect(go(-1, 'left')).toBe(7);
    expect(step(-1, 0, 3, 6, 'right')).toBe(-1);
  });

  it('goes to the first and the last icon of the whole list (Ctrl+Home and Ctrl+End)', () => {
    expect(go(-1, 'first')).toBe(0);
    expect(go(-1, 'last')).toBe(7);
    expect(go(5, 'first')).toBe(0);
    expect(go(2, 'last')).toBe(7);
    expect(go(7, 'last')).toBe(7);
    expect(go(0, 'first')).toBe(0);
    expect(step(3, 0, 3, 6, 'last')).toBe(-1);
    expect(step(-1, 0, 3, 6, 'first')).toBe(-1);
  });
});

// Four across and three down, twelve to a page; icons of 72 in cells of 140 by 134.
const SHAPE: GridShape = { columns: 4, rows: 3, perPage: 12, icon: 72, cellWidth: 140, cellHeight: 134, names: true };

describe('where an icon is', () => {
  it('counts along the rows, and starts again on each page', () => {
    expect(cellAt(0, SHAPE)).toEqual({ x: 0, y: 0 });
    expect(cellAt(6, SHAPE)).toEqual({ x: 280, y: 134 });
    expect(cellAt(12, SHAPE)).toEqual({ x: 0, y: 0 });
    expect(cellAt(17, SHAPE)).toEqual({ x: 140, y: 134 });
  });
});

describe('aim', () => {
  /** The middle of the icon in this cell, moved by some pixels. */
  const over = (index: number, dx = 0, dy = 0) => {
    const { x, y } = cellAt(index, SHAPE);
    return [x + SHAPE.cellWidth / 2 + dx, y + CELL_TOP + SHAPE.icon / 2 + dy] as const;
  };
  const go = (at: readonly [number, number], held: number, { count = 20, page = 0, takes = () => true }: { count?: number; page?: number; takes?: (index: number) => boolean } = {}): Aim =>
    aim(at[0], at[1], SHAPE, page, count, held, takes);

  it('leaves it where it is over its own place', () => {
    expect(go(over(5), 5)).toEqual({ at: 5 });
    expect(go(over(5, 60, 60), 5)).toEqual({ at: 5 });
  });

  it('goes into another icon only over the middle of it, and only if that one takes it', () => {
    expect(go(over(2), 5)).toEqual({ into: 2 });
    expect(go(over(2, 25, -30), 5)).toEqual({ into: 2 });
    expect(go(over(2), 5, { takes: () => false })).toEqual({ at: 3 });
    // Below the icon, where the name is.
    expect('at' in go(over(2, 5, 50), 5)).toBe(true);
  });

  it('goes to the side of another icon that it is on', () => {
    // From behind: the others move up by one from there.
    expect(go(over(2, -40), 5)).toEqual({ at: 2 });
    expect(go(over(2, 40), 5)).toEqual({ at: 3 });
    // From in front: what it passes closes the place it had.
    expect(go(over(8, -40), 5)).toEqual({ at: 7 });
    expect(go(over(8, 40), 5)).toEqual({ at: 8 });
  });

  it('stays with an answer once the others have made room', () => {
    for (let held = 0; held < 12; held++) {
      for (let x = -20; x < 580; x += 7) {
        for (let y = -20; y < 420; y += 11) {
          const first = aim(x, y, SHAPE, 0, 12, held, () => false);
          const place = 'at' in first ? first.at : -1;
          expect(aim(x, y, SHAPE, 0, 12, place, () => false), `held ${held}, over ${x}, ${y}`).toEqual({ at: place });
        }
      }
    }
  });

  it('goes to the end where there is no icon', () => {
    expect(go(over(10), 2, { count: 7 })).toEqual({ at: 6 });
    expect(go(over(3), 2, { count: 14, page: 1 })).toEqual({ at: 13 });
  });

  it('takes what is outside for the nearest cell', () => {
    expect(go([-300, -300], 5)).toEqual({ at: 0 });
    expect(go([5000, 20], 5)).toEqual({ at: 4 });
    expect(go([5000, 5000], 5)).toEqual({ at: 11 });
  });

  it('counts on the page in view', () => {
    expect(go(over(1, -40), 2, { page: 1 })).toEqual({ at: 12 });
    expect(go(over(1), 2, { page: 1 })).toEqual({ into: 13 });
  });
});

describe('an open folder', () => {
  it('is smaller than the grid, and grows with what is in it', () => {
    const grid = gridShape(1400, 700);
    const sizes = [1, 2, 3, 4, 6, 9, 12, 20, 40].map((count) => folderShape(count, grid));
    expect(sizes.map((s) => `${s.columns}x${s.rows}`)).toEqual(['1x1', '2x1', '3x1', '3x2', '4x2', '5x2', '5x3', '6x4', '6x4']);
    for (const s of sizes) expect(s.columns < grid.columns && s.rows < grid.rows && s.icon === grid.icon && s.perPage === s.columns * s.rows).toBe(true);
  });

  it('has a row even where the grid has little room', () => {
    expect(folderShape(9, gridShape(200, 100))).toMatchObject({ columns: 3, rows: 1, perPage: 3 });
  });
});

describe('edgeTurn', () => {
  it('turns the page at either side', () => {
    expect([0, 47, 48, 500, 952, 953, 1200].map((x) => edgeTurn(x, 1000, 48))).toEqual([-1, -1, 0, 0, 0, 1, 1]);
  });
});

// What the grid was before there was a choice, to the letter: nobody who chooses nothing sees anything change.
function was(width: number, height: number) {
  const icon = width < 1100 || height < 520 ? 56 : width < 1700 ? 72 : 84;
  const cellWidth = icon + 68;
  const roomy = icon + 62;
  const cellHeight = height < roomy * 2 && height >= (icon + 40) * 2 ? Math.floor(height / 2) : roomy;
  const columns = Math.max(3, Math.min(8, Math.floor(width / cellWidth)));
  const rows = Math.max(1, Math.min(6, Math.floor(height / cellHeight)));
  return { columns, rows, perPage: columns * rows, icon, cellWidth, cellHeight };
}

const wish = (over: Partial<GridWishes>): GridWishes => ({ ...USUAL_GRID, ...over });

describe('a grid that nobody has chosen anything for', () => {
  it('is the grid it was, for every size of room that holds a whole row', () => {
    for (let width = 150; width < 3200; width += 61) {
      for (let height = 118; height < 1700; height += 67) {
        const { names, ...shape } = gridShape(width, height);
        expect(shape, `${width} by ${height}`).toEqual(was(width, height));
        expect(names).toBe(true);
        expect(gridShape(width, height, USUAL_GRID)).toEqual(gridShape(width, height));
      }
    }
    // Where the old rules change their mind: the icon at 1100 and 1700 wide and 520 high, and the cell that is shortened to fit two rows.
    for (const [width, height] of [[1099, 519], [1100, 520], [1699, 700], [1700, 700], [1400, 2 * 134 - 1], [1400, 2 * 112], [1400, 2 * 112 - 1], [400, 150]] as const) {
      const { names, ...shape } = gridShape(width, height);
      expect(shape, `${width} by ${height}`).toEqual(was(width, height));
      expect(names).toBe(true);
    }
  });
});

describe('a room that is too low for one whole row', () => {
  it('has the row with a smaller icon, and nothing of it is cut off, down to an icon of 40', () => {
    for (const size of ['small', 'usual', 'large', 'largest'] as const) {
      for (const names of [true, false]) {
        for (let height = 80; height < 150; height++) {
          const g = gridShape(700, height, wish({ size, names }));
          const at = `${size} ${names} ${height}`;
          expect(g.rows * g.cellHeight, at).toBeLessThanOrEqual(height);
          expect(g.cellHeight, at).toBeGreaterThanOrEqual(g.icon + 40);
          expect(g.icon, at).toBeGreaterThanOrEqual(SMALLEST_ICON);
        }
      }
    }
    // The largest icons in a room of 97: they were 84 in a cell of 146.
    expect(gridShape(547, 97, wish({ size: 'largest' }))).toMatchObject({ rows: 1, icon: 57, cellHeight: 97 });
    // The columns are counted with the icon that is drawn.
    expect(gridShape(547, 97, wish({ size: 'largest' })).columns).toBe(4);
    // There is no smaller one: a room lower than that keeps the icon whole and cuts below it.
    expect(gridShape(700, 60)).toMatchObject({ rows: 1, icon: 40, cellHeight: 80 });
  });
});

/** `gridShape` as it was before it made an icon smaller for a low room. Wherever a cell fitted by it, it still has to give the same. */
function before(width: number, height: number, wishes: GridWishes) {
  const [beside, below] = wishes.names ? [68, 62] : [44, 40];
  const small = wishes.size === 'small';
  const usual = width < 1100 || height < 520 ? 56 : width < 1700 ? 72 : 84;
  let icon = Math.round(usual * { small: 0.78, usual: 1, large: 1.25, largest: 1.5 }[wishes.size]);
  if (wishes.columns) icon = Math.min(icon, Math.floor(width / wishes.columns) - 24);
  if (wishes.rows) icon = Math.min(icon, Math.floor(height / wishes.rows) - 40);
  icon = Math.max(40, icon);
  const columns = wishes.columns ? Math.max(1, Math.min(wishes.columns, Math.floor(width / (icon + 24)))) : Math.max(3, Math.min(small ? 10 : 8, Math.floor(width / (icon + beside))));
  const cellWidth = wishes.columns ? Math.floor(Math.min(width / columns, (icon + beside) * 1.35)) : icon + beside;
  const roomy = icon + below;
  const squeezed = height < roomy * 2 && height >= (icon + 40) * 2 ? Math.floor(height / 2) : roomy;
  const rows = wishes.rows ? Math.max(1, Math.min(wishes.rows, Math.floor(height / (icon + 40)))) : Math.max(1, Math.min(small ? 7 : 6, Math.floor(height / squeezed)));
  const cellHeight = wishes.rows ? Math.floor(Math.min(height / rows, (icon + below) * 1.35)) : squeezed;
  return { columns, rows, perPage: columns * rows, icon, cellWidth, cellHeight, names: wishes.names };
}
/** Every kind of wish that there is, a few of each. */
const allWishes = (['small', 'usual', 'large', 'largest'] as const).flatMap((size) =>
  [0, 4, 7, 10].flatMap((columns) => [0, 2, 5, 7].flatMap((rows) => [true, false].map((names) => wish({ size, columns, rows, names })))),
);

describe('a display on which a cell fitted before the lowest ones had a say', () => {
  it('has the same grid to the pixel, whatever was chosen', () => {
    let [same, cut] = [0, 0];
    for (const wishes of allWishes) {
      for (let width = 300; width < 2400; width += 173) {
        for (let height = 40; height < 900; height += 7) {
          const old = before(width, height, wishes);
          // A row was cut where its cell was higher than the room, or lower than the icon with its name.
          if (old.rows * old.cellHeight > height || old.cellHeight < old.icon + 40) {
            cut++;
            continue;
          }
          same++;
          expect(gridShape(width, height, wishes), `${JSON.stringify(wishes)} ${width} by ${height}`).toEqual(old);
        }
      }
    }
    expect(same).toBeGreaterThan(100_000);
    expect(cut).toBeGreaterThan(1000);
  });

  it('has the sheet of a window where it was, with its 40 pixels around it', () => {
    let [same, nearer] = [0, 0];
    for (const wishes of allWishes) {
      for (const width of [607, 683, 768, 1024, 1536]) {
        for (let height = 300; height < 900; height += 7) {
          const taken: Taken = { left: 0, right: 0, bottom: 75 };
          const [w, h] = [Math.min(SHEET_MOST.width, width - 80), Math.min(SHEET_MOST.height, height - 75 - 80)];
          const deep = h - SHEET_TOP - SHEET_DOTS;
          const old = before(w - SHEET_SIDE * 2, deep, wishes);
          const lay = layOut(width, height, taken, 'window', wishes);
          const at = `${JSON.stringify(wishes)} ${width} by ${height}`;
          if (old.rows * old.cellHeight > deep || old.cellHeight < old.icon + 40) {
            nearer++;
            expect(lay.sheet!.height, at).toBeGreaterThan(h);
          } else {
            same++;
            expect(lay.sheet, at).toMatchObject({ width: w, height: h });
            expect(lay.shape, at).toEqual(old);
          }
        }
      }
    }
    expect(same).toBeGreaterThan(10_000);
    expect(nearer).toBeGreaterThan(1000);
  });
});

describe('the size of the icons', () => {
  const room = [1400, 700] as const;
  const icon = (size: GridSize, [width, height]: readonly [number, number] = room) => gridShape(width, height, wish({ size })).icon;

  it('is a part more or less of what the display gets by itself: 0.78, 1, 1.25 and 1.5 times', () => {
    expect([icon('small'), icon('usual'), icon('large'), icon('largest')]).toEqual([56, 72, 90, 108]);
    expect([icon('small', [900, 500]), icon('usual', [900, 500]), icon('large', [900, 500]), icon('largest', [900, 500])]).toEqual([44, 56, 70, 84]);
    expect([icon('small', [2400, 1200]), icon('usual', [2400, 1200]), icon('large', [2400, 1200]), icon('largest', [2400, 1200])]).toEqual([66, 84, 105, 126]);
  });

  it('takes as many as fit, never more than 8 by 6, and 10 by 7 of the small ones', () => {
    expect(gridShape(5000, 3000, wish({ size: 'usual' }))).toMatchObject({ columns: 8, rows: 6 });
    expect(gridShape(5000, 3000, wish({ size: 'large' }))).toMatchObject({ columns: 8, rows: 6 });
    expect(gridShape(5000, 3000, wish({ size: 'small' }))).toMatchObject({ columns: 10, rows: 7, perPage: 70 });
    // Larger icons need more room each, so fewer fit.
    const counts = (['small', 'usual', 'large', 'largest'] as const).map((size) => gridShape(1400, 700, wish({ size })).perPage);
    expect(counts).toEqual([...counts].toSorted((a, b) => b - a));
    expect(new Set(counts).size).toBeGreaterThan(2);
  });

  it('keeps every cell whole, whatever the size: the icon and its name, and no cell wider or higher than the room', () => {
    for (const size of ['small', 'usual', 'large', 'largest'] as const) {
      for (let width = 300; width < 2600; width += 111) {
        for (let height = 150; height < 1400; height += 87) {
          const g = gridShape(width, height, wish({ size }));
          const at = `${size} ${width} by ${height}`;
          if (g.columns > 3) expect(g.columns * g.cellWidth, at).toBeLessThanOrEqual(width);
          if (height >= g.icon + 40) expect(g.rows * g.cellHeight, at).toBeLessThanOrEqual(height);
          expect(g.cellHeight, at).toBeGreaterThanOrEqual(g.icon + 40);
        }
      }
    }
  });
});

describe('a number of columns or rows that was chosen', () => {
  const room = [1200, 640] as const;
  const shape = (over: Partial<GridWishes>, [width, height]: readonly [number, number] = room) => gridShape(width, height, wish(over));

  it('stands: the cells are stretched or squeezed to it', () => {
    for (const columns of [4, 5, 6, 7, 8, 9, 10]) {
      const g = shape({ columns });
      expect(g.columns).toBe(columns);
      expect(g.columns * g.cellWidth, `${columns}`).toBeLessThanOrEqual(room[0]);
    }
    for (const rows of [2, 3, 4, 5, 6, 7]) {
      const g = shape({ rows });
      expect(g.rows).toBe(rows);
      expect(g.rows * g.cellHeight, `${rows}`).toBeLessThanOrEqual(room[1]);
    }
  });

  it('stretches the cells by a third at most, and squeezes them before it makes the icons smaller', () => {
    const wide = shape({ columns: 4 });
    expect(wide).toMatchObject({ icon: 72, columns: 4 });
    expect(wide.cellWidth).toBe(Math.floor(140 * 1.35));
    const tall = shape({ rows: 2 });
    expect(tall.cellHeight).toBe(Math.floor(134 * 1.35));
    // Ten across in 1200 pixels are 120 each: squeezed from 140, the icon stays.
    expect(shape({ columns: 10 })).toMatchObject({ icon: 72, cellWidth: 120 });
    // Seven down in 640 pixels are 91 each, which is the icon and 19: no room for a name. The icon gives way, to 51 and the 40 below it.
    expect(shape({ rows: 7 })).toMatchObject({ icon: 51, cellHeight: 91, rows: 7 });
  });

  it('makes the icon smaller when the cell cannot be squeezed any more, but not smaller than 40', () => {
    // 700 pixels in ten are 70 each, 24 more than the icon: 46, below the 56 that this room gives by itself.
    expect(shape({ columns: 10 }, [700, 640]).icon).toBe(46);
    const small = shape({ columns: 10, rows: 7 }, [700, 560]);
    expect(small).toMatchObject({ columns: 10, rows: 7, icon: 40 });
    expect(small.cellWidth * 10).toBeLessThanOrEqual(700);
    expect(small.cellHeight * 7).toBeLessThanOrEqual(560);
    for (const wishes of [wish({ columns: 10 }), wish({ rows: 7 }), wish({ columns: 6, rows: 4, size: 'largest' }), wish({ columns: 4, size: 'largest', names: false })]) {
      for (let width = 200; width < 2000; width += 131) {
        for (let height = 100; height < 1200; height += 97) {
          expect(gridShape(width, height, wishes).icon, `${width} by ${height}`).toBeGreaterThanOrEqual(SMALLEST_ICON);
        }
      }
    }
  });

  it('gives way only where not even icons of 40 fit, and then to what does fit', () => {
    expect(shape({ columns: 10 }, [300, 640])).toMatchObject({ icon: 40, columns: 4 });
    expect(shape({ rows: 7 }, [1200, 200])).toMatchObject({ icon: 40, rows: 2 });
    expect(shape({ rows: 7 }, [1200, 60])).toMatchObject({ rows: 1 });
    // Whatever it was, no cell is cut off, in either direction.
    for (const wishes of [wish({ columns: 10, rows: 7 }), wish({ columns: 4, rows: 2, size: 'largest' }), wish({ columns: 7, names: false })]) {
      for (let width = 250; width < 1900; width += 113) {
        for (let height = 150; height < 1100; height += 101) {
          const g = gridShape(width, height, wishes);
          const at = `${JSON.stringify(wishes)} ${width} by ${height}`;
          expect(g.columns * g.cellWidth, at).toBeLessThanOrEqual(width);
          expect(g.rows * g.cellHeight, at).toBeLessThanOrEqual(height);
          expect(g.cellWidth, at).toBeGreaterThanOrEqual(g.icon + 24);
          expect(g.cellHeight, at).toBeGreaterThanOrEqual(g.icon + 40);
        }
      }
    }
  });

  it('mixes with one left to the display: the other is what fits, with the icon that the first one allows', () => {
    const g = shape({ rows: 7 });
    expect(g.columns).toBeGreaterThanOrEqual(3);
    expect(g.columns * g.cellWidth).toBeLessThanOrEqual(room[0]);
    expect(g.cellWidth).toBe(g.icon + 68);
  });
});

describe('icons without their names', () => {
  it('stand closer: 44 at the sides and 40 below the icon', () => {
    const bare = gridShape(1400, 700, wish({ names: false }));
    expect(bare).toMatchObject({ icon: 72, cellWidth: 116, cellHeight: 112, names: false });
    expect(bare.perPage).toBeGreaterThan(gridShape(1400, 700).perPage);
    expect(gridShape(1400, 700, wish({ names: false })).columns).toBe(8);
  });

  it('keep the same arithmetic for a chosen number', () => {
    const g = gridShape(1200, 640, wish({ names: false, columns: 6, rows: 4 }));
    expect(g).toMatchObject({ columns: 6, rows: 4, icon: 72 });
    expect(g.cellWidth).toBe(Math.floor(116 * 1.35));
    expect(g.cellHeight).toBe(Math.floor(112 * 1.35));
  });
});

describe('the order of the apps does not depend on the shape', () => {
  it('goes into pages by the number to a page, and the same list comes back whatever the shapes in between were', () => {
    const apps = Array.from({ length: 83 }, (_, n) => `app${n}`);
    const flat = (pages: string[][]) => pages.flat();
    const shapes = [gridShape(1400, 700), gridShape(1400, 700, wish({ columns: 4, rows: 2 })), gridShape(1400, 700, wish({ size: 'largest', columns: 10 })), gridShape(900, 400, wish({ size: 'small' }))];
    for (const one of shapes) expect(flat(paginate(apps, one.perPage))).toEqual(apps);
    // Four across and back: the same pages as before.
    const before = paginate(apps, gridShape(1400, 700).perPage);
    paginate(apps, gridShape(1400, 700, wish({ columns: 4 })).perPage);
    expect(paginate(apps, gridShape(1400, 700).perPage)).toEqual(before);
  });
});

describe('layOut', () => {
  const none: Taken = { left: 0, right: 0, bottom: 0 };

  it('lays the grid that fills the display out as it always was', () => {
    for (const [width, height] of [
      [1536, 960],
      [1920, 1080],
      [1280, 720],
    ] as const) {
      const bottom = 75 + 48;
      const lay = layOut(width, height, { ...none, bottom }, 'screen');
      expect(lay).toMatchObject({ sheet: null, top: TOP, bottom: bottom + DOTS, centre: width / 2, find: 44, strip: { x: 0, width } });
      expect(lay.deep).toBe(height - TOP - bottom - DOTS);
      expect(lay.shape).toEqual(gridShape(Math.min(width * 0.88, width), lay.deep));
    }
    // With no dock there is room for the dots and a little more beneath them.
    expect(layOut(1000, 800, none, 'screen')).toMatchObject({ bottom: EDGE + DOTS, deep: 800 - TOP - EDGE - DOTS });
  });

  it('takes as much from the one side as the dock takes from the other, so that the icons stay in the middle', () => {
    const lay = layOut(1600, 900, { left: 90, right: 0, bottom: 0 }, 'screen');
    expect(lay.shape).toEqual(gridShape(Math.min(1600 * 0.88, 1600 - (90 + EDGE) * 2), lay.deep));
    expect(lay.turn).toEqual({ x: 90, width: 1510 });
  });

  it('puts a sheet in the middle of what the dock leaves, and everything of the grid on it', () => {
    const lay = layOut(1600, 900, { left: 0, right: 0, bottom: 120 }, 'window');
    const sheet = lay.sheet!;
    expect(sheet).toMatchObject({ width: SHEET_MOST.width, height: 780 - SHEET_MARGIN * 2 });
    expect(sheet.x).toBe((1600 - SHEET_MOST.width) / 2);
    // The room is 780 high; the sheet stands in the middle of it.
    expect(sheet.y * 2 + sheet.height).toBe(780);
    expect(lay.strip).toEqual({ x: sheet.x, width: sheet.width });
    expect(lay.turn).toEqual(lay.strip);
    expect(lay.centre).toBe(sheet.x + sheet.width / 2);
    expect(lay.find).toBeGreaterThan(sheet.y);
    expect(lay.top).toBe(sheet.y + SHEET_TOP);
    expect(lay.bottom).toBe(900 - (sheet.y + sheet.height - SHEET_DOTS));
    expect(lay.deep).toBe(sheet.height - SHEET_TOP - SHEET_DOTS);
    expect(lay.shape).toEqual(gridShape(sheet.width - SHEET_SIDE * 2, lay.deep));
    // What is on it lies in it: the cells, and a row of dots beneath them.
    const cells = lay.shape.rows * lay.shape.cellHeight;
    expect(lay.top + (lay.deep + cells) / 2).toBeLessThanOrEqual(sheet.y + sheet.height - SHEET_DOTS + 0.5);
  });

  it('is at most 1080 by 760, and smaller where the display is', () => {
    expect(layOut(3840, 2160, none, 'window').sheet).toMatchObject({ width: 1080, height: 760 });
    expect(layOut(1000, 600, none, 'window').sheet).toMatchObject({ width: 920, height: 520, x: 40, y: 40 });
    expect(layOut(12, 12, none, 'window').sheet).toMatchObject({ width: 0, height: 0 });
  });

  it('comes nearer to the edges on a display that would be too low for a row of icons otherwise, so that the row is whole', () => {
    // 1920 by 1080 and 1366 by 768 at 200 percent text, and that at 225, with the usual dock below. The largest icons are 84 there, in a cell of 146.
    for (const [width, height, size, margin, icon] of [
      [768, 432, 'usual', SHEET_MARGIN, 56],
      [768, 432, 'largest', 39, 84],
      [683, 384, 'usual', 29, 56],
      [683, 384, 'largest', 15, 84],
      [607, 341, 'usual', SHEET_LEAST_MARGIN, 56],
      [607, 341, 'largest', SHEET_LEAST_MARGIN, 78],
    ] as const) {
      const lay = layOut(width, height, { ...none, bottom: 75 }, 'window', wish({ size }));
      const at = `${height} ${size}`;
      expect(lay.sheet!.y, at).toBe(margin);
      expect(lay.shape, at).toMatchObject({ rows: 1, icon });
      expect(lay.shape.cellHeight, at).toBeLessThanOrEqual(lay.deep);
      expect(lay.shape.cellHeight, at).toBeGreaterThanOrEqual(icon + 40);
    }
  });

  it('keeps the sheet beside a dock at a side, in the room that is left', () => {
    const lay = layOut(1600, 900, { left: 110, right: 0, bottom: 0 }, 'window');
    expect(lay.sheet!.x).toBe(110 + (1490 - 1080) / 2);
    const right = layOut(1600, 900, { left: 0, right: 110, bottom: 0 }, 'window');
    expect(right.sheet!.x).toBe((1490 - 1080) / 2);
  });

  it('gives the cells of a sheet the choices too, and keeps every cell inside the sheet', () => {
    for (const wishes of [USUAL_GRID, wish({ size: 'largest' }), wish({ columns: 10 }), wish({ rows: 7, names: false })]) {
      for (const [width, height] of [
        [1280, 720],
        [1536, 864],
        [1920, 1200],
        [800, 600],
      ] as const) {
        const lay = layOut(width, height, { ...none, bottom: 110 }, 'window', wishes);
        const { sheet, shape } = lay;
        const at = `${JSON.stringify(wishes)} ${width} by ${height}`;
        expect(shape.columns * shape.cellWidth, at).toBeLessThanOrEqual(sheet!.width - SHEET_SIDE * 2);
        expect(shape.rows * shape.cellHeight, at).toBeLessThanOrEqual(lay.deep);
      }
    }
  });
});
