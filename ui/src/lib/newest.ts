import { plain } from './search/files';
import { t } from './strings';
import type { NewestFile } from './types';

// The newest files of a folder in the dock (Downloads, or one the person put there), shown in a panel at its icon: how many there is room for, in what shape, and what is
// said about each. The core reads the folder (`src-tauri/src/newest.rs`) and sends the newest first.

/** One file in the panel, CSS pixels: its picture, and two lines for its name. `Newest.svelte` draws it at this size. */
export const TILE = { width: 96, height: 114 };
/** The most that a picture measures, either way. */
export const PICTURE = 64;
/** Space between two rows. */
export const ROW_GAP = 2;
/** What the panel has above and below the files: the name of the folder, and the space around everything. */
export const AROUND = 74;

const MOST_ROWS = 3;
const MOST_COLUMNS = 5;
/** With less, the name of the folder and the button beside it would not fit. */
const LEAST_COLUMNS = 3;

export interface NewestShape {
  /** How many of the files are shown. */
  shown: number;
  columns: number;
}

/**
 * Lays out `count` files.
 *
 * @param clear how high the panel can be without covering its icon, CSS pixels, when the core has said it
 */
export function newestShape(count: number, clear: number | null | undefined): NewestShape {
  const fit = typeof clear === 'number' && Number.isFinite(clear) ? Math.floor((clear - AROUND + ROW_GAP) / (TILE.height + ROW_GAP)) : MOST_ROWS;
  // One row at least: a panel that is too high still opens, over its icon if there is no other way.
  const most = Math.max(1, Math.min(MOST_ROWS, fit));
  const shown = Math.min(count, most * MOST_COLUMNS);
  // As few rows as it takes, all of about the same length.
  const rows = Math.max(1, Math.ceil(shown / MOST_COLUMNS));
  return { shown, columns: Math.max(LEAST_COLUMNS, Math.ceil(shown / rows)) };
}

/** A file as a screen reader is told it: its name and its kind, and for one that is never started from here, what Enter does. */
export function spokenNewest(file: Pick<NewestFile, 'name' | 'folder' | 'runs'>): string {
  const said = t('search.spoken.file.here', { name: plain(file.name), kind: t(file.folder ? 'search.kind.folder' : 'search.kind.file') });
  return file.runs ? `${said}. ${t('search.files.revealSpoken')}` : said;
}

/** What rests beside the pointer: the whole name, which the panel may have cut short, and what a click does that cannot be seen. */
export function hintOfNewest(file: Pick<NewestFile, 'name' | 'folder' | 'runs'>): string {
  const name = plain(file.name);
  if (file.folder) return name;
  return `${name}\n${t(file.runs ? 'newest.runs' : 'newest.reveal')}`;
}
