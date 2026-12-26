import { describe, expect, it } from 'vitest';
import { layoutDock } from '../dock/layout';
import { defaultSettings } from '../mock/data';
import { dockGeometry, fittingSize, LEAST_FITTED } from '../dock/metrics';
import type { DragItem } from '../dock/reorder';
import type { DockPosition, Rect } from '../types';
import { besideDock, placeInDock, stripAt, takenBy, type DockStrip } from './dock';

const width = 1536;
const height = 960;
const sizes = defaultSettings().dock;
/** The shelf and the space on both sides of it, as the core has it (`reserved_depth`). */
const DEPTH = 63 + 12;

/** The strips of a dock at each edge, below a menu bar of 28. The one at the bottom is above the taskbar. */
const strips: Record<DockPosition, Rect> = {
  bottom: { x: 0, y: height - 48 - DEPTH, width, height: DEPTH },
  left: { x: 0, y: 28, width: DEPTH, height: height - 28 },
  right: { x: width - DEPTH, y: 28, width: DEPTH, height: height - 28 },
};
const at = (edge: DockPosition): DockStrip => stripAt(strips[edge], width);
const edges: DockPosition[] = ['bottom', 'left', 'right'];

const items: DragItem[] = [
  { id: 'files', kind: 'files', place: 'start' },
  { id: 'grid', kind: 'grid', place: 'start' },
  { id: 'a', kind: 'app', pinned: true, place: 'apps' },
  { id: 'b', kind: 'app', pinned: true, place: 'apps' },
  { id: 'x', kind: 'app', pinned: false, place: 'apps' },
  { id: 'sep-1', kind: 'separator', place: 'end' },
  { id: 'bin', kind: 'bin', place: 'end' },
];

/** The middle of an icon on the page, as the dock's own page draws it. */
function iconAt(edge: DockPosition, id: string, of: DragItem[] = items): { x: number; y: number } {
  const separators = of.map((item) => item.kind === 'separator');
  const { x, y, width: w, height: h } = strips[edge];
  const g = dockGeometry({ ...sizes, size: fittingSize(separators, sizes, edge === 'bottom' ? w : h) }, edge, LEAST_FITTED);
  const slot = layoutDock(separators, g, null, 0).slots[of.findIndex((item) => item.id === id)]!;
  const along = slot.start + slot.length / 2;
  return edge === 'bottom' ? { x: x + w / 2 + along, y: y + h / 2 } : { x: x + w / 2, y: y + h / 2 + along };
}
const place = (edge: DockPosition, x: number, y: number, of: DragItem[] = items) => placeInDock(at(edge), of, sizes, x, y);

describe('the strip of the dock', () => {
  it('says which edge it is at', () => {
    for (const edge of edges) expect(stripAt(strips[edge], width)).toEqual({ edge, rect: strips[edge] });
    // A taskbar at the side of the screen, with the dock beside it.
    expect(stripAt({ ...strips.left, x: 60 }, width).edge).toBe('left');
    expect(stripAt({ ...strips.right, x: strips.right.x - 60 }, width).edge).toBe('right');
  });

  it('takes the room up to its inner side, with whatever lies between it and the edge of the display', () => {
    expect(takenBy(at('bottom'), width, height)).toEqual({ left: 0, right: 0, bottom: 48 + DEPTH });
    expect(takenBy(at('left'), width, height)).toEqual({ left: DEPTH, right: 0, bottom: 0 });
    expect(takenBy(at('right'), width, height)).toEqual({ left: 0, right: DEPTH, bottom: 0 });
    expect(takenBy(stripAt({ ...strips.left, x: 60 }, width), width, height).left).toBe(60 + DEPTH);
  });

  it('takes only what lies beyond the dock while the dock is not kept in view', () => {
    // The taskbar under a dock at the bottom is still not the grid's, but the strip of the dock itself is.
    expect(takenBy(at('bottom'), width, height, false)).toEqual({ left: 0, right: 0, bottom: 48 });
    expect(takenBy(at('left'), width, height, false)).toEqual({ left: 0, right: 0, bottom: 0 });
    expect(takenBy(at('right'), width, height, false)).toEqual({ left: 0, right: 0, bottom: 0 });
    // A taskbar at the side of the screen, with the dock beside it.
    expect(takenBy(stripAt({ ...strips.left, x: 60 }, width), width, height, false).left).toBe(60);
    expect(takenBy(stripAt({ ...strips.right, x: strips.right.x - 60 }, width), width, height, false).right).toBe(60);
    expect(takenBy(null, width, height, false)).toEqual({ left: 0, right: 0, bottom: 0 });
  });

  it('takes nothing when the dock is on another display', () => {
    expect(takenBy(null, width, height)).toEqual({ left: 0, right: 0, bottom: 0 });
    expect(besideDock(null, { x: 5, y: 959 }, 50)).toEqual({ x: 5, y: 959 });
    expect(placeInDock(null, items, sizes, 700, 950)).toBeNull();
  });
});

describe('what is held near the dock', () => {
  it('stays beside it, where it can be seen, and is left alone elsewhere', () => {
    const middle = { x: 700, y: 400 };
    for (const edge of edges) expect(besideDock(at(edge), middle, 50), edge).toEqual(middle);
    expect(besideDock(at('bottom'), { x: 700, y: 950 }, 50)).toEqual({ x: 700, y: strips.bottom.y - 50 });
    expect(besideDock(at('left'), { x: 10, y: 400 }, 50)).toEqual({ x: DEPTH + 50, y: 400 });
    expect(besideDock(at('right'), { x: 1530, y: 400 }, 50)).toEqual({ x: strips.right.x - 50, y: 400 });
  });
});

describe('the place in the dock', () => {
  it('is between two icons, in front of the one that is said', () => {
    for (const edge of edges) {
      const b = iconAt(edge, 'b');
      const found = place(edge, b.x - (edge === 'bottom' ? 1 : 0), b.y - (edge === 'bottom' ? 0 : 1))!;
      const a = iconAt(edge, 'a');
      expect(found.before, edge).toBe('b');
      expect({ x: found.x, y: found.y }, edge).toEqual({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
    }
  });

  it('is the last one behind the apps that are kept', () => {
    for (const edge of edges) {
      const bin = iconAt(edge, 'bin');
      expect(place(edge, bin.x, bin.y)?.before, edge).toBeNull();
    }
  });

  it('is found from the inner side of the strip to the edge of the display, also over the taskbar', () => {
    const { x } = iconAt('bottom', 'a');
    expect(place('bottom', x - 1, strips.bottom.y - 1)).toBeNull();
    for (const y of [strips.bottom.y, height - 48, height - 1]) expect(place('bottom', x - 1, y)?.before, `${y}`).toBe('a');
    const { y } = iconAt('left', 'a');
    expect(place('left', DEPTH, y - 1)).toBeNull();
    for (const x of [DEPTH - 1, 0]) expect(place('left', x, y - 1)?.before, `${x}`).toBe('a');
    expect(place('right', strips.right.x - 1, y - 1)).toBeNull();
    for (const x of [strips.right.x, width - 1]) expect(place('right', x, y - 1)?.before, `${x}`).toBe('a');
  });

  it('is not in the corners of the display, away from the shelf', () => {
    for (const x of [0, 200, 1300, width - 1]) expect(place('bottom', x, height - 1), `${x}`).toBeNull();
    for (const y of [30, 200, 800, height - 1]) expect(place('left', 4, y), `${y}`).toBeNull();
    // An icon's length beyond the last icon still counts.
    const bin = iconAt('bottom', 'bin');
    expect(place('bottom', bin.x + 60, bin.y)).not.toBeNull();
    expect(place('bottom', bin.x + 90, bin.y)).toBeNull();
  });

  it('is right in a dock whose icons are smaller than was chosen because there are many', () => {
    const apps = Array.from({ length: 40 }, (_, i) => ({ id: `app-${i}`, kind: 'app', pinned: true, place: 'apps' as const }));
    const many: DragItem[] = [items[0]!, items[1]!, ...apps, items[6]!];
    for (const edge of edges) {
      const icon = iconAt(edge, 'app-39', many);
      expect(place(edge, icon.x - (edge === 'bottom' ? 1 : 0), icon.y - (edge === 'bottom' ? 0 : 1), many)?.before, edge).toBe('app-39');
    }
  });
});

describe('the place in a dock that has no App Grid icon, and none of the other items at its start', () => {
  const bare: DragItem[] = [items[2]!, items[3]!, items[4]!, items[5]!, items[6]!];
  const where = (edge: DockPosition, x: number, y: number) => placeInDock(at(edge), bare, sizes, x, y);

  it('is between two icons, in front of the one that is said, and in front of all at the start', () => {
    for (const edge of edges) {
      const [a, b] = [iconAt(edge, 'a', bare), iconAt(edge, 'b', bare)];
      const nearA = { x: a.x - (edge === 'bottom' ? 1 : 0), y: a.y - (edge === 'bottom' ? 0 : 1) };
      expect(where(edge, nearA.x, nearA.y)?.before, edge).toBe('a');
      const found = where(edge, b.x - (edge === 'bottom' ? 1 : 0), b.y - (edge === 'bottom' ? 0 : 1))!;
      expect(found.before, edge).toBe('b');
      expect({ x: found.x, y: found.y }, edge).toEqual({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
    }
  });

  it('is behind the last app that is kept, and takes the dock\'s own settings into account (a gap to the edge changes where the icons are)', () => {
    for (const edge of edges) {
      const bin = iconAt(edge, 'bin', bare);
      expect(where(edge, bin.x, bin.y)?.before, edge).toBeNull();
    }
  });
});
