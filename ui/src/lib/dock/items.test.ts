import { describe, expect, it } from 'vitest';
import { defaultSettings } from '../mock/data';
import type { DockApp, DockItem, DockSpecial, ItemPlace, Settings } from '../types';
import { TODAY_ID, shownItems, type Shown } from './items';
import { canDrag, folderIds, folderPlace, isFixed, landing, neighbourBefore, orderWith, pinnedIds, planDrop } from './reorder';
import { layoutDock, type DockMetrics } from './layout';

const special = (kind: DockSpecial['kind'], id: string = kind): DockSpecial => ({ kind, id, name: id, icon: id });
const app = (id: string, pinned: boolean): DockApp => ({
  kind: 'app',
  id,
  name: id,
  icon: id,
  pinned,
  running: !pinned,
  attention: false,
  launching: false,
  elevated: false,
  windows: [],
});

/** The core's list: Files, App Grid, three pinned apps, two running ones, the separator, two kept folders, Downloads and the Recycle Bin. */
const core: DockItem[] = [
  special('files'),
  special('grid'),
  app('a', true),
  app('b', true),
  app('c', true),
  app('x', false),
  app('y', false),
  { kind: 'separator', id: 'sep-1' },
  special('folder', 'folder:1'),
  special('folder', 'folder:2'),
  special('downloads'),
  special('bin'),
];

const dockWith = (items: Partial<Settings['dock']['items']>): Pick<Settings['dock'], 'items'> => ({ items: { ...defaultSettings().dock.items, ...items } });
const ids = (shown: readonly Shown[]) => shown.map((item) => item.id);
const places = (shown: readonly Shown[]) => shown.map((item) => item.place);
const withItems = (items: Partial<Settings['dock']['items']>) => shownItems(core, dockWith(items));

describe('shownItems', () => {
  it('is the core\'s list, item for item and in its order, for a person who has chosen nothing', () => {
    const shown = shownItems(core, defaultSettings().dock);
    expect(ids(shown)).toEqual(ids(core as Shown[]));
    expect(shown.map(({ place: _, ...item }) => item)).toEqual(core);
    expect(places(shown)).toEqual(['start', 'start', 'apps', 'apps', 'apps', 'apps', 'apps', 'end', 'end', 'end', 'end', 'end']);
  });

  it('puts each of the dock\'s own items before the apps, after them, or nowhere', () => {
    const shown = withItems({ files: 'end', grid: 'end', downloads: 'start', bin: 'off' });
    expect(ids(shown)).toEqual(['downloads', 'a', 'b', 'c', 'x', 'y', 'sep-1', 'files', 'grid', 'folder:1', 'folder:2']);
    expect(places(shown)).toEqual(['start', 'apps', 'apps', 'apps', 'apps', 'apps', 'end', 'end', 'end', 'end', 'end']);
  });

  it('keeps each group in the order Files, App Grid, Today, folders, Downloads, Recycle Bin', () => {
    expect(ids(withItems({ files: 'start', grid: 'start', today: 'start', downloads: 'start', bin: 'start' })).slice(0, 5)).toEqual([
      'files',
      'grid',
      TODAY_ID,
      'downloads',
      'bin',
    ]);
    const end = ids(withItems({ files: 'end', grid: 'end', today: 'end', downloads: 'end', bin: 'end' }));
    expect(end.slice(end.indexOf('sep-1') + 1)).toEqual(['files', 'grid', TODAY_ID, 'folder:1', 'folder:2', 'downloads', 'bin']);
  });

  it('adds the tile of the date only where it is asked for, and no id is in the list twice', () => {
    expect(ids(withItems({ today: 'off' }))).not.toContain(TODAY_ID);
    const tile = withItems({ today: 'start' })[2]!;
    expect(tile).toMatchObject({ kind: 'today', id: TODAY_ID, place: 'start' });
    for (const items of [{}, { today: 'start' }, { today: 'end' }, { files: 'end', grid: 'end', today: 'end' }] as const) {
      const all = ids(withItems(items));
      expect(new Set(all).size, JSON.stringify(items)).toBe(all.length);
    }
    // An app that has taken the id of the tile is the app's, and the tile gives way.
    const taken = shownItems([...core.slice(0, 7), app(TODAY_ID, false), ...core.slice(7)], dockWith({ today: 'start' }));
    expect(taken.filter((item) => item.id === TODAY_ID)).toMatchObject([{ kind: 'app', place: 'apps' }]);
  });

  it('has the line only when something follows it', () => {
    expect(ids(withItems({ downloads: 'off', bin: 'off' }))).toContain('sep-1');
    // The folders that are kept stand after the apps whatever is chosen, and keep the line.
    const none = shownItems(core.filter((item) => item.kind !== 'folder'), dockWith({ downloads: 'off', bin: 'off' }));
    expect(ids(none)).toEqual(['files', 'grid', 'a', 'b', 'c', 'x', 'y']);
    expect(ids(shownItems(core.filter((item) => item.kind !== 'folder'), dockWith({ downloads: 'off', bin: 'off', today: 'end' })))).toEqual([
      'files', 'grid', 'a', 'b', 'c', 'x', 'y', 'sep-1', TODAY_ID,
    ]);
  });

  it('shows an open file manager as one more running app, that is not pinned and cannot be dragged, while Files is off', () => {
    const explorer = { ...app('explorer', true), name: 'Files', icon: 'files' };
    const open = [explorer, ...core.slice(1)];
    const on = shownItems(open, defaultSettings().dock);
    expect(on[0]).toMatchObject({ id: 'explorer', pinned: true, place: 'start' });
    const off = shownItems(open, dockWith({ files: 'off' }));
    expect(ids(off)).toEqual(['grid', 'a', 'b', 'c', 'x', 'y', 'explorer', 'sep-1', 'folder:1', 'folder:2', 'downloads', 'bin']);
    expect(off.find((item) => item.id === 'explorer')).toMatchObject({ kind: 'app', pinned: false, place: 'loose' });
    expect(canDrag(off, off.findIndex((item) => item.id === 'explorer'))).toBe(false);
    // The core's list has not been touched.
    expect(open[0]).toMatchObject({ pinned: true });
    // With no window of the file manager open there is nothing to show.
    expect(ids(withItems({ files: 'off' }))).not.toContain('files');
  });

  it('copes with a core that has no App Grid in its list, and with settings that are not all there', () => {
    const without = core.filter((item) => item.kind !== 'grid');
    expect(ids(shownItems(without, defaultSettings().dock))).toEqual(ids(without as Shown[]));
    const bare = { items: {} } as unknown as Pick<Settings['dock'], 'items'>;
    expect(ids(shownItems(core, bare))).toEqual(ids(core as Shown[]));
    expect(shownItems([], defaultSettings().dock)).toEqual([]);
  });
});

describe('the rules of dragging, with WowOS\'s own items where the person has put them', () => {
  const m: DockMetrics = { tile: 48, gap: 6, pad: 8, separator: 12, maxScale: 1.8, range: 2.6 };
  const arrangements: [string, Partial<Record<keyof Settings['dock']['items'], ItemPlace>>][] = [
    ['as it is', {}],
    ['without the App Grid', { grid: 'off' }],
    ['without Files and the App Grid', { files: 'off', grid: 'off' }],
    ['with the items at the end', { files: 'end', grid: 'end' }],
    ['with Today before the apps', { today: 'start' }],
    ['with nothing but the apps and the folders', { files: 'off', grid: 'off', downloads: 'off', bin: 'off' }],
    ['with nothing but the apps', { files: 'off', grid: 'off', downloads: 'off', bin: 'off', today: 'off' }],
  ];
  const slotsOf = (shown: readonly Shown[]) =>
    layoutDock(
      shown.map((item) => item.kind === 'separator'),
      m,
      null,
      0,
    ).slots;
  const centre = (shown: readonly Shown[], id: string) => {
    const slot = slotsOf(shown)[shown.findIndex((item) => item.id === id)]!;
    return slot.start + slot.length / 2;
  };

  for (const [name, items] of arrangements) {
    describe(name, () => {
      const shown = withItems(items);
      const at = (id: string) => shown.findIndex((item) => item.id === id);

      it('can pick up the apps and the folders, and nothing else', () => {
        for (const item of shown) {
          expect(canDrag(shown, at(item.id)), item.id).toBe(['a', 'b', 'c', 'x', 'y', 'folder:1', 'folder:2'].includes(item.id));
        }
      });

      it('moves a pinned app among the pinned ones and leaves every other item where it was', () => {
        const plan = planDrop(shown, slotsOf(shown), m.gap, at('a'), centre(shown, 'c') + 1, false)!;
        expect(plan).toMatchObject({ action: 'move', before: null, changes: true });
        const order = plan.order.map((i) => shown[i]!.id);
        expect(order.filter((id) => !['a', 'b', 'c'].includes(id))).toEqual(ids(shown).filter((id) => !['a', 'b', 'c'].includes(id)));
        expect(order.filter((id) => ['a', 'b', 'c'].includes(id))).toEqual(['b', 'c', 'a']);
        // The apps stay in one run: the places before and after them did not move.
        expect(plan.order.slice(0, at('a'))).toEqual(shown.slice(0, at('a')).map((_, i) => i));
      });

      it('pins an app that is only running where it is dropped among the pinned ones, and not beyond them', () => {
        expect(planDrop(shown, slotsOf(shown), m.gap, at('x'), centre(shown, 'b') - 1, false)).toMatchObject({ action: 'move', before: 'b' });
        expect(planDrop(shown, slotsOf(shown), m.gap, at('x'), centre(shown, 'y') + 40, false)).toMatchObject({ action: 'stay' });
      });

      it('lands an app that comes from the App Grid in front of the pinned apps, or behind the last of them', () => {
        const land = (x: number) => landing(shown, slotsOf(shown), m.gap, x);
        expect(land(centre(shown, 'b') - 1)).toMatchObject({ before: 'b' });
        const last = slotsOf(shown)[at('c')]!;
        expect(land(centre(shown, 'c') + 1)).toEqual({ before: null, at: last.start + last.length + m.gap / 2 });
        expect(land(-9999)).toMatchObject({ before: 'a' });
        expect(land(9999)).toEqual({ before: null, at: last.start + last.length + m.gap / 2 });
      });

      it('takes a folder that is dragged in among the folders, after the line and the items of WowOS\'s that come before them', () => {
        const first = shown.findIndex((item) => item.kind === 'folder');
        const place = (x: number) => folderPlace(shown, slotsOf(shown), m.gap, x);
        expect(first).toBeGreaterThan(shown.findIndex((item) => item.kind === 'separator'));
        const before = slotsOf(shown)[first - 1]!;
        expect(place(before.start + before.length * 0.76)).toMatchObject({ before: 'folder:1' });
        expect(place(centre(shown, 'a'))).toBeNull();
      });

      it('has what is kept as the core has it: the pins, their order and the folders', () => {
        expect(pinnedIds(core)).toEqual(['a', 'b', 'c']);
        expect(folderIds(shown)).toEqual(['folder:1', 'folder:2']);
        expect(orderWith(core, 'b')).toEqual(['a', 'b', 'c']);
        expect(neighbourBefore(core, 'a', 'right')).toBe('c');
        expect(isFixed([{ ...app('explorer', true) }, ...core.slice(1)], 'explorer')).toBe(true);
      });
    });
  }

  it('has no line, and so no place for a folder, when nothing is left to follow the apps', () => {
    const shown = shownItems(core.filter((item) => item.kind !== 'folder'), dockWith({ files: 'off', grid: 'off', downloads: 'off', bin: 'off' }));
    expect(shown.some((item) => item.kind === 'separator')).toBe(false);
    expect(folderPlace(shown, slotsOf(shown), m.gap, 0)).toBeNull();
  });
});

describe('the name of the tile of the date', () => {
  it('is the one the page gives, which is the whole date, so that the label above the tile and a screen reader say it; empty when none is given', () => {
    const named = shownItems(core, dockWith({ today: 'start' }), 'Saturday, December 26, 2026');
    expect(named.find((item) => item.id === TODAY_ID)).toMatchObject({ kind: 'today', name: 'Saturday, December 26, 2026', icon: '' });
    expect(shownItems(core, dockWith({ today: 'start' })).find((item) => item.id === TODAY_ID)).toMatchObject({ name: '' });
  });

  it('is on no other item, and changes nothing about where anything stands', () => {
    const plain = shownItems(core, dockWith({ today: 'end' }));
    const named = shownItems(core, dockWith({ today: 'end' }), 'Saturday, December 26, 2026');
    expect(ids(named)).toEqual(ids(plain));
    expect(places(named)).toEqual(places(plain));
    expect(named.filter((item) => item.id !== TODAY_ID)).toEqual(plain.filter((item) => item.id !== TODAY_ID));
  });
});
