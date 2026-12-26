import { describe, expect, it, vi } from 'vitest';
import { TODAY_ID, shownItems } from '../../lib/dock/items';
import { MOST_FOLDERS } from '../../lib/dock/reorder';
import { initialState, mockFolder } from '../../lib/mock/data';
import type { DockApp, DockItem, DockSpecial, MenuAction, MenuEntry, ShellState } from '../../lib/types';
import { dockMenu, ownOf, runDockChoice } from './menus';

/** The stand-in dock: Files, the App Grid, ten pinned apps (the browser, notes and the code editor running), the terminal. */
const state = (): ShellState => initialState();
const appOf = (s: ShellState, id: string) => s.dock.find((i): i is DockApp => i.kind === 'app' && i.id === id)!;
const actions = (entries: MenuEntry[]): MenuAction[] => entries.filter((e): e is MenuAction => e.type === undefined || e.type === 'item');
const rowOf = (entries: MenuEntry[], id: string) => actions(entries).find((e) => e.id === id);

/** A bridge that remembers what it was asked. */
function recorder(fail = false) {
  const calls: { command: string; args: Record<string, unknown> | undefined }[] = [];
  return {
    calls,
    invoke: <T = void>(command: string, args?: Record<string, unknown>): Promise<T> => {
      calls.push({ command, args });
      return fail ? Promise.reject(new Error('refused')) : Promise.resolve(undefined as T);
    },
  };
}

describe('dockMenu: Downloads', () => {
  const downloads = (s: ShellState) => s.dock.find((i) => i.kind === 'downloads')!;

  it('opens the folder, and says what a click on it does', () => {
    const s = state();
    const { entries, label } = dockMenu(downloads(s), s, false);
    expect(label).toBe('Downloads');
    expect(entries.map((e) => ('id' in e ? e.id : e.type))).toEqual(['open', 'separator', 'setting:newestFiles', 'separator', 'remove-item:downloads']);
    expect(rowOf(entries, 'setting:newestFiles')).toMatchObject({ label: 'Show Newest Files on Click', checked: true });
    s.settings.dock.newestFiles = false;
    expect(rowOf(dockMenu(downloads(s), s, false).entries, 'setting:newestFiles')!.checked).toBe(false);
  });

  it('switches that setting to the other way, and opens the folder', async () => {
    const s = state();
    const { calls, invoke } = recorder();
    await runDockChoice('setting:newestFiles', downloads(s), s, { invoke });
    s.settings.dock.newestFiles = false;
    await runDockChoice('setting:newestFiles', downloads(s), s, { invoke });
    await runDockChoice('open', downloads(s), s, { invoke });
    expect(calls).toEqual([
      { command: 'set_setting', args: { path: 'dock.newestFiles', value: false } },
      { command: 'set_setting', args: { path: 'dock.newestFiles', value: true } },
      { command: 'open_item', args: { id: 'downloads' } },
    ]);
  });
});

describe('dockMenu: Remove from Dock, for the items that are WowOS’s own', () => {
  /** The dock as the page draws it, so that each item has the place it stands in. */
  const shown = (s: ShellState) => {
    s.settings.dock.items.today = 'start';
    return shownItems(s.dock, s.settings.dock, 'Friday, December 26, 2026');
  };
  const take = (entries: MenuEntry[]) => actions(entries).find((e) => e.id.startsWith('remove-item:'));

  it('is offered for each of the five: the entry says Remove from Dock and names the item whose place it writes', () => {
    const s = state();
    const items = shown(s);
    for (const kind of ['files', 'grid', 'downloads', 'bin', 'today'] as const) {
      const row = take(dockMenu(items.find((i) => i.kind === kind)!, s, false).entries);
      expect(row, kind).toMatchObject({ id: `remove-item:${kind}`, label: 'Remove from Dock' });
    }
  });

  it('is not offered for an app of the person, a folder that is kept (which has its own), a separator or the shelf', () => {
    const s = state();
    const items = shown(s);
    const mail = items.find((i) => i.id === 'mail')!;
    expect(take(dockMenu(mail, s, false).entries)).toBeUndefined();
    expect(take(dockMenu(null, s, false).entries)).toBeUndefined();
    expect(take(dockMenu({ kind: 'separator', id: 'sep-1' }, s, false).entries)).toBeUndefined();
    const folder = mockFolder('Projects');
    expect(take(dockMenu(folder, s, false).entries)).toBeUndefined();
  });

  it('says which of the items it is, and takes an app that stands at the start or the end for the Files icon: it is the file manager while it is open', () => {
    const s = state();
    const items = shown(s);
    expect(ownOf(items.find((i) => i.kind === 'files')!)).toBe('files');
    expect(ownOf(downloadsOf(s))).toBe('downloads');
    expect(ownOf(items.find((i) => i.id === 'mail')!)).toBeNull();
    expect(ownOf(appOf(s, 'mail'))).toBeNull();
    const explorer = { ...appOf(s, 'mail'), id: 'Microsoft.Windows.Explorer' };
    expect(ownOf({ ...explorer, place: 'start' })).toBe('files');
    expect(ownOf({ ...explorer, place: 'loose' })).toBeNull();
    expect(ownOf(explorer)).toBeNull();
  });

  it('writes off for that item and for no other, and nothing for a word that is no item of WowOS’s', async () => {
    const s = state();
    const b = recorder();
    const item = shown(s).find((i) => i.kind === 'bin')!;
    await runDockChoice('remove-item:bin', item, s, b);
    await runDockChoice('remove-item:files', null, s, b);
    await runDockChoice('remove-item:pins', item, s, b);
    await runDockChoice('remove-item', item, s, b);
    expect(b.calls).toEqual([
      { command: 'set_setting', args: { path: 'dock.items.bin', value: 'off' } },
      { command: 'set_setting', args: { path: 'dock.items.files', value: 'off' } },
    ]);
  });

  it('gives the tile of the date its own entry for Open, which only the page can answer, and Remove from Dock under it', () => {
    const s = state();
    const tile = shown(s).find((i) => i.id === TODAY_ID)!;
    const { entries, label } = dockMenu(tile, s, false);
    expect(label).toBe('Friday, December 26, 2026');
    expect(entries.map((e) => ('id' in e ? e.id : e.type))).toEqual(['today', 'separator', 'remove-item:today']);
  });
});

const downloadsOf = (s: ShellState) => s.dock.find((i) => i.kind === 'downloads')!;

describe('dockMenu: a folder that is kept in the dock', () => {
  /** The stand-in dock with these folders in front of Downloads. */
  const withFolders = (...names: string[]) => {
    const s = state();
    const folders = names.map(mockFolder);
    s.dock.splice(s.dock.findIndex((i) => i.kind === 'downloads'), 0, ...folders);
    return { s, folders };
  };
  const idsOf = (item: DockItem | null, s: ShellState) => dockMenu(item, s, false).entries.map((e) => ('id' in e ? e.id : e.type));

  it('opens it, says what a click does, and can be taken out of the dock', () => {
    const { s, folders } = withFolders('Projects');
    expect(idsOf(folders[0]!, s)).toEqual(['open', 'separator', 'setting:newestFiles', 'separator', 'remove-folder']);
    const { entries, label } = dockMenu(folders[0]!, s, false);
    expect(label).toBe('Projects');
    expect(rowOf(entries, 'remove-folder')!.label).toBe('Remove from Dock');
  });

  it('can be moved among the folders when there are others', async () => {
    const { s, folders } = withFolders('Projects', 'Pictures', 'Music');
    const [projects, pictures, music] = folders as [DockSpecial, DockSpecial, DockSpecial];
    expect(idsOf(projects, s).slice(-3)).toEqual(['remove-folder', 'move:left', 'move:right']);
    expect(rowOf(dockMenu(projects, s, false).entries, 'move:left')).toMatchObject({ label: 'Move Left', disabled: true });
    expect(rowOf(dockMenu(projects, s, false).entries, 'move:right')!.disabled).toBe(false);
    expect(rowOf(dockMenu(music, s, false).entries, 'move:right')!.disabled).toBe(true);

    const { calls, invoke } = recorder();
    await runDockChoice('move:right', projects, s, { invoke });
    await runDockChoice('move:right', pictures, s, { invoke });
    await runDockChoice('move:left', projects, s, { invoke });
    await runDockChoice('open', pictures, s, { invoke });
    await runDockChoice('remove-folder', music, s, { invoke });
    expect(calls).toEqual([
      { command: 'move_dock_folder', args: { id: projects.id, before: music.id } },
      { command: 'move_dock_folder', args: { id: pictures.id, before: null } },
      { command: 'open_item', args: { id: pictures.id } },
      { command: 'remove_dock_folder', args: { id: music.id } },
    ]);
  });

  it('is added from the menu of the shelf, as long as there is room for another', async () => {
    const { s } = withFolders('Projects');
    expect(rowOf(dockMenu(null, s, false).entries, 'add-folder')).toMatchObject({ label: 'Add Folder…', disabled: false });
    const { calls, invoke } = recorder();
    await runDockChoice('add-folder', null, s, { invoke });
    expect(calls).toEqual([{ command: 'add_dock_folder', args: undefined }]);
    const full = withFolders(...Array.from({ length: MOST_FOLDERS }, (_, i) => `Folder ${i}`)).s;
    expect(rowOf(dockMenu(null, full, false).entries, 'add-folder')!.disabled).toBe(true);
  });
});

describe('dockMenu: moving a pinned app without dragging', () => {
  it('offers Move Left and Move Right after Keep in Dock', () => {
    const s = state();
    const ids = actions(dockMenu(appOf(s, 'mail'), s, false).entries).map((e) => e.id);
    expect(ids.slice(ids.indexOf('pin:off'))).toContain('move:left');
    expect(ids.indexOf('move:left')).toBe(ids.indexOf('pin:off') + 1);
    expect(ids.indexOf('move:right')).toBe(ids.indexOf('move:left') + 1);
    const { entries } = dockMenu(appOf(s, 'mail'), s, false);
    expect(rowOf(entries, 'move:left')!.label).toBe('Move Left');
    expect(rowOf(entries, 'move:right')!.label).toBe('Move Right');
  });

  it('calls them Move Up and Move Down in a dock at the side, where they do the same', () => {
    const s = state();
    s.dockEdge = 'left';
    const { entries } = dockMenu(appOf(s, 'browser'), s, false);
    expect(rowOf(entries, 'move:left')).toMatchObject({ label: 'Move Up', disabled: true });
    expect(rowOf(entries, 'move:right')).toMatchObject({ label: 'Move Down', disabled: false });
  });

  it('turns the row off at either end', () => {
    const s = state();
    const first = dockMenu(appOf(s, 'browser'), s, false).entries;
    expect(rowOf(first, 'move:left')!.disabled).toBe(true);
    expect(rowOf(first, 'move:right')!.disabled).toBe(false);
    const last = dockMenu(appOf(s, 'settings'), s, false).entries;
    expect(rowOf(last, 'move:left')!.disabled).toBe(false);
    expect(rowOf(last, 'move:right')!.disabled).toBe(true);
  });

  it('has no such rows for an app that is not pinned, or for the fixed items', () => {
    const s = state();
    for (const item of [appOf(s, 'terminal'), ...s.dock.filter((i) => i.kind !== 'app')]) {
      const entries = dockMenu(item as DockItem, s, false).entries;
      expect(rowOf(entries, 'move:left')).toBeUndefined();
      expect(rowOf(entries, 'move:right')).toBeUndefined();
    }
  });

  it('has no such rows for the file manager in its own slot before the App Grid, which no one can move or take out', () => {
    const s = state();
    // What the core builds while a File Explorer window is open: an app item, pinned, in the first place.
    const files: DockApp = {
      kind: 'app',
      id: 'Microsoft.Windows.Explorer',
      name: 'Files',
      icon: 'files',
      pinned: true,
      running: true,
      attention: false,
      launching: false,
      elevated: false,
      windows: [],
    };
    s.dock = [files, ...s.dock.slice(1)];
    expect(s.dock[1]!.kind).toBe('grid');
    const entries = dockMenu(files, s, false).entries;
    expect(entries.map((e) => ('id' in e ? e.id : e.type))).toEqual(['new-window', 'separator', 'hide', 'quit']);
    // The apps that can be moved still have their rows, and its slot does not count as one of them.
    expect(rowOf(dockMenu(appOf(s, 'mail'), s, false).entries, 'move:left')!.disabled).toBe(false);
    expect(rowOf(dockMenu(appOf(s, 'browser'), s, false).entries, 'move:left')!.disabled).toBe(true);
  });

  it('has no such rows when there is only one pinned app, which has nowhere to go', () => {
    const s = state();
    s.dock = s.dock.filter((i) => i.kind !== 'app' || i.id === 'mail' || !i.pinned);
    const entries = dockMenu(appOf(s, 'mail'), s, false).entries;
    expect(rowOf(entries, 'move:left')).toBeUndefined();
    expect(rowOf(entries, 'move:right')).toBeUndefined();
  });
});

describe('dockMenu: the edge the dock is on', () => {
  it('is one of three, under a heading, in the menu of the shelf', async () => {
    const s = state();
    s.settings.dock.position = 'right';
    const { entries } = dockMenu(null, s, false);
    const at = entries.findIndex((e) => e.type === 'heading');
    expect(entries[at]).toEqual({ type: 'heading', label: 'Position' });
    expect(entries.slice(at + 1, at + 4)).toEqual([
      { id: 'position:left', label: 'Left', checked: false, radio: true },
      { id: 'position:bottom', label: 'Bottom', checked: false, radio: true },
      { id: 'position:right', label: 'Right', checked: true, radio: true },
    ]);
    const b = recorder();
    await runDockChoice('position:left', null, s, b);
    expect(b.calls).toEqual([{ command: 'set_setting', args: { path: 'dock.position', value: 'left' } }]);
  });
});

describe('dockMenu: names and states for assistive technology', () => {
  it('names the menu after its app, or after the dock for the shelf', () => {
    const s = state();
    expect(dockMenu(appOf(s, 'mail'), s, false).label).toBe('Mail');
    expect(dockMenu(null, s, false).label).toBe('Dock');
    expect(dockMenu({ kind: 'separator', id: 'sep-1' }, s, false).label).toBe('Dock');
  });

  it('marks the window list as one of a set, and Keep in Dock as a check box', () => {
    const s = state();
    const entries = dockMenu(appOf(s, 'browser'), s, false).entries;
    const windows = actions(entries).filter((e) => e.id.startsWith('win:'));
    expect(windows.length).toBe(2);
    for (const w of windows) {
      expect(w.radio).toBe(true);
      expect(typeof w.checked).toBe('boolean');
    }
    const keep = rowOf(entries, 'pin:off')!;
    expect(keep.checked).toBe(true);
    expect(keep.radio).toBeUndefined();
    expect(rowOf(dockMenu(appOf(s, 'terminal'), s, false).entries, 'pin:on')!.checked).toBe(false);
  });

  it('puts the dots after Force Quit, which asks a question', () => {
    const s = state();
    const row = rowOf(dockMenu(appOf(s, 'browser'), s, true).entries, 'force-quit')!;
    expect(row.label).toBe('Force Quit…');
    expect(row.danger).toBe(true);
    expect(rowOf(dockMenu(appOf(s, 'browser'), s, true).entries, 'quit')).toBeUndefined();
    expect(rowOf(dockMenu(appOf(s, 'browser'), s, false).entries, 'quit')).toBeDefined();
  });
});

describe('runDockChoice', () => {
  it('moves an app one place left or right, asking for it in front of the right neighbour', async () => {
    const s = state();
    const b = recorder();
    await runDockChoice('move:left', appOf(s, 'mail'), s, b);
    await runDockChoice('move:right', appOf(s, 'mail'), s, b);
    // Mail is the second of ten: left puts it in front of the browser, right in front of the app after the next (notes).
    expect(b.calls).toEqual([
      { command: 'move_dock_app', args: { id: 'mail', before: 'browser' } },
      { command: 'move_dock_app', args: { id: 'mail', before: 'notes' } },
    ]);
  });

  it('moves the second to last app to the very end, naming nothing', async () => {
    const s = state();
    const b = recorder();
    await runDockChoice('move:right', appOf(s, 'store'), s, b);
    expect(b.calls).toEqual([{ command: 'move_dock_app', args: { id: 'store', before: null } }]);
  });

  it('asks for nothing at the ends, or for an app that cannot be moved', async () => {
    const s = state();
    const b = recorder();
    await runDockChoice('move:left', appOf(s, 'browser'), s, b);
    await runDockChoice('move:right', appOf(s, 'settings'), s, b);
    await runDockChoice('move:left', appOf(s, 'terminal'), s, b);
    await runDockChoice('move:up', appOf(s, 'mail'), s, b);
    await runDockChoice('move:left', null, s, b);
    expect(b.calls).toEqual([]);
  });

  it('works from the dock as it is now, not as it was when the menu opened', async () => {
    const s = state();
    const b = recorder();
    const mail = appOf(s, 'mail');
    // Something else moved Mail to the front while the menu was open.
    s.dock = [s.dock[0]!, s.dock[1]!, mail, ...s.dock.slice(2).filter((i) => i !== mail)];
    await runDockChoice('move:left', mail, s, b);
    expect(b.calls).toEqual([]);
    await runDockChoice('move:right', mail, s, b);
    expect(b.calls).toEqual([{ command: 'move_dock_app', args: { id: 'mail', before: 'calendar' } }]);
  });

  it('sends Force Quit with the words of its question, which the core insists on', async () => {
    const s = state();
    const b = recorder();
    await runDockChoice('force-quit', appOf(s, 'notes'), s, b);
    expect(b.calls).toHaveLength(1);
    const { command, args } = b.calls[0]!;
    expect(command).toBe('quit_app');
    expect(args).toMatchObject({ id: 'notes', force: true });
    const words = args!.words as Record<string, string>;
    expect(words.title).toBe('Force Quit');
    expect(words.question).toContain('Notes');
    expect(words.shared).toContain('{others}');
  });

  it('does not ask a question for a plain Quit', async () => {
    const s = state();
    const b = recorder();
    await runDockChoice('quit', appOf(s, 'notes'), s, b);
    expect(b.calls).toEqual([{ command: 'quit_app', args: { id: 'notes', force: false } }]);
  });

  it('logs a refusal by the core and goes on, where it used to be an unhandled rejection', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    try {
      const s = state();
      await expect(runDockChoice('move:right', appOf(s, 'mail'), s, recorder(true))).resolves.toBeUndefined();
      await expect(runDockChoice('pin:off', appOf(s, 'mail'), s, recorder(true))).resolves.toBeUndefined();
      expect(warn).toHaveBeenCalledTimes(2);
    } finally {
      warn.mockRestore();
    }
  });
});
