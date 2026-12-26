import { bridge, type Bridge } from '../../lib/bridge';
import type { ShownPlace } from '../../lib/dock/items';
import { MOST_FOLDERS, folderIds, isFixed, neighbourBefore, orderWith } from '../../lib/dock/reorder';
import { isUpright } from '../../lib/dock/side';
import { forceQuit } from '../../lib/force-quit';
import { t } from '../../lib/strings';
import type { DockItem, DockPosition, MenuEntry, MenuModel, ShellState } from '../../lib/types';

const sep: MenuEntry = { type: 'separator' };

/** WowOS's own items that the person can take out of the dock, which is a setting of its own for each (`dock.items.*`). */
const OWN = ['files', 'grid', 'downloads', 'bin', 'today'] as const;
type Own = (typeof OWN)[number];

/**
 * Which of WowOS's own items this is, or null for one of the person's apps, a separator and a folder that is kept. The Files icon is an app of the core's
 * list: it is the one that stands at the start or the end of the dock and not among the apps (`place`, from `shownItems`), so an item that is given
 * without its place is never taken for it.
 */
export function ownOf(item: DockItem & { place?: ShownPlace }): Own | null {
  if (item.kind === 'app') return item.place === 'start' || item.place === 'end' ? 'files' : null;
  return (OWN as readonly string[]).includes(item.kind) ? (item.kind as Own) : null;
}
/** In the order they have on the screen. */
const POSITIONS: DockPosition[] = ['left', 'bottom', 'right'];

/**
 * The way to reorder without dragging, which a keyboard, a switch or a single finger cannot do. Only the pinned apps after the App
 * Grid and the kept folders have an order of their own; with one alone there is nowhere to go, so no rows. The file manager's slot,
 * which the core fills with an app while it has windows open, is pinned too but comes before the grid: it is not one of them, and its
 * rows would stay off for ever.
 */
function moveRows(s: ShellState, id: string): MenuEntry[] {
  if (orderWith(s.dock, id).length < 2) return [];
  // At the side of the screen the icons are one below the other: "left" is up there.
  const upright = isUpright(s.dockEdge);
  return [
    { id: 'move:left', label: t(upright ? 'dock.moveUp' : 'dock.moveLeft'), disabled: neighbourBefore(s.dock, id, 'left') === undefined },
    { id: 'move:right', label: t(upright ? 'dock.moveDown' : 'dock.moveRight'), disabled: neighbourBefore(s.dock, id, 'right') === undefined },
  ];
}

/**
 * The menu for a right-click in the dock. `item` is null for the shelf itself.
 * `force` (Shift held) offers Force Quit in place of Quit.
 */
export function dockMenu(item: (DockItem & { place?: ShownPlace }) | null, s: ShellState, force: boolean): MenuModel {
  const entries: MenuEntry[] = [];
  /** The entry that takes one of WowOS's own items out of the dock: it writes `off` for it, and Settings puts it back. */
  const own = item === null ? null : ownOf(item);
  const takeOut: MenuEntry[] = own ? [sep, { id: `remove-item:${own}`, label: t('dock.dragRemove') }] : [];

  if (item === null || item.kind === 'separator') {
    entries.push(
      { id: 'setting:magnify', label: t('dock.magnify'), checked: s.settings.dock.magnify },
      { id: 'setting:minimizeOnClick', label: t('dock.minimizeOnClick'), checked: s.settings.dock.minimizeOnClick },
      sep,
      { type: 'heading', label: t('dock.position') },
      ...POSITIONS.map((at) => ({ id: `position:${at}`, label: t(`dock.position.${at}`), checked: s.settings.dock.position === at, radio: true })),
      sep,
      { id: 'add-folder', label: t('dock.addFolder'), disabled: folderIds(s.dock).length >= MOST_FOLDERS },
      { id: 'dock-settings', label: t('dock.settings') },
    );
  } else if (item.kind === 'app') {
    if (item.elevated) entries.push({ type: 'heading', label: t('app.elevated') }, sep);
    if (item.windows.length > 0) {
      for (const w of item.windows) {
        // One of a set, of which exactly one is the window in front: a radio button, not a check box.
        entries.push({ id: `win:${w.id}`, label: w.title || item.name, checked: w.focused, radio: true });
      }
      entries.push(sep, { id: 'all-windows', label: t('dock.allWindows') });
    }
    entries.push(item.running ? { id: 'new-window', label: t('dock.newWindow') } : { id: 'open', label: t('dock.open') });
    // The file manager is always there.
    if (!isFixed(s.dock, item.id)) entries.push(sep, { id: item.pinned ? 'pin:off' : 'pin:on', label: t('dock.keep'), checked: item.pinned });
    entries.push(...takeOut, ...moveRows(s, item.id));
    if (item.running) {
      entries.push(
        sep,
        { id: 'hide', label: t('dock.hide'), disabled: item.elevated },
        force
          ? { id: 'force-quit', label: t('dock.forceQuit'), danger: true, disabled: item.elevated }
          : { id: 'quit', label: t('dock.quit'), disabled: item.elevated },
      );
    }
  } else if (item.kind === 'bin') {
    entries.push(
      { id: 'open', label: t('dock.openBin') },
      sep,
      { id: 'empty-bin', label: t('dock.emptyBin'), disabled: item.full === false },
      ...takeOut,
    );
  } else if (item.kind === 'downloads' || item.kind === 'folder') {
    entries.push(
      { id: 'open', label: t('dock.openFolder') },
      sep,
      { id: 'setting:newestFiles', label: t('dock.newestFiles'), checked: s.settings.dock.newestFiles },
      ...takeOut,
    );
    if (item.kind === 'folder') entries.push(sep, { id: 'remove-folder', label: t('dock.dragRemove') }, ...moveRows(s, item.id));
  } else {
    // The tile of the date opens the Today panel, which only the page can do (it is no item of the core's); the page answers that choice itself.
    entries.push({ id: item.kind === 'today' ? 'today' : 'open', label: t('dock.open') }, ...takeOut);
  }

  // The menu's name for assistive technology: the app it is for, or the dock for the shelf itself.
  return { minWidth: 190, label: item === null || item.kind === 'separator' ? t('dock.label') : item.name, entries };
}

/**
 * Carries out a choice from `dockMenu`. The core can refuse (a pin it does not know, an app that has just
 * quit); there is nothing the person can do about that, so it is logged and the dock goes on showing what the
 * core says. `b` is the bridge to ask; it is a parameter so that the choices can be tested.
 */
export async function runDockChoice(choice: string, item: DockItem | null, s: ShellState, b: Pick<Bridge, 'invoke'> = bridge()): Promise<void> {
  const [verb, arg = ''] = choice.split(':');
  const id = item?.id;

  try {
    switch (verb) {
      case 'open':
        if (item?.kind === 'app') await b.invoke('activate_app', { id });
        else if (id) await b.invoke('open_item', { id });
        break;
      case 'new-window':
        await b.invoke('launch_app', { id });
        break;
      case 'win':
        await b.invoke('activate_window', { id: Number(arg) });
        break;
      case 'all-windows':
        await b.invoke('show_windows', { id });
        break;
      case 'pin':
        await b.invoke('pin_app', { id, pinned: arg === 'on' });
        break;
      case 'move': {
        // The order may have changed since the menu opened, so the neighbour is found again from the dock as it is.
        if (!id || (arg !== 'left' && arg !== 'right')) break;
        const before = neighbourBefore(s.dock, id, arg);
        if (before !== undefined) await b.invoke(item.kind === 'folder' ? 'move_dock_folder' : 'move_dock_app', { id, before });
        break;
      }
      case 'add-folder':
        // Answers when the person has chosen one, or none.
        await b.invoke('add_dock_folder');
        break;
      case 'remove-folder':
        await b.invoke('remove_dock_folder', { id });
        break;
      case 'remove-item':
        // Where one of WowOS's own items stands is a setting; off takes it out, and the page for the dock puts it back.
        if ((OWN as readonly string[]).includes(arg)) await b.invoke('set_setting', { path: `dock.items.${arg}`, value: 'off' });
        break;
      case 'hide':
        await b.invoke('hide_app', { id });
        break;
      case 'quit':
        await b.invoke('quit_app', { id, force: false });
        break;
      case 'force-quit':
        // The core asks first, in a window of its own, with the words sent here, and will not ask without them.
        if (item?.kind === 'app') await forceQuit(b, item.id, item.name);
        break;
      case 'empty-bin':
        await b.invoke('run_action', { id: 'empty-bin' });
        break;
      case 'setting': {
        const key = arg as 'magnify' | 'minimizeOnClick' | 'newestFiles';
        await b.invoke('set_setting', { path: `dock.${key}`, value: !s.settings.dock[key] });
        break;
      }
      case 'position':
        await b.invoke('set_setting', { path: 'dock.position', value: arg });
        break;
      case 'dock-settings':
        // The page of the dock itself, not the first one.
        await b.invoke('run_action', { id: 'settings:dock' });
        break;
    }
  } catch (error) {
    console.warn('dock: the core did not carry out', choice, error);
  }
}
