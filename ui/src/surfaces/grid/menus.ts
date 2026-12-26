import { chordText } from '../../lib/chord';
import type { Tile } from '../../lib/grid/arrange';
import { t } from '../../lib/strings';
import type { MenuEntry, MenuModel } from '../../lib/types';

const sep: MenuEntry = { type: 'separator' };

/** What the menu depends on. */
export interface GridFacts {
  /** The number of the app or folder among the `count` where it is. */
  index: number;
  count: number;
  /** The order is on the screen, and not what was found for a text: only then can anything be moved. */
  arranges: boolean;
  /** It is in an open folder. */
  inside: boolean;
  /** The folders that an app can go into. */
  folders: readonly { key: string; name: string }[];
  /** Whether the dock has the app: always, as the file manager, because the person keeps it there, or not. */
  kept: 'always' | 'kept' | null;
  /** Everything here is by name. */
  sorted: boolean;
  /** Something can be undone. */
  undo: boolean;
  /** The app is hidden from the grid, and is here because a text was typed that it matches. */
  hidden: boolean;
}

/**
 * The menu for a right-click on an app or a folder in the App Grid. `tile` is null for the empty part. It has all that can be done by dragging,
 * for those who cannot drag.
 */
export function gridMenu(tile: Tile | null, facts: GridFacts): MenuModel {
  if (tile === null) {
    return {
      label: t('grid.title'),
      entries: [
        { id: 'sort', label: t('grid.sort'), disabled: facts.sorted },
        { id: 'undo', label: t('grid.undo'), hint: 'Ctrl+Z', disabled: !facts.undo },
      ],
    };
  }

  const entries: MenuEntry[] = [{ id: 'open', label: t('dock.open') }];
  if (tile.kind === 'app' && facts.kept !== 'always') entries.push(sep, { id: 'keep', label: t('dock.keep'), checked: facts.kept === 'kept' });
  if (facts.arranges) {
    entries.push(
      sep,
      { id: 'move:left', label: t('dock.moveLeft'), hint: chordText('Ctrl+Left'), disabled: facts.index <= 0 },
      { id: 'move:right', label: t('dock.moveRight'), hint: chordText('Ctrl+Right'), disabled: facts.index >= facts.count - 1 },
    );
    if (tile.kind === 'folder') entries.push(sep, { id: 'rename', label: t('grid.folder.rename'), hint: 'F2' }, { id: 'ungroup', label: t('grid.folder.ungroup') });
    else if (facts.inside) entries.push({ id: 'take-out', label: t('grid.folder.takeOut') });
    else entries.push(sep, { id: 'new-folder', label: t('grid.folder.new') }, ...facts.folders.map(({ key, name }) => ({ id: `add:${key}`, label: t('grid.folder.add', { name }) })));
  }
  // Hiding is no change of the order: it is there with a text typed, where an app that is hidden has to be brought back from.
  if (tile.kind === 'app') entries.push(sep, facts.hidden ? { id: 'unhide', label: t('grid.unhide') } : { id: 'hide', label: t('grid.hide') });
  return { label: tile.name, entries };
}
