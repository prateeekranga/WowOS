import { describe, expect, it } from 'vitest';
import type { Tile } from '../../lib/grid/arrange';
import type { MenuEntry } from '../../lib/types';
import { gridMenu, type GridFacts } from './menus';

const notes: Tile = { kind: 'app', key: 'notes', name: 'Notes' };
const work: Tile = { kind: 'folder', key: 'f1', name: 'Work', apps: [{ kind: 'app', key: 'mail', name: 'Mail' }] };

const facts = (over: Partial<GridFacts> = {}): GridFacts => ({
  index: 3,
  count: 9,
  arranges: true,
  inside: false,
  folders: [],
  kept: null,
  sorted: false,
  undo: false,
  hidden: false,
  ...over,
});

const ids = (entries: MenuEntry[]) => entries.map((entry) => ('id' in entry ? entry.id : entry.type));
const row = (tile: Tile | null, id: string, over?: Partial<GridFacts>) => {
  const found = gridMenu(tile, facts(over)).entries.find((entry) => 'id' in entry && entry.id === id);
  return found && 'id' in found ? found : undefined;
};

describe('the menu of an app in the App Grid', () => {
  it('has all that can be done by dragging it', () => {
    const { label, entries } = gridMenu(notes, facts({ folders: [{ key: 'f1', name: 'Work' }, { key: 'f2', name: 'Play: 2' }] }));
    expect(label).toBe('Notes');
    expect(ids(entries)).toEqual(['open', 'separator', 'keep', 'separator', 'move:left', 'move:right', 'separator', 'new-folder', 'add:f1', 'add:f2', 'separator', 'hide']);
    expect(row(notes, 'add:f2', { folders: [{ key: 'f2', name: 'Play: 2' }] })!.label).toBe('Add to Play: 2');
  });

  it('takes it out of the folder that it is in, instead of putting it into another', () => {
    expect(ids(gridMenu(notes, facts({ inside: true, folders: [{ key: 'f1', name: 'Work' }] })).entries)).toEqual([
      'open',
      'separator',
      'keep',
      'separator',
      'move:left',
      'move:right',
      'take-out',
      'separator',
      'hide',
    ]);
  });

  it('says whether the dock keeps it, and says nothing about that for the file manager, which is always there', () => {
    expect(row(notes, 'keep')).toMatchObject({ label: 'Keep in Dock', checked: false });
    expect(row(notes, 'keep', { kept: 'kept' })!.checked).toBe(true);
    expect(ids(gridMenu(notes, facts({ kept: 'always' })).entries).slice(0, 3)).toEqual(['open', 'separator', 'move:left']);
  });

  it('cannot move the first one further left or the last one further right', () => {
    const ends = (index: number) => [row(notes, 'move:left', { index })!.disabled, row(notes, 'move:right', { index })!.disabled];
    expect(ends(0)).toEqual([true, false]);
    expect(ends(4)).toEqual([false, false]);
    expect(ends(8)).toEqual([false, true]);
    // The keys that do the same.
    expect([row(notes, 'move:left')!.hint, row(notes, 'move:right')!.hint]).toEqual(['Ctrl+←', 'Ctrl+→']);
  });

  it('moves nothing among the apps that were found for a text', () => {
    expect(ids(gridMenu(notes, facts({ arranges: false, folders: [{ key: 'f1', name: 'Work' }] })).entries)).toEqual([
      'open',
      'separator',
      'keep',
      'separator',
      'hide',
    ]);
  });

  it('hides it from the grid, and shows it again when it is one that a typed text found while it is hidden', () => {
    expect(row(notes, 'hide')).toMatchObject({ label: 'Hide from App Grid' });
    expect(row(notes, 'unhide')).toBeUndefined();
    expect(row(notes, 'unhide', { hidden: true })).toMatchObject({ label: 'Show in App Grid' });
    expect(row(notes, 'hide', { hidden: true })).toBeUndefined();
    // Last in the menu, after a separator, and the same whether or not it can be moved.
    for (const over of [{}, { arranges: false }, { inside: true }, { kept: 'always' as const }]) {
      expect(ids(gridMenu(notes, facts(over)).entries).slice(-2), JSON.stringify(over)).toEqual(['separator', 'hide']);
    }
  });
});

describe('the menu of a folder', () => {
  it('opens, moves, names and undoes it, and never puts it into another folder or the dock', () => {
    const { label, entries } = gridMenu(work, facts({ folders: [{ key: 'f1', name: 'Work' }, { key: 'f2', name: 'Play' }] }));
    expect(label).toBe('Work');
    expect(ids(entries)).toEqual(['open', 'separator', 'move:left', 'move:right', 'separator', 'rename', 'ungroup']);
    // A folder is not hidden, only its apps are one by one.
    expect(row(work, 'hide')).toBeUndefined();
    expect(row(work, 'rename')!.hint).toBe('F2');
  });
});

describe('the menu of the empty part', () => {
  it('sorts by name unless everything is, and undoes when there is something to undo', () => {
    expect(ids(gridMenu(null, facts()).entries)).toEqual(['sort', 'undo']);
    expect([row(null, 'sort')!.disabled, row(null, 'undo')!.disabled]).toEqual([false, true]);
    expect([row(null, 'sort', { sorted: true })!.disabled, row(null, 'undo', { undo: true })!.disabled]).toEqual([true, false]);
  });
});
