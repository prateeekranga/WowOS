import { beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState, secondDisplay } from '../../lib/mock/data';
import type { AppInfo, BarItem, MenuAction, MenuEntry, ShellState } from '../../lib/types';

// `runChoice` talks to the core through the bridge, which needs a page to exist: a recording stand-in.
const invoke = vi.fn(async (_command: string, _args?: Record<string, unknown>) => undefined);
vi.mock('../../lib/bridge', () => ({ bridge: () => ({ invoke }) }));

const { appMenu, barMenu, frontName, logoMenu, runChoice, standardMenu, standardMenuIds } = await import('./menus');

const actions = (entries: MenuEntry[]): MenuAction[] => entries.filter((e): e is MenuAction => 'id' in e);
const byId = (entries: MenuEntry[], id: string): MenuAction => {
  const found = actions(entries).find((e) => e.id === id);
  if (!found) throw new Error(`no entry ${id}`);
  return found;
};

/** A state with an app in front that has two windows, the second one in front. */
function withApp(): ShellState {
  const s = initialState();
  s.front = {
    appId: 'notes',
    name: 'Notes',
    icon: 'notes',
    windowId: 22,
    windowTitle: 'Shopping list',
    maximized: false,
    fullscreen: false,
    elevated: false,
    windows: [
      { id: 21, title: 'Ideas', minimized: false, focused: false },
      { id: 22, title: 'Shopping list', minimized: false, focused: true },
    ],
  };
  return s;
}

/** A state with the desktop in front. */
function onDesktop(): ShellState {
  const s = initialState();
  s.front = { appId: null, name: 'Desktop', icon: null, windowId: null, windowTitle: '', maximized: false, fullscreen: false, elevated: false, windows: [] };
  return s;
}

beforeEach(() => invoke.mockClear());

describe('frontName', () => {
  it('names the app in front, and the desktop when there is none', () => {
    expect(frontName(withApp().front)).toBe('Notes');
    expect(frontName(onDesktop().front)).toBe('Desktop');
  });
});

describe('every menu has a name for assistive technology', () => {
  it('the logo menu is called WowOS', () => {
    expect(logoMenu(withApp()).label).toBe('WowOS');
  });

  it('the app menu is called after the app, or the desktop', () => {
    expect(appMenu(withApp()).label).toBe('Notes');
    expect(appMenu(onDesktop()).label).toBe('Desktop');
  });

  it('each standard menu is called after its title in the bar', () => {
    const titles = { file: 'File', edit: 'Edit', view: 'View', window: 'Window', help: 'Help' };
    for (const id of standardMenuIds) expect(standardMenu(id, withApp()).label).toBe(titles[id]);
  });
});

describe('Move to Next Display', () => {
  const nextDisplay = (s: ShellState) => byId(standardMenu('window', s).entries, 'window:next-display');

  it('is off with one display, where there is no next one', () => {
    expect(nextDisplay(withApp()).disabled).toBe(true);
    expect(byId(standardMenu('window', withApp()).entries, 'window:left').disabled).toBeFalsy();
  });

  it('is there with two, for an app but not for the desktop', () => {
    const two = [...initialState().displays, secondDisplay];
    expect(nextDisplay({ ...withApp(), displays: two }).disabled).toBeFalsy();
    expect(nextDisplay({ ...onDesktop(), displays: two }).disabled).toBe(true);
  });
});

describe('the logo menu', () => {
  it('shows no shortcut for Settings, which nothing implements', () => {
    expect(byId(logoMenu(withApp()).entries, 'action:open-settings').hint).toBeUndefined();
  });

  it('shows the shortcut for All Windows only while Windows has given it to us', () => {
    const s = withApp();
    const hint = (overviewShortcut: AppInfo['overviewShortcut']) => byId(logoMenu(s, { overviewShortcut } as AppInfo).entries, 'action:open-overview').hint;
    expect(hint('on')).toBe('Win+Ctrl+↑');
    for (const other of ['off', 'taken', 'invalid'] as const) expect(hint(other), other).toBeUndefined();
    expect(byId(logoMenu(s).entries, 'action:open-overview').hint, 'not known yet').toBeUndefined();
  });

  describe('and the Windows taskbar', () => {
    const row = (over: Partial<AppInfo> | null, hideTaskbar = true) => {
      const s = withApp();
      s.settings.general.hideTaskbar = hideTaskbar;
      const found = actions(logoMenu(s, over && ({ mode: 'full', taskbar: 'hidden', ...over } as AppInfo)).entries).filter((e) => /askbar/.test(e.label));
      return found.map((e) => [e.id, e.label]);
    };

    it('is one line, whose words say what it does: with an ellipsis where Settings opens first', () => {
      expect(row({})).toEqual([['action:show-taskbar', 'Show Windows Taskbar']]);
      expect(row({ taskbar: 'for-now' })).toEqual([['action:hide-taskbar', 'Hide Windows Taskbar']]);
      expect(row({ taskbar: 'shown' }, false)).toEqual([['action:hide-taskbar', 'Hide Windows Taskbar']]);
      expect(row({ mode: 'beside', taskbar: 'shown' })).toEqual([['action:settings:general.inPlace', 'Hide Windows Taskbar…']]);
      expect(row({ taskbar: 'no-guard' })).toEqual([['action:settings:general.hideTaskbar', 'Hide Windows Taskbar…']]);
    });

    it('asks the core for just that', () => {
      runChoice('action:show-taskbar', withApp());
      expect(invoke).toHaveBeenCalledWith('run_action', { id: 'show-taskbar' });
    });

    it('is not there in safe mode, nor before the core has said how things stand', () => {
      expect(row({ mode: 'safe', taskbar: 'shown' })).toEqual([]);
      expect(row(null)).toEqual([]);
    });
  });

  it('keeps the hints that are real Windows shortcuts', () => {
    const entries = logoMenu(withApp()).entries;
    expect(byId(entries, 'action:lock').hint).toBe('Win+L');
    expect(byId(entries, 'action:show-desktop').hint).toBe('Win+D');
  });
});

describe('the window lists', () => {
  it('are a set of radio rows with the window in front checked (app menu)', () => {
    const wins = actions(appMenu(withApp()).entries).filter((e) => e.id.startsWith('win:'));
    expect(wins.map((w) => [w.id, w.checked, w.radio])).toEqual([
      ['win:21', false, true],
      ['win:22', true, true],
    ]);
  });

  it('are a set of radio rows with the window in front checked (Window menu)', () => {
    const wins = actions(standardMenu('window', withApp()).entries).filter((e) => e.id.startsWith('win:'));
    expect(wins.map((w) => [w.id, w.checked, w.radio])).toEqual([
      ['win:21', false, true],
      ['win:22', true, true],
    ]);
  });

  it('are the only rows that carry a check mark', () => {
    for (const menu of [logoMenu(withApp()), appMenu(withApp()), ...standardMenuIds.map((id) => standardMenu(id, withApp()))]) {
      for (const e of actions(menu.entries)) if (!e.id.startsWith('win:')) expect(e.checked, e.id).toBeUndefined();
    }
  });
});

describe('Hide Others', () => {
  it('is on offer when an app is in front', () => {
    expect(byId(appMenu(withApp()).entries, 'app:hide-others').disabled).toBe(false);
  });

  it('is disabled with the desktop in front, where there is no app to keep', () => {
    expect(byId(appMenu(onDesktop()).entries, 'app:hide-others').disabled).toBe(true);
  });

  it('is disabled for an app WowOS cannot control', () => {
    const s = withApp();
    s.front.elevated = true;
    expect(byId(appMenu(s).entries, 'app:hide-others').disabled).toBe(true);
  });

  it('sends nothing to the core without an app, even if a stale menu offers it', async () => {
    await runChoice('app:hide-others', onDesktop());
    expect(invoke).not.toHaveBeenCalled();
  });

  it('sends the app when there is one', async () => {
    await runChoice('app:hide-others', withApp());
    expect(invoke).toHaveBeenCalledWith('hide_others', { id: 'notes' });
  });
});

describe('Force Quit', () => {
  it('says in its label that a question follows', () => {
    expect(byId(appMenu(withApp()).entries, 'app:force-quit').label).toBe('Force Quit Notes…');
  });

  it('is still a danger row, disabled with no app or an app that cannot be controlled', () => {
    expect(byId(appMenu(withApp()).entries, 'app:force-quit').danger).toBe(true);
    expect(byId(appMenu(onDesktop()).entries, 'app:force-quit').disabled).toBe(true);
  });

  it('goes to the core with the words of the question, which the core cannot read from the page', async () => {
    await runChoice('app:force-quit', withApp());
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith('quit_app', {
      id: 'notes',
      force: true,
      words: {
        title: 'Force Quit',
        question: 'Force Notes to quit? Anything you have not saved in it will be lost.',
        shared: 'This also ends: {others}.',
      },
    });
  });

  it('is not sent without an app', async () => {
    await runChoice('app:force-quit', onDesktop());
    expect(invoke).not.toHaveBeenCalled();
  });

  it('leaves an ordinary Quit as it was: no question, no words', async () => {
    await runChoice('app:quit', withApp());
    expect(invoke).toHaveBeenCalledWith('quit_app', { id: 'notes', force: false });
  });
});

describe('the menu of a right-click on the bar', () => {
  /** A state with these symbols chosen, in this order. */
  const choosing = (items: BarItem[]): ShellState => {
    const s = initialState();
    s.settings.bar.items = items;
    return s;
  };

  it('has a check for each symbol that is chosen, in the person\'s order, then those that are not, in the usual one', () => {
    const entries = actions(barMenu(choosing(['hub', 'battery'])).entries);
    expect(entries.slice(0, 8).map((e) => [e.id, e.checked])).toEqual([
      ['bar-item:hub', true],
      ['bar-item:battery', true],
      ['bar-item:awake', false],
      ['bar-item:playing', false],
      ['bar-item:language', false],
      ['bar-item:network', false],
      ['bar-item:volume', false],
      ['bar-item:search', false],
    ]);
  });

  it('does not offer the clock, which always stays, and ends with the way into the page of Settings for the bar', () => {
    const entries = actions(barMenu(initialState()).entries);
    expect(entries.some((e) => /clock/.test(e.id))).toBe(false);
    expect(entries.at(-1)).toMatchObject({ id: 'action:settings:bar', label: 'Menu Bar Settings…' });
    expect(barMenu(initialState()).label).toBe('Menu Bar');
  });

  it('says each symbol in words of its own, which are those of the string table', () => {
    const labels = actions(barMenu(initialState()).entries).map((e) => e.label);
    expect(labels).toEqual(expect.arrayContaining(['Keeping awake', 'Now playing', 'Keyboard language', 'Battery', 'Network', 'Sound', 'Search', 'Control Hub']));
  });

  it('switches a symbol off by writing the list without it', async () => {
    await runChoice('bar-item:battery', choosing(['language', 'battery', 'hub']));
    expect(invoke).toHaveBeenCalledWith('set_setting', { path: 'bar.items', value: ['language', 'hub'] });
  });

  it('switches a symbol on near the ones it belongs with, and not at the end', async () => {
    await runChoice('bar-item:network', choosing(['language', 'battery', 'hub']));
    expect(invoke).toHaveBeenCalledWith('set_setting', { path: 'bar.items', value: ['language', 'battery', 'network', 'hub'] });
  });

  it('allows the last symbol to go: with none of them chosen only the clock is left, and that is a bar that the person may have', async () => {
    await runChoice('bar-item:hub', choosing(['hub']));
    expect(invoke).toHaveBeenCalledWith('set_setting', { path: 'bar.items', value: [] });
  });

  it('writes nothing for a word that this bar does not know, as a stale menu might send', async () => {
    await runChoice('bar-item:clock', initialState());
    await runChoice('bar-item:', initialState());
    expect(invoke).not.toHaveBeenCalled();
  });

  it('opens the page of Settings for the bar by the same action as every other row that opens a page', async () => {
    await runChoice('action:settings:bar', initialState());
    expect(invoke).toHaveBeenCalledWith('run_action', { id: 'settings:bar' });
  });
});
