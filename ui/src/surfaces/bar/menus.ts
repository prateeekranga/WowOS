import { NAME, USUAL } from '../../lib/bar/items';
import { bridge } from '../../lib/bridge';
import { chordText } from '../../lib/chord';
import { forceQuit } from '../../lib/force-quit';
import { lines, switchedOff, switchedOn } from '../../lib/shown-list';
import { t } from '../../lib/strings';
import { taskbarWay } from '../../lib/taskbar';
import type { AppInfo, BarItem, FrontApp, MenuEntry, MenuModel, ShellState } from '../../lib/types';

// Menu ids are small commands: "<verb>:<argument>". `runChoice` turns one back into a call to the
// core. Keeping the vocabulary this small means menus can be built anywhere without wiring handlers.

const sep: MenuEntry = { type: 'separator' };

/** What the bar calls the app in front: the desktop has no app, so it says so. */
export function frontName(front: Pick<FrontApp, 'appId' | 'name'>): string {
  return front.appId === null ? t('desktop') : front.name;
}

/** The line for the Windows taskbar, while there is something to be done about it. */
function taskbarItem(s: ShellState, info: AppInfo | null): MenuEntry[] {
  const way = taskbarWay(s, info);
  if (!way) return [];
  return [{ id: `action:${way}`, label: t(way === 'show-taskbar' ? 'logo.taskbar.show' : way === 'hide-taskbar' ? 'logo.taskbar.hide' : 'logo.taskbar.ask') }];
}

export function logoMenu(s: ShellState, info: AppInfo | null = null): MenuModel {
  // Shown only while it is ours: another program may hold it.
  const overviewKeys = info?.overviewShortcut === 'on' ? chordText(s.settings.overview.shortcut) : undefined;
  return {
    minWidth: 220,
    label: t('app.name'),
    entries: [
      { id: 'action:about', label: t('logo.about') },
      sep,
      // No shortcut is shown here: WowOS registers none for Settings, and a chord taken system-wide would
      // take an ordinary key away from every program that uses it.
      { id: 'action:open-settings', label: t('logo.settings') },
      { id: 'action:open-grid', label: t('logo.grid') },
      { id: 'action:open-overview', label: t('logo.overview'), hint: overviewKeys },
      { id: 'action:toggle-theme', label: t(s.appearance.theme === 'dark' ? 'logo.theme.light' : 'logo.theme.dark') },
      sep,
      { id: 'action:show-desktop', label: t('logo.showDesktop'), hint: 'Win+D' },
      { id: 'action:windows-settings', label: t('logo.windowsSettings'), hint: 'Win+I' },
      { id: 'action:task-manager', label: t('logo.taskManager'), hint: 'Ctrl+Shift+Esc' },
      ...taskbarItem(s, info),
      sep,
      { id: 'action:sleep', label: t('logo.sleep') },
      { id: 'action:restart', label: t('logo.restart') },
      { id: 'action:shut-down', label: t('logo.shutDown') },
      sep,
      { id: 'action:lock', label: t('logo.lock'), hint: 'Win+L' },
      { id: 'action:sign-out', label: t('logo.signOut') },
      sep,
      { id: 'action:quit', label: t('logo.quit') },
    ],
  };
}

/**
 * The menu of a right-click on the bar: a check for each symbol that can stand at its right end (those that are shown first, in the person's order, as
 * Settings lists them), and the way into the page of Settings for the bar. The clock is not in it: it always stays.
 */
export function barMenu(s: ShellState): MenuModel {
  return {
    minWidth: 220,
    label: t('bar.label'),
    entries: [
      ...lines(s.settings.bar.items, USUAL).map((line): MenuEntry => ({ id: `bar-item:${line.word}`, label: t(NAME[line.word as BarItem]), checked: line.on })),
      sep,
      { id: 'action:settings:bar', label: t('bar.menu.settings') },
    ],
  };
}

export function appMenu(s: ShellState): MenuModel {
  const f = s.front;
  const name = f.name;
  const entries: MenuEntry[] = [];
  if (f.elevated) {
    entries.push({ type: 'heading', label: t('app.elevated') }, sep);
  }
  entries.push({ type: 'heading', label: t('app.windows') });
  if (f.windows.length === 0) {
    entries.push({ id: 'none', label: t('app.noWindows'), disabled: true });
  } else {
    for (const w of f.windows) {
      // One of a set where exactly one (the window in front) is checked: a radio button to assistive technology.
      entries.push({ id: `win:${w.id}`, label: w.title || name, checked: w.focused, radio: true });
    }
  }
  entries.push(
    sep,
    { id: 'app:hide', label: t('app.hide', { name }), disabled: f.windowId === null || f.elevated },
    // With the desktop in front there is no app to keep, and the core would be sent no id at all.
    { id: 'app:hide-others', label: t('app.hideOthers'), disabled: f.appId === null || f.elevated },
    { id: 'app:keep-on-top', label: t('app.keepOnTop'), disabled: f.windowId === null || f.elevated },
    sep,
    { id: 'app:quit', label: t('app.quit', { name }), disabled: f.appId === null || f.elevated },
    { id: 'app:force-quit', label: t('app.forceQuit', { name }), danger: true, disabled: f.appId === null || f.elevated },
  );
  return { minWidth: 240, label: frontName(f), entries };
}

export type StandardMenuId = 'file' | 'edit' | 'view' | 'window' | 'help';

export const standardMenuIds: StandardMenuId[] = ['file', 'edit', 'view', 'window', 'help'];

/**
 * Windows apps do not publish their menus, so these menus offer the actions that nearly every app
 * understands and carry them out by sending the app its own standard shortcut.
 */
export function standardMenu(id: StandardMenuId, s: ShellState): MenuModel {
  const key = (label: string, chord: string): MenuEntry => ({ id: `keys:${chord}`, label, hint: chord });
  const none = s.front.windowId === null || s.front.elevated;
  let entries: MenuEntry[];
  switch (id) {
    case 'file':
      entries = [
        key(t('file.new'), 'Ctrl+N'),
        key(t('file.newWindow'), 'Ctrl+Shift+N'),
        key(t('file.open'), 'Ctrl+O'),
        sep,
        key(t('file.save'), 'Ctrl+S'),
        key(t('file.saveAs'), 'Ctrl+Shift+S'),
        key(t('file.print'), 'Ctrl+P'),
        sep,
        key(t('file.closeTab'), 'Ctrl+W'),
        { id: 'window:close', label: t('file.closeWindow'), hint: 'Alt+F4' },
      ];
      break;
    case 'edit':
      entries = [
        key(t('edit.undo'), 'Ctrl+Z'),
        key(t('edit.redo'), 'Ctrl+Y'),
        sep,
        key(t('edit.cut'), 'Ctrl+X'),
        key(t('edit.copy'), 'Ctrl+C'),
        key(t('edit.paste'), 'Ctrl+V'),
        key(t('edit.selectAll'), 'Ctrl+A'),
        sep,
        key(t('edit.find'), 'Ctrl+F'),
      ];
      break;
    case 'view':
      entries = [
        key(t('view.zoomIn'), 'Ctrl+Plus'),
        key(t('view.zoomOut'), 'Ctrl+Minus'),
        key(t('view.actualSize'), 'Ctrl+0'),
        sep,
        key(t('view.fullScreen'), 'F11'),
      ];
      break;
    case 'window':
      entries = [
        { id: 'window:minimize', label: t('window.minimize'), hint: 'Win+↓' },
        { id: 'window:zoom', label: t('window.zoom'), hint: 'Win+↑' },
        sep,
        { id: 'window:left', label: t('window.left'), hint: 'Win+←' },
        { id: 'window:right', label: t('window.right'), hint: 'Win+→' },
        // With one display there is no next one.
        { id: 'window:next-display', label: t('window.nextDisplay'), hint: 'Win+Shift+→', disabled: s.displays.length < 2 },
      ];
      if (s.front.windows.length > 0) {
        entries.push(sep);
        for (const w of s.front.windows) {
          entries.push({ id: `win:${w.id}`, label: w.title || s.front.name, checked: w.focused, radio: true });
        }
      }
      break;
    case 'help':
      return {
        minWidth: 220,
        label: t('menu.help'),
        entries: [
          { id: 'keys:F1', label: t('help.appHelp', { name: s.front.name }), hint: 'F1', disabled: none },
          sep,
          { id: 'action:shortcuts', label: t('help.shortcuts') },
        ],
      };
  }
  if (none) entries = entries.map((e) => ('id' in e ? { ...e, disabled: true } : e));
  return { minWidth: 220, label: t(`menu.${id}`), entries };
}

/** Carries out a menu choice made in the menu bar. */
export async function runChoice(choice: string, s: ShellState): Promise<void> {
  const b = bridge();
  const split = choice.indexOf(':');
  const verb = split < 0 ? choice : choice.slice(0, split);
  const arg = split < 0 ? '' : choice.slice(split + 1);
  const windowId = s.front.windowId;
  const appId = s.front.appId;

  switch (verb) {
    case 'action':
      await b.invoke('run_action', { id: arg });
      break;
    case 'win':
      await b.invoke('activate_window', { id: Number(arg) });
      break;
    case 'bar-item': {
      // A word that this bar does not know is not written: the core would refuse the list, and a stale menu must say nothing to it.
      if (!USUAL.includes(arg as BarItem)) break;
      // The list as it stands now, with the word put where Settings puts it (`switchedOn` and `switchedOff` of `shown-list.ts`).
      const list = s.settings.bar.items;
      const value = list.includes(arg as BarItem) ? switchedOff(list, USUAL, arg) : switchedOn(list, USUAL, arg);
      await b.invoke('set_setting', { path: 'bar.items', value });
      break;
    }
    case 'keys':
      await b.invoke('send_keys', { chord: arg, window: windowId });
      break;
    case 'app':
      if (arg === 'hide' && appId) await b.invoke('hide_app', { id: appId });
      // The row is disabled on the desktop, but a stale menu must still not send the core a missing id.
      else if (arg === 'hide-others' && appId) await b.invoke('hide_others', { id: appId });
      else if (arg === 'keep-on-top' && windowId !== null) await b.invoke('toggle_topmost', { id: windowId });
      else if (arg === 'quit' && appId) await b.invoke('quit_app', { id: appId, force: false });
      // The core asks first, in a window of its own, with the words sent here (it cannot read the string table).
      else if (arg === 'force-quit' && appId) await forceQuit(b, appId, s.front.name);
      break;
    case 'window':
      if (windowId === null) break;
      if (arg === 'close') await b.invoke('close_window', { id: windowId });
      else if (arg === 'minimize') await b.invoke('minimize_window', { id: windowId });
      else await b.invoke('arrange_window', { id: windowId, how: arg });
      break;
  }
}
