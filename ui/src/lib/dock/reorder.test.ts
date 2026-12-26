import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { layoutDock, parted, type DockMetrics } from './layout';
import {
  DRAG_START,
  MOST_FOLDERS,
  canDrag,
  clickTarget,
  dragThreshold,
  folderIds,
  folderPlace,
  folderRange,
  isFixed,
  isOut,
  landing,
  movableRange,
  movePin,
  neighbourBefore,
  orderWith,
  pinnedIds,
  planDrop,
  removeDistance,
  type DragItem,
} from './reorder';
import { shownItems, type ShownPlace } from './items';
import { defaultSettings } from '../mock/data';
import type { DockItem } from '../types';

const m: DockMetrics = { tile: 48, gap: 6, pad: 8, separator: 12, maxScale: 1.8, range: 2.6 };

const app = (id: string, pinned: boolean, place: ShownPlace = 'apps'): DragItem => ({ id, kind: 'app', pinned, place });

/** Files, App Grid, three pinned apps, two running apps that are not pinned, then the fixed end: the dock as it is shown to a person who has chosen nothing. */
const dock: DragItem[] = [
  { id: 'files', kind: 'files', place: 'start' },
  { id: 'grid', kind: 'grid', place: 'start' },
  app('a', true),
  app('b', true),
  app('c', true),
  app('x', false),
  app('y', false),
  { id: 'sep-1', kind: 'separator', place: 'end' },
  { id: 'downloads', kind: 'downloads', place: 'end' },
  { id: 'bin', kind: 'bin', place: 'end' },
];

const folder = (id: string): DragItem => ({ id, kind: 'folder', place: 'end' });
/** The same dock with three folders that are kept there. */
const withFolders: DragItem[] = [...dock.slice(0, 8), folder('f'), folder('g'), folder('h'), ...dock.slice(8)];

const slotsOf = (items: readonly DragItem[]) =>
  layoutDock(
    items.map((i) => i.kind === 'separator'),
    m,
    null,
    0,
  ).slots;

const ids = (items: readonly DragItem[], order: number[]) => order.map((i) => items[i]!.id);
const centre = (items: readonly DragItem[], id: string) => {
  const s = slotsOf(items)[items.findIndex((i) => i.id === id)]!;
  return s.start + s.length / 2;
};
const plan = (items: readonly DragItem[], from: string, x: number, out = false) =>
  planDrop(items, slotsOf(items), m.gap, items.findIndex((i) => i.id === from), x, out);

describe('isFixed', () => {
  it('is the app in the Files place, and no other', () => {
    const files: DragItem[] = [app('explorer', true, 'start'), ...dock.slice(1)];
    expect(isFixed(files, 'explorer')).toBe(true);
    for (const id of ['a', 'x', 'grid', 'downloads', 'gone']) expect(isFixed(files, id), id).toBe(false);
    // While the file manager has no window, that place is no app.
    expect(isFixed(dock, 'files')).toBe(false);
    expect(isFixed([app('a', true)], 'a')).toBe(false);
  });
});

describe('landing', () => {
  const land = (items: readonly DragItem[], x: number) => landing(items, slotsOf(items), m.gap, x);

  it('is in front of the pinned app whose middle is beyond the pointer, in the gap before it', () => {
    for (const [id, before] of [['a', null], ['b', 'a'], ['c', 'b']] as const) {
      const at = land(dock, centre(dock, id) - 1)!;
      expect(at.before).toBe(id);
      // Between the icon before it and itself.
      expect(centre(dock, id) - at.at).toBe(m.tile / 2 + m.gap / 2);
      if (before) expect(land(dock, centre(dock, before) + 1)).toEqual(at);
    }
  });

  it('is behind the last pinned app everywhere after it: the apps that only run have no order of their own', () => {
    const end = { before: null, at: centre(dock, 'c') + m.tile / 2 + m.gap / 2 };
    for (const id of ['x', 'y', 'downloads', 'bin']) expect(land(dock, centre(dock, id)), id).toEqual(end);
    expect(land(dock, centre(dock, 'c') + 1)).toEqual(end);
    expect(land(dock, 9999)).toEqual(end);
  });

  it('is in front of the first one everywhere before it, also over the App Grid', () => {
    const first = { before: 'a', at: centre(dock, 'a') - m.tile / 2 - m.gap / 2 };
    for (const x of [-9999, centre(dock, 'files'), centre(dock, 'grid')]) expect(land(dock, x)).toEqual(first);
  });

  it('is behind the App Grid when nothing is pinned', () => {
    const none = dock.filter((item) => !item.pinned);
    expect(land(none, 0)).toEqual({ before: null, at: centre(none, 'grid') + m.tile / 2 + m.gap / 2 });
  });

  it('is where a running app that is dragged in the dock would be put as well', () => {
    for (let x = centre(dock, 'files'); x < centre(dock, 'c') + m.tile / 2; x += 7) {
      expect(land(dock, x)?.before, `${x}`).toBe(plan(dock, 'x', x)!.before);
    }
  });

  it('is nowhere in a dock that is not laid out yet, or has nothing in it', () => {
    expect(landing(dock, [], m.gap, 0)).toBeNull();
    expect(landing([], [], m.gap, 0)).toBeNull();
  });

  it('is behind the items at the start, whichever they are, and in front of everything when there are none', () => {
    const noGrid = dock.filter((item) => item.kind !== 'grid');
    expect(land(noGrid, 9999)).toEqual({ before: null, at: centre(noGrid, 'c') + m.tile / 2 + m.gap / 2 });
    const none = noGrid.filter((item) => item.kind === 'app' && !item.pinned);
    const first = slotsOf(none)[0]!;
    expect(land(none, 0)).toEqual({ before: null, at: first.start - m.gap / 2 });
    const nothingBefore = dock.filter((item) => item.place !== 'start' && !item.pinned);
    expect(land(nothingBefore, 0)).toEqual({ before: null, at: slotsOf(nothingBefore)[0]!.start - m.gap / 2 });
  });
});

describe('movableRange', () => {
  it('is the run of apps after the App Grid', () => {
    expect(movableRange(dock)).toEqual({ first: 2, end: 7 });
  });

  it('leaves out an app in the Files place, which comes before the App Grid', () => {
    const files: DragItem[] = [app('explorer', true, 'start'), ...dock.slice(1)];
    expect(movableRange(files)).toEqual({ first: 2, end: 7 });
    expect(canDrag(files, 0)).toBe(false);
  });

  it('is null when no app is shown', () => {
    expect(movableRange([dock[0]!, dock[1]!, dock[7]!, dock[8]!])).toBeNull();
    expect(movableRange([])).toBeNull();
  });

  it('is the apps wherever the App Grid is, and also when it is not there at all', () => {
    expect(movableRange(dock.filter((item) => item.kind !== 'grid'))).toEqual({ first: 1, end: 6 });
    expect(movableRange([app('a', true)])).toEqual({ first: 0, end: 1 });
  });

  it('leaves out what stands among the apps and is none of them, which cannot be dragged', () => {
    const loose: DragItem[] = [...dock.slice(0, 7), app('explorer', false, 'loose'), ...dock.slice(7)];
    expect(movableRange(loose)).toEqual({ first: 2, end: 7 });
    expect(canDrag(loose, 7)).toBe(false);
    expect(plan(loose, 'explorer', 0)).toBeNull();
  });

  it('never includes the fixed items at either end', () => {
    for (const i of [0, 1, 7, 8, 9]) expect(canDrag(dock, i)).toBe(false);
    for (const i of [2, 3, 4, 5, 6]) expect(canDrag(dock, i)).toBe(true);
  });
});

describe('planDrop for a pinned app', () => {
  it('stays put while the pointer is over its own slot', () => {
    const p = plan(dock, 'b', centre(dock, 'b'))!;
    expect(p.action).toBe('move');
    expect(p.changes).toBe(false);
    expect(ids(dock, p.order)).toEqual(['files', 'grid', 'a', 'b', 'c', 'x', 'y', 'sep-1', 'downloads', 'bin']);
  });

  it('moves right once the pointer passes the centre of the next app', () => {
    const before = plan(dock, 'a', centre(dock, 'b') - 1)!;
    expect(before.changes).toBe(false);
    const after = plan(dock, 'a', centre(dock, 'b') + 1)!;
    expect(after.changes).toBe(true);
    expect(after.before).toBe('c');
    expect(ids(dock, after.order).slice(2, 5)).toEqual(['b', 'a', 'c']);
  });

  it('moves left once the pointer passes the centre of the previous app', () => {
    const p = plan(dock, 'c', centre(dock, 'b') - 1)!;
    expect(p.before).toBe('b');
    expect(ids(dock, p.order).slice(2, 5)).toEqual(['a', 'c', 'b']);
  });

  it('lands first or last at either end, however far the pointer goes', () => {
    const first = plan(dock, 'c', -5000)!;
    expect(first.before).toBe('a');
    expect(ids(dock, first.order).slice(0, 5)).toEqual(['files', 'grid', 'c', 'a', 'b']);
    const last = plan(dock, 'a', 5000)!;
    expect(last.before).toBeNull();
    expect(ids(dock, last.order).slice(2, 5)).toEqual(['b', 'c', 'a']);
  });

  it('cannot be dropped among the running apps that are not pinned', () => {
    // The pointer is over the last running app: the app still lands after the last pinned one.
    const p = plan(dock, 'a', centre(dock, 'y'))!;
    expect(ids(dock, p.order)).toEqual(['files', 'grid', 'b', 'c', 'a', 'x', 'y', 'sep-1', 'downloads', 'bin']);
    expect(p.before).toBeNull();
  });

  it('keeps every fixed item where it is, wherever it is dropped', () => {
    for (let x = -600; x <= 600; x += 25) {
      for (const from of ['a', 'b', 'c']) {
        const p = plan(dock, from, x)!;
        const shown = ids(dock, p.order);
        expect(shown.slice(0, 2)).toEqual(['files', 'grid']);
        expect(shown.slice(7)).toEqual(['sep-1', 'downloads', 'bin']);
        expect([...p.order].sort((u, v) => u - v)).toEqual(dock.map((_, i) => i));
      }
    }
  });

  it('is removed when taken out, and the others close up', () => {
    const p = plan(dock, 'b', centre(dock, 'b'), true)!;
    expect(p.action).toBe('remove');
    expect(p.changes).toBe(true);
    // It is given no place among the running apps, which the core decides: it is listed once, at the edge
    // of the pinned apps, and the page leaves it out of the layout while it is on its way out.
    expect(ids(dock, p.order)).toEqual(['files', 'grid', 'a', 'c', 'b', 'x', 'y', 'sep-1', 'downloads', 'bin']);
  });

  it('claims no place whatever the running apps are, and lists every item once', () => {
    for (const from of ['a', 'b', 'c']) {
      const p = plan(dock, from, centre(dock, from), true)!;
      expect([...p.order].sort((u, v) => u - v)).toEqual(dock.map((_, i) => i));
      // The running apps keep their order and stay after the pinned ones.
      expect(ids(dock, p.order).filter((id) => id === 'x' || id === 'y')).toEqual(['x', 'y']);
    }
  });

  it('is one app alone in the pins: it stays when dropped anywhere, and goes when taken out', () => {
    const single: DragItem[] = [dock[0]!, dock[1]!, app('a', true), ...dock.slice(7)];
    for (const x of [-5000, centre(single, 'a'), 5000]) {
      const p = plan(single, 'a', x)!;
      expect(p.changes).toBe(false);
      expect(p.before).toBeNull();
    }
    expect(plan(single, 'a', centre(single, 'a'), true)!.action).toBe('remove');
  });
});

describe('planDrop for a running app that is not pinned', () => {
  it('stays unpinned while it is over the running apps', () => {
    const p = plan(dock, 'y', centre(dock, 'x'))!;
    expect(p.action).toBe('stay');
    expect(p.changes).toBe(false);
    expect(p.order).toEqual(dock.map((_, i) => i));
  });

  it('is pinned in front of the app it is dropped on', () => {
    const p = plan(dock, 'x', centre(dock, 'b') - 1)!;
    expect(p.action).toBe('move');
    expect(p.changes).toBe(true);
    expect(p.before).toBe('b');
    expect(ids(dock, p.order)).toEqual(['files', 'grid', 'a', 'x', 'b', 'c', 'y', 'sep-1', 'downloads', 'bin']);
  });

  it('is pinned first at the left end', () => {
    const p = plan(dock, 'y', -5000)!;
    expect(p.before).toBe('a');
    expect(ids(dock, p.order).slice(2, 7)).toEqual(['y', 'a', 'b', 'c', 'x']);
  });

  it('is pinned last when dropped on the right half of the last pinned app', () => {
    const p = plan(dock, 'y', centre(dock, 'c') + 1)!;
    expect(p.action).toBe('move');
    expect(p.before).toBeNull();
    expect(ids(dock, p.order).slice(2, 7)).toEqual(['a', 'b', 'c', 'y', 'x']);
  });

  it('is never removed by being taken out', () => {
    const p = plan(dock, 'x', centre(dock, 'x'), true)!;
    expect(p.action).toBe('stay');
  });

  it('is not pinned by being let go above the dock, over the pinned apps or anywhere', () => {
    // Lifting an icon clear of the dock is how a drag is given up. Only the same drop with the pointer
    // back at the dock's height pins it.
    for (const over of ['a', 'b', 'c']) {
      const away = plan(dock, 'x', centre(dock, over), true)!;
      expect(away.action).toBe('stay');
      expect(away.changes).toBe(false);
      expect(away.order).toEqual(dock.map((_, i) => i));
      expect(plan(dock, 'x', centre(dock, over), false)!.action).toBe('move');
    }
    for (const x of [-5000, 5000]) expect(plan(dock, 'y', x, true)!.changes).toBe(false);
  });

  it('is pinned or not by which side of the edge of the pinned apps it is dropped on', () => {
    // The pinned run ends half a gap after its last app.
    const last = slotsOf(dock)[4]!;
    const edge = last.start + last.length + m.gap / 2;
    const inside = plan(dock, 'x', edge - 0.01)!;
    expect(inside.action).toBe('move');
    expect(inside.before).toBeNull();
    expect(inside.changes).toBe(true);
    const outside = plan(dock, 'x', edge)!;
    expect(outside.action).toBe('stay');
    expect(outside.changes).toBe(false);
    expect(plan(dock, 'x', edge + 0.01)!.action).toBe('stay');
  });

  it('is pinned in front of a single pinned app, or left alone beyond it', () => {
    const single: DragItem[] = [dock[0]!, dock[1]!, app('a', true), app('x', false), ...dock.slice(7)];
    const front = plan(single, 'x', centre(single, 'a') - 1)!;
    expect(front.action).toBe('move');
    expect(front.before).toBe('a');
    expect(ids(single, front.order).slice(2, 4)).toEqual(['x', 'a']);
    const behind = plan(single, 'x', centre(single, 'a') + 1)!;
    expect(behind.action).toBe('move');
    expect(behind.before).toBeNull();
    const beyond = slotsOf(single)[2]!;
    expect(plan(single, 'x', beyond.start + beyond.length + m.gap)!.action).toBe('stay');
  });

  it('keeps every fixed item where it is, wherever it is dropped', () => {
    for (let x = -600; x <= 600; x += 25) {
      for (const from of ['x', 'y']) {
        const shown = ids(dock, plan(dock, from, x)!.order);
        expect(shown.slice(0, 2)).toEqual(['files', 'grid']);
        expect(shown.slice(7)).toEqual(['sep-1', 'downloads', 'bin']);
      }
    }
  });

  it('needs a clear move to the left of the first app when nothing is pinned', () => {
    const bare: DragItem[] = [dock[0]!, dock[1]!, app('x', false), app('y', false), ...dock.slice(7)];
    expect(plan(bare, 'x', centre(bare, 'x') - 10)!.action).toBe('stay');
    const p = plan(bare, 'y', -5000)!;
    expect(p.action).toBe('move');
    expect(p.before).toBeNull();
    expect(ids(bare, p.order).slice(2, 4)).toEqual(['y', 'x']);
  });
});

describe('planDrop for a folder that is kept in the dock', () => {
  const at = (id: string) => centre(withFolders, id);

  it('moves among the folders, as a pinned app does among the pinned ones', () => {
    expect(plan(withFolders, 'f', at('f'))).toMatchObject({ action: 'move', before: 'g', changes: false });
    const moved = plan(withFolders, 'f', at('g') + 1)!;
    expect(moved).toMatchObject({ action: 'move', before: 'h', changes: true });
    expect(ids(withFolders, moved.order).slice(7)).toEqual(['sep-1', 'g', 'f', 'h', 'downloads', 'bin']);
    expect(plan(withFolders, 'h', at('f') - 1)).toMatchObject({ action: 'move', before: 'f', changes: true });
  });

  it('goes no further than the first and the last place among them, wherever it is taken', () => {
    expect(plan(withFolders, 'g', -10_000)).toMatchObject({ action: 'move', before: 'f' });
    expect(plan(withFolders, 'g', at('a'))).toMatchObject({ action: 'move', before: 'f' });
    expect(plan(withFolders, 'g', at('bin'))).toMatchObject({ action: 'move', before: null });
    for (const x of [-10_000, at('a'), at('bin'), 10_000]) {
      const order = ids(withFolders, plan(withFolders, 'g', x)!.order);
      expect(order.slice(0, 8)).toEqual(ids(withFolders, [0, 1, 2, 3, 4, 5, 6, 7]));
      expect(order.slice(-2)).toEqual(['downloads', 'bin']);
    }
  });

  it('is taken out when it is carried away, and the others close up', () => {
    const out = plan(withFolders, 'g', at('g'), true)!;
    expect(out).toMatchObject({ action: 'remove', before: null, changes: true });
    expect(ids(withFolders, out.order.filter((i) => i !== 9)).slice(7)).toEqual(['sep-1', 'f', 'h', 'downloads', 'bin']);
    expect([...out.order].sort((a, b) => a - b)).toEqual(withFolders.map((_, i) => i));
  });

  it('stays where it is when it is the only one, and can still be taken out', () => {
    const one = [...dock.slice(0, 8), folder('f'), ...dock.slice(8)];
    for (const x of [-10_000, 0, 10_000]) expect(plan(one, 'f', x)).toMatchObject({ action: 'move', before: null, changes: false });
    expect(plan(one, 'f', 0, true)).toMatchObject({ action: 'remove', changes: true });
  });

  it('does not change where the apps go', () => {
    for (const x of [-10_000, centre(dock, 'b'), 10_000]) {
      expect(ids(withFolders, plan(withFolders, 'a', x)!.order).slice(7)).toEqual(ids(withFolders, [7, 8, 9, 10, 11, 12]));
    }
    expect(plan(withFolders, 'x', at('g'))).toMatchObject({ action: 'stay' });
  });
});

describe('folderPlace', () => {
  const place = (items: readonly DragItem[], x: number) => folderPlace(items, slotsOf(items), m.gap, x);
  const slot = (items: readonly DragItem[], id: string) => slotsOf(items)[items.findIndex((i) => i.id === id)]!;

  it('is between two folders, and as far as a quarter into each of them', () => {
    const [f, g] = [slot(withFolders, 'f'), slot(withFolders, 'g')];
    const between = { before: 'g', next: 9 };
    for (const x of [f.start + f.length * 0.76, f.start + f.length + 1, g.start + g.length * 0.24]) expect(place(withFolders, x)).toEqual(between);
  });

  it('is nowhere over the middle of a folder, which takes what is dropped on it', () => {
    for (const id of ['f', 'g', 'h', 'downloads']) {
      const s = slot(withFolders, id);
      for (const part of [0.26, 0.5, 0.74]) expect(place(withFolders, s.start + s.length * part), id).toBeNull();
    }
  });

  it('is in front of the first folder from the separator on, and behind the last one up to Downloads', () => {
    const line = slot(withFolders, 'sep-1');
    for (const x of [line.start - m.gap / 2, line.start, line.start + line.length + 1]) expect(place(withFolders, x)).toEqual({ before: 'f', next: 8 });
    expect(place(withFolders, slot(withFolders, 'downloads').start + 1)).toEqual({ before: null, next: 11 });
  });

  it('is between the separator and Downloads when no folder is there yet', () => {
    const [line, downloads] = [slot(dock, 'sep-1'), slot(dock, 'downloads')];
    for (const x of [line.start, downloads.start - 1, downloads.start + downloads.length * 0.24]) expect(place(dock, x)).toEqual({ before: null, next: 8 });
  });

  it('is nowhere among the apps, or from the middle of Downloads on', () => {
    for (const items of [dock, withFolders]) {
      const away = [-10_000, centre(items, 'a'), centre(items, 'y'), centre(items, 'downloads'), centre(items, 'bin') - 24, 10_000];
      for (const x of away) expect(place(items, x)).toBeNull();
    }
  });

  it('is found where the icons are while they are grown and stand apart', () => {
    const separators = withFolders.map((i) => i.kind === 'separator');
    const grown = parted(layoutDock(separators, m, centre(withFolders, 'g') - 27, 1), 9, 24).slots;
    const [f, g] = [grown[8]!, grown[9]!];
    expect(g.start - (f.start + f.length)).toBeCloseTo(m.gap + 24);
    for (const x of [f.start + f.length, (f.start + f.length + g.start) / 2, g.start]) {
      expect(folderPlace(withFolders, grown, m.gap, x)).toEqual({ before: 'g', next: 9 });
    }
  });

  it('is nowhere in a dock without its separator, or one that is not laid out yet', () => {
    expect(folderPlace([folder('f'), folder('g')], slotsOf([folder('f'), folder('g')]), m.gap, 0)).toBeNull();
    expect(folderPlace(withFolders, [], m.gap, 0)).toBeNull();
  });
});

describe('the folders that are kept in the dock', () => {
  it('are the run between the separator and Downloads', () => {
    expect(folderRange(withFolders)).toEqual({ first: 8, end: 11 });
    expect(folderRange(dock)).toBeNull();
    expect(folderIds(withFolders)).toEqual(['f', 'g', 'h']);
    expect(folderIds(dock)).toEqual([]);
  });

  it('can be picked up, and Downloads beside them cannot', () => {
    const can = withFolders.map((_, i) => canDrag(withFolders, i));
    expect(can).toEqual([false, false, true, true, true, true, true, false, true, true, true, false, false]);
  });

  it('have an order of their own, apart from that of the pinned apps', () => {
    expect(orderWith(withFolders, 'g')).toEqual(['f', 'g', 'h']);
    expect(orderWith(withFolders, 'b')).toEqual(['a', 'b', 'c']);
    for (const id of ['x', 'files', 'grid', 'sep-1', 'downloads', 'bin', 'nope']) expect(orderWith(withFolders, id)).toEqual([]);
  });

  it('are as many at the most as the core keeps', () => {
    const source = readFileSync(fileURLToPath(new URL('../../../../crates/wowos-shell/src/folders.rs', import.meta.url)), 'utf8');
    expect(source).toContain(`pub const MOST: usize = ${MOST_FOLDERS};`);
  });
});

describe('planDrop for anything else', () => {
  it('refuses the fixed items', () => {
    for (const from of ['files', 'grid', 'sep-1', 'downloads', 'bin']) expect(plan(dock, from, 0)).toBeNull();
  });

  it('refuses an app in the Files place', () => {
    const files: DragItem[] = [app('explorer', true, 'start'), ...dock.slice(1)];
    expect(plan(files, 'explorer', 0)).toBeNull();
  });
});

describe('removing by dragging out', () => {
  it('puts the line above the shelf, inside the window', () => {
    expect(removeDistance(48, 72)).toBe(19);
    expect(removeDistance(48, 38)).toBe(19);
    // A short window leaves less room, but the line stays clear of its top edge.
    expect(removeDistance(96, 32)).toBe(20);
    expect(removeDistance(24, 41)).toBe(10);
    // Never so small that a wobble reaches it, even in a very short window.
    expect(removeDistance(48, 10)).toBe(10);
  });

  it('takes a few pixels back down to change its mind', () => {
    const top = 70;
    expect(isOut(90, top, 24, false)).toBe(false);
    expect(isOut(95, top, 24, false)).toBe(true);
    expect(isOut(90, top, 24, true)).toBe(true);
    expect(isOut(80, top, 24, true)).toBe(false);
  });
});

describe('movePin', () => {
  const pins = ['a', 'b', 'c', 'd'];

  it('puts an app before another', () => {
    expect(movePin(pins, 'd', 'b')).toEqual(['a', 'd', 'b', 'c']);
    expect(movePin(pins, 'a', 'c')).toEqual(['b', 'a', 'c', 'd']);
  });

  it('puts an app last when nothing is named', () => {
    expect(movePin(pins, 'a', null)).toEqual(['b', 'c', 'd', 'a']);
  });

  it('pins an app that was not pinned', () => {
    expect(movePin(pins, 'z', 'c')).toEqual(['a', 'b', 'z', 'c', 'd']);
    expect(movePin(pins, 'z', null)).toEqual(['a', 'b', 'c', 'd', 'z']);
  });

  it('puts an app last when the one it should precede is not pinned', () => {
    expect(movePin(pins, 'a', 'nope')).toEqual(['b', 'c', 'd', 'a']);
  });

  it('leaves an app alone when asked to put it before itself', () => {
    expect(movePin(pins, 'b', 'b')).toEqual(pins);
    expect(movePin(pins, 'z', 'z')).toEqual([...pins, 'z']);
  });

  it('does not change the list it was given', () => {
    const own = ['a', 'b'];
    movePin(own, 'b', 'a');
    expect(own).toEqual(['a', 'b']);
  });
});

describe('dragThreshold', () => {
  it('is the same distance for a mouse and longer for a finger or a pen', () => {
    expect(dragThreshold('mouse')).toBe(DRAG_START);
    expect(dragThreshold('touch')).toBeGreaterThan(DRAG_START);
    expect(dragThreshold('pen')).toBeGreaterThan(DRAG_START);
    expect(dragThreshold('')).toBeGreaterThan(DRAG_START);
  });
});

describe('pinnedIds', () => {
  it('lists the pinned apps of the movable range in order', () => {
    expect(pinnedIds(dock)).toEqual(['a', 'b', 'c']);
  });

  it('leaves out the running apps that are not pinned and the app in the Files place', () => {
    const files: DragItem[] = [app('explorer', true, 'start'), ...dock.slice(1)];
    expect(pinnedIds(files)).toEqual(['a', 'b', 'c']);
  });

  it('is empty when nothing can be reordered', () => {
    expect(pinnedIds([])).toEqual([]);
    expect(pinnedIds([dock[0]!, dock[1]!, dock[7]!, dock[8]!])).toEqual([]);
    expect(pinnedIds([dock[0]!, dock[1]!, app('x', false), ...dock.slice(7)])).toEqual([]);
  });
});

describe('neighbourBefore (Move Left and Move Right)', () => {
  it('moves one place left: in front of the app before it', () => {
    expect(neighbourBefore(dock, 'b', 'left')).toBe('a');
    expect(neighbourBefore(dock, 'c', 'left')).toBe('b');
  });

  it('moves one place right: in front of the app after the next one, or last', () => {
    expect(neighbourBefore(dock, 'a', 'right')).toBe('c');
    // `b` has only `c` after it, so it goes last.
    expect(neighbourBefore(dock, 'b', 'right')).toBeNull();
  });

  it('cannot go past either end', () => {
    expect(neighbourBefore(dock, 'a', 'left')).toBeUndefined();
    expect(neighbourBefore(dock, 'c', 'right')).toBeUndefined();
  });

  it('has nothing to do for an app that is not pinned, a fixed item, or an id that is not there', () => {
    for (const id of ['x', 'y', 'files', 'grid', 'sep-1', 'downloads', 'bin', 'nope']) {
      expect(neighbourBefore(dock, id, 'left')).toBeUndefined();
      expect(neighbourBefore(dock, id, 'right')).toBeUndefined();
    }
  });

  it('has nothing to do for the app in the Files place, whatever its pin says', () => {
    const files: DragItem[] = [app('explorer', true, 'start'), ...dock.slice(1)];
    expect(neighbourBefore(files, 'explorer', 'right')).toBeUndefined();
    expect(neighbourBefore(files, 'explorer', 'left')).toBeUndefined();
    // And it is not counted as a neighbour: `a` is still the first.
    expect(neighbourBefore(files, 'a', 'left')).toBeUndefined();
  });

  it('has nowhere to go for a single pinned app', () => {
    const single: DragItem[] = [dock[0]!, dock[1]!, app('a', true), ...dock.slice(7)];
    expect(neighbourBefore(single, 'a', 'left')).toBeUndefined();
    expect(neighbourBefore(single, 'a', 'right')).toBeUndefined();
  });

  it('moves a folder among the folders in the same way', () => {
    expect(neighbourBefore(withFolders, 'g', 'left')).toBe('f');
    expect(neighbourBefore(withFolders, 'f', 'right')).toBe('h');
    expect(neighbourBefore(withFolders, 'g', 'right')).toBeNull();
    // The last app is not beside the first folder, nor Downloads beside the last.
    expect(neighbourBefore(withFolders, 'f', 'left')).toBeUndefined();
    expect(neighbourBefore(withFolders, 'h', 'right')).toBeUndefined();
    expect(neighbourBefore(withFolders, 'c', 'right')).toBeUndefined();
  });

  it('gives the same list as dragging, through the pins', () => {
    const pins = ['a', 'b', 'c'];
    const step = (id: string, direction: 'left' | 'right') => {
      const before = neighbourBefore(dock, id, direction);
      return before === undefined ? pins : movePin(pins, id, before);
    };
    expect(step('a', 'right')).toEqual(['b', 'a', 'c']);
    expect(step('b', 'right')).toEqual(['a', 'c', 'b']);
    expect(step('c', 'left')).toEqual(['a', 'c', 'b']);
    expect(step('b', 'left')).toEqual(['b', 'a', 'c']);
    expect(step('a', 'left')).toEqual(pins);
    expect(step('c', 'right')).toEqual(pins);
  });

  it('moves a pinned app past the hidden pin of the file manager without disturbing it', () => {
    // The dock does not show the file manager's pin, but the list the core keeps holds it: [a, H, b, c].
    const raw = ['a', 'H', 'b', 'c'];
    const before = neighbourBefore(dock, 'a', 'right');
    expect(before).toBe('c');
    expect(movePin(raw, 'a', before!)).toEqual(['H', 'b', 'a', 'c']);
  });
});

describe('clickTarget', () => {
  it('is the icon that was pressed and released', () => {
    const at = dock.findIndex((i) => i.id === 'b');
    expect(clickTarget(dock, 'b', at)).toBe(dock[at]);
  });

  it('is nothing when the press was on something else or on nothing', () => {
    const at = dock.findIndex((i) => i.id === 'b');
    // Pressed on Downloads (which cannot be dragged) and let go over `b`.
    expect(clickTarget(dock, 'downloads', at)).toBeNull();
    // Pressed on the shelf between the icons.
    expect(clickTarget(dock, null, at)).toBeNull();
  });

  it('is nothing for a release over no icon or a separator', () => {
    expect(clickTarget(dock, 'b', -1)).toBeNull();
    expect(clickTarget(dock, 'sep-1', dock.findIndex((i) => i.kind === 'separator'))).toBeNull();
    expect(clickTarget(dock, 'b', 99)).toBeNull();
  });

  it('is nothing when the list slid and a different icon is now under the pointer', () => {
    const slid: DragItem[] = [dock[0]!, dock[1]!, app('b', true), app('a', true), ...dock.slice(4)];
    // Pressed on `a`, which was in slot 2 and is now in slot 3; slot 2 holds `b`.
    expect(clickTarget(slid, 'a', 2)).toBeNull();
    expect(clickTarget(slid, 'a', 3)).toBe(slid[3]);
  });
});

// The same cases are run by the core against its own copy of the rule (`reorder` in
// `crates/wowos-shell/src/dock_model.rs`), so the two cannot drift apart. The core writes the file.
const casesFile = fileURLToPath(new URL('../../../../crates/wowos-shell/src/dock_reorder_cases.json', import.meta.url));
interface Case {
  name: string;
  pins: string[];
  id: string;
  before: string | null;
  expect: string[] | null;
  error: boolean;
}
const cases: Case[] = existsSync(casesFile) ? (JSON.parse(readFileSync(casesFile, 'utf8')) as Case[]) : [];

describe.skipIf(cases.length === 0)(
  existsSync(casesFile)
    ? 'movePin and the core\'s table of cases'
    : 'movePin and the core\'s table of cases (SKIPPED: crates/wowos-shell/src/dock_reorder_cases.json is not there yet)',
  () => {
    it('has cases', () => {
      expect(cases.length).toBeGreaterThan(10);
    });

    for (const c of cases) {
      // A refused move never reaches the arithmetic: the core turns it away first (an empty id, the file manager).
      if (c.error) {
        it(`${c.name}: is refused by the core, so the table expects no list`, () => {
          expect(c.expect).toBeNull();
        });
        continue;
      }
      it(c.name, () => {
        const got = movePin(c.pins, c.id, c.before);
        // `expect: null` is a move that changes nothing, which the core answers with no write.
        expect(got).toEqual(c.expect ?? c.pins);
      });
    }
  },
);
