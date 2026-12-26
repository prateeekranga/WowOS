// How the person has arranged the App Grid: the order of the apps, and which of them are in folders.
//
// What is kept names an app by its id only, and also has those that are not installed at the moment: an app that is being updated is away
// for a while and must find its place again. So a change is always made to the whole list, and says where something goes by what it goes
// in front of. What is on the screen is worked out from the list and the apps that are installed (`tilesOf`).

import { t } from '../strings';
import type { AppEntry, GridItem } from '../types';

export interface Folder {
  /** Tells folders apart that have the same name. Made up by this page and not kept. */
  key: string;
  name: string;
  /** The ids of its apps, in their order. */
  apps: string[];
}

/** A place in the grid: the id of an app, or a folder. */
export type Entry = string | Folder;

export interface AppTile {
  kind: 'app';
  /** The id of the app. */
  key: string;
  name: string;
}

export interface FolderTile {
  kind: 'folder';
  key: string;
  name: string;
  apps: AppTile[];
}

/** What is drawn at one place of the grid, or of a folder. */
export type Tile = AppTile | FolderTile;

/** Where something goes. */
export interface Spot {
  /** The key of a folder, or null for the grid itself. */
  within: string | null;
  /** The key of what it goes in front of, or null for the end. */
  before: string | null;
}

/** The names of the installed apps by their ids. */
export type Names = ReadonlyMap<string, string>;

let made = 0;
const folderOf = (name: string, apps: string[]): Folder => ({ key: `folder/${++made}`, name: name.trim() || t('grid.folder'), apps });

const keyOf = (entry: Entry): string => (typeof entry === 'string' ? entry : entry.key);
const isFolder = (entry: Entry): entry is Folder => typeof entry !== 'string';

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/** What an entry is called, or undefined for an app that is not installed. */
const nameOf = (entry: Entry, names: Names): string | undefined => (isFolder(entry) ? entry.name : names.get(entry));

/** Whether everything that can be seen in the grid itself is in the order of the names. */
export function isByName(entries: readonly Entry[], names: Names): boolean {
  const seen = entries.map((entry) => nameOf(entry, names)).filter((name) => name !== undefined);
  return seen.every((name, i) => i === 0 || collator.compare(seen[i - 1]!, name) <= 0);
}

/**
 * Puts the grid itself, or one folder, in the order of the names. An app that is not installed has no name to go by: the grid forgets its
 * place, and gives it the right one when it comes back (`entriesOf`), and a folder keeps it at the end.
 */
export function sortByName(entries: readonly Entry[], names: Names, within: string | null = null): Entry[] {
  const sorted = <T extends Entry>(list: readonly T[]) =>
    list.filter((entry) => nameOf(entry, names) !== undefined).sort((a, b) => collator.compare(nameOf(a, names)!, nameOf(b, names)!));
  if (within === null) return sorted(entries);
  return entries.map((entry) =>
    isFolder(entry) && entry.key === within ? { ...entry, apps: [...sorted(entry.apps), ...entry.apps.filter((id) => !names.has(id))] } : entry,
  );
}

/**
 * The list as it was kept, or as this page has it, with the installed apps that it does not have yet. They go where their names belong as long
 * as everything is by name, and to the end once the person has an order of their own. `apps` are all that are installed, in any order: what
 * "by name" means is decided here alone.
 */
export function entriesOf(kept: readonly (GridItem | Entry)[], apps: readonly AppEntry[]): Entry[] {
  // A folder that this page has already stays the same one: it may be open.
  const entries = kept.map((item): Entry => (typeof item === 'string' || 'key' in item ? item : folderOf(item.name, [...item.apps])));
  const has = new Set(entries.flatMap((entry) => (isFolder(entry) ? entry.apps : [entry])));
  const more = apps.filter((app) => !has.has(app.id)).map((app) => app.id);
  if (more.length === 0) return entries;
  const names = namesOf(apps);
  return isByName(entries, names) ? sortByName([...entries, ...more], names) : [...entries, ...more];
}

/** What is to be kept of it: nothing if it is no different from what the grid has by itself. */
export function toKeep(entries: readonly Entry[], names: Names): GridItem[] {
  if (!entries.some(isFolder) && isByName(entries, names)) return [];
  return entries.map((entry) => (isFolder(entry) ? { name: entry.name, apps: entry.apps } : entry));
}

export const namesOf = (apps: readonly AppEntry[]): Map<string, string> => new Map(apps.map((app) => [app.id, app.name]));

const appTiles = (ids: readonly string[], names: Names): AppTile[] =>
  ids.flatMap((id) => {
    const name = names.get(id);
    return name === undefined ? [] : [{ kind: 'app', key: id, name }];
  });

/** What is drawn: the apps that are installed, and the folders that have at least one of them. */
export function tilesOf(entries: readonly Entry[], names: Names): Tile[] {
  return entries.flatMap((entry): Tile[] => {
    if (!isFolder(entry)) return appTiles([entry], names);
    const apps = appTiles(entry.apps, names);
    return apps.length > 0 ? [{ kind: 'folder', key: entry.key, name: entry.name, apps }] : [];
  });
}

/** The spot at which `key` is the one with the number `index` among `tiles`, which are those of the grid or of the folder `within`. */
export function spotAt(tiles: readonly Tile[], key: string, index: number, within: string | null): Spot {
  const others = tiles.filter((tile) => tile.key !== key);
  return { within, before: others[index]?.key ?? null };
}

function insert<T extends Entry>(list: readonly T[], what: T, before: string | null): T[] {
  const at = before === null ? -1 : list.findIndex((entry) => keyOf(entry) === before);
  return at < 0 ? [...list, what] : [...list.slice(0, at), what, ...list.slice(at)];
}

/** Takes an app or a folder out of wherever it is. A folder that has no app left stays for the moment: see `tidy`. */
const without = (entries: readonly Entry[], what: string): Entry[] =>
  entries.flatMap((entry): Entry[] => {
    if (keyOf(entry) === what) return [];
    return isFolder(entry) && entry.apps.includes(what) ? [{ ...entry, apps: entry.apps.filter((id) => id !== what) }] : [entry];
  });

/** A folder goes with its last app. */
const tidy = (entries: Entry[]): Entry[] => entries.filter((entry) => !isFolder(entry) || entry.apps.length > 0);

/** Moves an app or a folder. A folder cannot go into another. What cannot be done changes nothing. */
export function put(entries: readonly Entry[], what: string, to: Spot): Entry[] {
  const folder = entries.find((entry): entry is Folder => isFolder(entry) && entry.key === what);
  const known = folder !== undefined || entries.some((entry) => (isFolder(entry) ? entry.apps.includes(what) : entry === what));
  if (!known || to.before === what) return [...entries];
  if (to.within === null) return tidy(insert<Entry>(without(entries, what), folder ?? what, to.before));
  if (folder || !entries.some((entry) => isFolder(entry) && entry.key === to.within)) return [...entries];
  return tidy(
    without(entries, what).map((entry) => (isFolder(entry) && entry.key === to.within ? { ...entry, apps: insert(entry.apps, what, to.before) } : entry)),
  );
}

/**
 * Puts two apps into a new folder, at the place of the second. They may be the same: that makes a folder with one app. `onto` has to be in the
 * grid itself. Returns the key of the folder too, or null when nothing was changed.
 */
export function gather(entries: readonly Entry[], what: string, onto: string, name: string): { entries: Entry[]; key: string | null } {
  if (!entries.includes(onto)) return { entries: [...entries], key: null };
  const folder = folderOf(name, what === onto ? [onto] : [onto, what]);
  const placed = entries.map((entry) => (entry === onto ? folder : entry));
  // The new folder has the second one already, and must keep it when that is taken out of where it was.
  const rest = what === onto ? placed : placed.flatMap((entry) => (entry === folder ? [entry] : without([entry], what)));
  return { entries: tidy(rest), key: folder.key };
}

/** Gives a folder another name. One without any keeps the name it has. */
export function rename(entries: readonly Entry[], key: string, name: string): Entry[] {
  const given = name.trim();
  return entries.map((entry) => (isFolder(entry) && entry.key === key && given !== '' ? { ...entry, name: given } : entry));
}

/** Puts the apps of a folder in its place. */
export function ungroup(entries: readonly Entry[], key: string): Entry[] {
  return entries.flatMap((entry) => (isFolder(entry) && entry.key === key ? entry.apps : [entry]));
}
