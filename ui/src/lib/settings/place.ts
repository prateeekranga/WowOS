// What a place is: the entry of one row in the index of the Settings window. The index itself is `places.ts`; the places of each page are in
// its own file below `places/`, which write their entries with `onPage`.

import type { StringKey } from '../strings';
import type { AppInfo, ShellState } from '../types';
import type { PageId } from './pages';

/** What a row says under its title: one text, or one that depends on the state (the dock's hiding speaks of the edge it is on). */
export type Note = StringKey | ((s: ShellState) => StringKey);

export interface Place {
  page: PageId;
  /** The name of the row, which also names its control for a screen reader. */
  title: StringKey;
  note?: Note;
  /** Other words the row is found by: a key of a text of words, matched like the title. */
  also?: StringKey;
  /** The row has nothing to use: it only shows how something is (in Windows, or in the program). Find puts it behind the rows that change something. */
  shows?: true;
  /** The name of each word of the setting, for the rows that offer words (`Segments`, `Cards`). The words themselves are the table's. */
  choices?: Readonly<Record<string, StringKey>>;
  /** Whether the row is there now. The page asks the same (`here`), so that finding a row never leads to one that is not shown. */
  when?: (s: ShellState, info: AppInfo | null) => boolean;
  /**
   * For a row with `when` whose state is decided by another row of the same page: the name of that row (`dock.magnifyScale` is there while
   * `dock.magnify` is on). A link to the row while it is not there lights that row instead, which is where the person can bring it back. Without
   * it the heading of the page is lit.
   */
  needs?: string;
  /**
   * For a row that is there and cannot be used while another setting is as it is (a mark for open apps while the dock marks none): the text
   * that says why, and undefined when the row can be used. The row is drawn dimmed, its control is off, and the words replace its note.
   */
  off?: (s: ShellState) => StringKey | undefined;
}

/** What a places file writes: the page is the file's, said once. */
export type Entry = Omit<Place, 'page'>;

/** The places of one page: the entries of its file, each with the page. */
export function onPage(page: PageId, entries: Readonly<Record<string, Entry>>): Readonly<Record<string, Place>> {
  return Object.fromEntries(Object.entries(entries).map(([name, entry]) => [name, { ...entry, page }]));
}
