import { t } from '../strings';
import type { DockApp, DockItem, DockSpecial } from '../types';
import { orderWith } from './reorder';

/**
 * What assistive technology reads for a dock button: the name first, so that saying "click Mail" still
 * matches, then what the picture and the dot beside it say. Without this the running dot, the starting
 * hop, the mark for an app that wants attention, "runs as administrator", a full Recycle Bin and that
 * something is a folder would reach only people who can see them. The name on the hover label stays the bare name. `windowsCounted` is for a dock
 * whose marks are a dot for each window.
 */
export function dockLabel(item: DockApp | DockSpecial, windowsCounted = false): string {
  const states: string[] = [];
  if (item.kind === 'app') {
    if (item.launching) states.push(t('dock.state.starting'));
    else if (item.running) {
      states.push(t('dock.state.running'));
      // Where the marks are a dot for each window, the count is part of what the picture says ("running, 3 windows"). One window is just running.
      if (windowsCounted && item.windows.length > 1) states.push(t('dock.state.windows', { count: item.windows.length }));
    }
    if (item.attention) states.push(t('dock.state.attention'));
    if (item.elevated) states.push(t('dock.state.elevated'));
  } else if (item.kind === 'bin' && item.full) {
    states.push(t('dock.state.binFull'));
  } else if (item.kind === 'folder') {
    states.push(t('dock.state.folder'));
  }
  return states.length === 0 ? item.name : t('dock.item', { name: item.name, state: states.join(t('dock.stateJoin')) });
}

/**
 * The place of an app among the pinned apps that can be reordered, or of a folder among those that are kept in the dock, counted from 1;
 * 0 when it is neither. A move asked for with Move Left or Move Right has taken effect when this is no longer what it was.
 */
export function pinPosition(items: readonly DockItem[], id: string): number {
  return orderWith(items, id).indexOf(id) + 1;
}

/**
 * The sentence for an app or a folder that has just been moved with Move Left or Move Right: its name and its place among those that
 * can be reordered ("Mail moved to position 2 of 10"). Null when it is not one of them, which is when nothing was moved.
 */
export function movedText(items: readonly DockItem[], id: string): string | null {
  const order = orderWith(items, id);
  const at = order.indexOf(id);
  const item = items.find((i) => i.id === id);
  if (at < 0 || !item || item.kind === 'separator') return null;
  return t('dock.moved', { name: item.name, position: at + 1, count: order.length });
}

/** What the core sends on `dock://start-failed`: the id of the app and the name the dock shows for it. */
export interface StartFailure {
  id: string;
  name: string;
  /** It was not to start only but to open what was dropped on its icon. */
  files: boolean;
}

/**
 * The failure in what the core sent, or null when it is not `{ id: string, name: string }`. A payload of another shape is ignored,
 * and so is one with no name at all: there would be nothing to say. `names` are the names of the dock's apps by id, for one
 * that arrives with an empty name for an app the dock does show. `files` is true only when the core says so.
 */
export function startFailure(payload: unknown, names: ReadonlyMap<string, string> = new Map()): StartFailure | null {
  if (typeof payload !== 'object' || payload === null) return null;
  const { id, name, files } = payload as { id?: unknown; name?: unknown; files?: unknown };
  if (typeof id !== 'string' || typeof name !== 'string') return null;
  const shown = name.trim() !== '' ? name : (names.get(id) ?? '');
  return shown.trim() === '' ? null : { id, name: shown, files: files === true };
}

/** The sentence for an app that could not be started, or that could not open what was dropped on it. */
export function startFailedText(failure: StartFailure): string {
  return t(failure.files ? 'dock.openWithFailed' : 'dock.startFailed', { name: failure.name });
}

/** A sentence the dock shows for a few seconds, and the app it is about. That app may have no icon in the dock. */
export interface Notice {
  id: string;
  text: string;
}

/**
 * Whether the sentence is on show now. It gives way to what the person is doing: to a held icon, to an open menu, and
 * to the name of another icon the pointer is on (`hovered`; null when it is on none).
 */
export function noticeShows(notice: Notice | null, now: { dragging: boolean; menuOpen: boolean; hovered: string | null }): notice is Notice {
  return notice !== null && !now.dragging && !now.menuOpen && (now.hovered === null || now.hovered === notice.id);
}
