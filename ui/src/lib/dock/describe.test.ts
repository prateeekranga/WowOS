import { describe, expect, it } from 'vitest';
import type { DockApp, DockItem, DockSpecial } from '../types';
import { dockLabel, movedText, noticeShows, pinPosition, startFailedText, startFailure } from './describe';

const app = (over: Partial<DockApp> = {}): DockApp => ({
  kind: 'app',
  id: 'mail',
  name: 'Mail',
  icon: 'mail',
  pinned: true,
  running: false,
  attention: false,
  launching: false,
  elevated: false,
  windows: [],
  ...over,
});

const special = (over: Partial<DockSpecial>): DockSpecial => ({ kind: 'files', id: 'files', name: 'Files', icon: 'files', ...over });

describe('dockLabel', () => {
  it('is the bare name for an app that is not running', () => {
    expect(dockLabel(app())).toBe('Mail');
  });

  it('adds that the app is running', () => {
    expect(dockLabel(app({ running: true }))).toBe('Mail, running');
  });

  it('counts the windows after running when the marks are a dot for each window, from the second window on', () => {
    const window = (id: number) => ({ id, title: `w${id}`, minimized: false, focused: false });
    const windows = [window(1), window(2), window(3)];
    expect(dockLabel(app({ running: true, windows }), true)).toBe('Mail, running, 3 windows');
    expect(dockLabel(app({ running: true, windows: windows.slice(0, 2) }), true)).toBe('Mail, running, 2 windows');
    // One window is just running; and with the other marks a count would say what the eye does not see.
    expect(dockLabel(app({ running: true, windows: windows.slice(0, 1) }), true)).toBe('Mail, running');
    expect(dockLabel(app({ running: true, windows }))).toBe('Mail, running');
    expect(dockLabel(app({ running: true, attention: true, windows }), true)).toBe('Mail, running, 3 windows, needs attention');
  });

  it('adds that it needs attention, after running', () => {
    expect(dockLabel(app({ running: true, attention: true }))).toBe('Mail, running, needs attention');
    expect(dockLabel(app({ attention: true }))).toBe('Mail, needs attention');
  });

  it('says starting, and not running, while it has no window yet', () => {
    expect(dockLabel(app({ launching: true }))).toBe('Mail, starting');
    expect(dockLabel(app({ launching: true, running: true }))).toBe('Mail, starting');
  });

  it('adds that it runs as administrator, which the menu says only once it is opened', () => {
    expect(dockLabel(app({ running: true, elevated: true }))).toBe('Mail, running, runs as administrator');
    expect(dockLabel(app({ running: true, attention: true, elevated: true }))).toBe(
      'Mail, running, needs attention, runs as administrator',
    );
  });

  it('starts with the name, so that a voice command by name still finds it', () => {
    for (const over of [{ running: true }, { launching: true }, { attention: true }, { elevated: true }]) {
      expect(dockLabel(app(over)).startsWith('Mail')).toBe(true);
    }
  });

  it('is the name for the fixed items', () => {
    expect(dockLabel(special({}))).toBe('Files');
    expect(dockLabel(special({ kind: 'grid', id: 'grid', name: 'App Grid' }))).toBe('App Grid');
    expect(dockLabel(special({ kind: 'downloads', id: 'downloads', name: 'Downloads' }))).toBe('Downloads');
  });

  it('says that something is a folder, since an app may have the same name', () => {
    expect(dockLabel(special({ kind: 'folder', id: 'folder:1', name: 'Projects' }))).toBe('Projects, folder');
  });

  it('says that the Recycle Bin holds something, and nothing when it is empty', () => {
    const bin = { kind: 'bin', id: 'bin', name: 'Recycle Bin', icon: 'bin' } as const;
    expect(dockLabel(special({ ...bin, full: true }))).toBe('Recycle Bin, not empty');
    expect(dockLabel(special({ ...bin, full: false }))).toBe('Recycle Bin');
    expect(dockLabel(special(bin))).toBe('Recycle Bin');
  });

  it('does not mistake another item for the Recycle Bin', () => {
    expect(dockLabel(special({ kind: 'downloads', id: 'downloads', name: 'Downloads', full: true }))).toBe('Downloads');
  });
});

const row = (): DockItem[] => [
  special({ kind: 'files', id: 'files', name: 'Files' }),
  special({ kind: 'grid', id: 'grid', name: 'App Grid' }),
  app({ id: 'mail', name: 'Mail' }),
  app({ id: 'notes', name: 'Notes' }),
  app({ id: 'maps', name: 'Maps' }),
  app({ id: 'calc', name: 'Calculator', pinned: false, running: true }),
  { kind: 'separator', id: 'sep-1' },
  special({ kind: 'folder', id: 'folder:1', name: 'Projects' }),
  special({ kind: 'folder', id: 'folder:2', name: 'Pictures' }),
  special({ kind: 'bin', id: 'bin', name: 'Recycle Bin' }),
];

describe('pinPosition', () => {
  it('counts the pinned apps that can be reordered from 1, after the App Grid', () => {
    const items = row();
    expect(pinPosition(items, 'mail')).toBe(1);
    expect(pinPosition(items, 'notes')).toBe(2);
    expect(pinPosition(items, 'maps')).toBe(3);
  });

  it('counts the folders by themselves', () => {
    expect(['folder:1', 'folder:2'].map((id) => pinPosition(row(), id))).toEqual([1, 2]);
  });

  it('is 0 for what is not one of them: a running app that is not pinned, a fixed item, an id that is not there', () => {
    const items = row();
    for (const id of ['calc', 'files', 'grid', 'bin', 'nothing']) expect(pinPosition(items, id)).toBe(0);
  });

  it('changes when the app was moved, which is how a move is known to have happened', () => {
    const items = row();
    const [mail, notes] = [items[2]!, items[3]!];
    items[2] = notes;
    items[3] = mail;
    expect(pinPosition(items, 'mail')).toBe(2);
    expect(pinPosition(items, 'notes')).toBe(1);
  });
});

describe('movedText', () => {
  it('says the name and the place among the pinned apps', () => {
    expect(movedText(row(), 'notes')).toBe('Notes moved to position 2 of 3');
    expect(movedText(row(), 'mail')).toBe('Mail moved to position 1 of 3');
  });

  it('says it of a folder among the folders', () => {
    expect(movedText(row(), 'folder:2')).toBe('Pictures moved to position 2 of 2');
  });

  it('is nothing for an app that is not one of the pinned ones, since nothing was moved', () => {
    expect(movedText(row(), 'calc')).toBeNull();
    expect(movedText(row(), 'nothing')).toBeNull();
    expect(movedText([], 'mail')).toBeNull();
  });
});

describe('startFailure', () => {
  it('reads the id and the name', () => {
    expect(startFailure({ id: 'store', name: 'Store' })).toEqual({ id: 'store', name: 'Store', files: false });
  });

  it('knows a failure to open what was dropped on the app, only when the core says so', () => {
    expect(startFailure({ id: 'store', name: 'Store', files: true })?.files).toBe(true);
    for (const files of [false, undefined, null, 1, 'true']) expect(startFailure({ id: 'store', name: 'Store', files })?.files).toBe(false);
  });

  it('ignores a payload of another shape', () => {
    for (const payload of [null, undefined, 'store', 7, [], {}, { id: 'store' }, { name: 'Store' }, { id: 3, name: 'Store' }, { id: 'store', name: 4 }]) {
      expect(startFailure(payload)).toBeNull();
    }
  });

  it('takes the name the dock shows when the core sent an empty one, and ignores it when there is none to take', () => {
    const names = new Map([['store', 'Store']]);
    expect(startFailure({ id: 'store', name: '' }, names)?.name).toBe('Store');
    expect(startFailure({ id: 'store', name: '  ' }, names)?.name).toBe('Store');
    expect(startFailure({ id: 'other', name: '' }, names)).toBeNull();
    expect(startFailure({ id: 'store', name: '' })).toBeNull();
  });
});

describe('startFailedText', () => {
  it('says which app could not be opened', () => {
    expect(startFailedText({ id: 'store', name: 'Store', files: false })).toBe('Store could not be opened.');
  });

  it('says which app did not open what was dropped on it', () => {
    expect(startFailedText({ id: 'store', name: 'Store', files: true })).toBe('Store could not open what you dropped on it.');
  });
});

describe('noticeShows', () => {
  const notice = { id: 'store', text: 'Store could not be opened.' };
  const quiet = { dragging: false, menuOpen: false, hovered: null };

  it('shows it while the pointer is on its own icon or on none', () => {
    expect(noticeShows(notice, quiet)).toBe(true);
    expect(noticeShows(notice, { ...quiet, hovered: 'store' })).toBe(true);
  });

  it('gives way to the name of another icon, to a held icon and to an open menu', () => {
    expect(noticeShows(notice, { ...quiet, hovered: 'mail' })).toBe(false);
    expect(noticeShows(notice, { ...quiet, dragging: true })).toBe(false);
    expect(noticeShows(notice, { ...quiet, menuOpen: true, hovered: 'store' })).toBe(false);
  });

  it('is nothing when there is nothing to say', () => {
    expect(noticeShows(null, quiet)).toBe(false);
  });
});
