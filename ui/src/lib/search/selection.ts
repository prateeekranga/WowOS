// Which row of Search is chosen, kept by the row's KEY and never by its position.
//
// The list changes under the person's hands: file rows arrive a moment after the text, in front of the web row.
// A position that was the web row's a moment ago would then be a file's, and the same Enter that searches the web
// would open a file. So the chosen row is remembered by its key; positions are worked out from it every time
// the list is read. Pure, so every order of events can be tested.

/** The least a row must say about itself. */
export interface Row {
  key: string;
  kind: string;
}

/** What was chosen, and for which text. A choice made for other text is not one any more: a new text starts again from the top. */
export interface Pick {
  text: string;
  key: string;
}

/**
 * The row that is chosen when nothing was chosen: the first one that is not a file. A file is never what Enter takes on its own, so when
 * only files are left (the web row is off and nothing else matched) nothing is chosen, and Enter does nothing until a key picks a row. Nothing
 * is chosen either while nothing is typed: the rows are then what the person often opens, and none of them is started by a stray Enter.
 * Null for an empty list.
 */
export function defaultKey(rows: readonly Row[], text: string): string | null {
  if (text.trim() === '') return null;
  return rows.find((row) => row.kind !== 'file')?.key ?? null;
}

/**
 * The key of the chosen row: the pick, if it was made for this text and its row is still in the list; otherwise
 * the default. A row that has gone (the answer that held it was replaced by one with none, or by a note) does not
 * hand its place to a neighbour, which could be a file: the choice goes back to the default.
 */
export function chosenKey(rows: readonly Row[], pick: Pick | null, text: string): string | null {
  if (pick && pick.text === text && rows.some((row) => row.key === pick.key)) return pick.key;
  return defaultKey(rows, text);
}

/** The position of the chosen row in the list as it is now, or -1 when the list is empty. */
export function chosenIndex(rows: readonly Row[], pick: Pick | null, text: string): number {
  const key = chosenKey(rows, pick, text);
  return key === null ? -1 : rows.findIndex((row) => row.key === key);
}

/**
 * The pick to keep after the list changed: the same one while its row is still there, otherwise one for the default, so that
 * the choice does not move again if the row that went comes back. Null for an empty list. The same object when nothing changes.
 */
export function settle(rows: readonly Row[], pick: Pick | null, text: string): Pick | null {
  const key = chosenKey(rows, pick, text);
  if (key === null) return null;
  return pick && pick.text === text && pick.key === key ? pick : { text, key };
}

/**
 * The choice after an arrow key or Tab, one row down (`1`) or up (`-1`), wrapping round. Where nothing is chosen the first key takes the first row,
 * or going up the last. Null when there are no rows.
 */
export function step(rows: readonly Row[], pick: Pick | null, text: string, direction: 1 | -1): Pick | null {
  if (rows.length === 0) return null;
  const at = chosenIndex(rows, pick, text);
  const next = at < 0 ? (direction === 1 ? 0 : rows.length - 1) : (at + direction + rows.length) % rows.length;
  return { text, key: rows[next]!.key };
}

/**
 * Whether a pointer event is the pointer really moving. A list that changes under a pointer at rest can make the engine
 * report the pointer again where it already was, and the row it is over then would take the choice from the one the person
 * chose with the keys, at the very moment file rows arrive. Only an event at another place than the last one counts; the
 * first one after Search is shown says where the pointer is and nothing more, since Search may have opened under it.
 */
export function pointerMoved(last: { x: number; y: number } | null, x: number, y: number): boolean {
  return last !== null && (last.x !== x || last.y !== y);
}

/** The choice after the pointer moved over the row at `index`. Null, which means "leave it", for a position that is not a row. */
export function point(rows: readonly Row[], index: number, text: string): Pick | null {
  const row = Number.isInteger(index) ? rows[index] : undefined;
  return row ? { text, key: row.key } : null;
}

// Rows that move under the pointer ------------------------------------------------------------------------------
//
// A click names a place on the screen, and the list can change while the hand is already on its way: file rows
// come in front of the web row, a window opens or closes somewhere else. The click then lands on a row that
// was not there when the person aimed. Such a click only chooses the row, which shows what it is; the next one runs it.

/** For how long after a row came to stand where it stands a click on it is not taken as meant for it, in milliseconds: a little more than a person needs to see a change and stop. */
export const AIM_TIME = 350;

/** What stands in the list from top to bottom, so that two moments can be compared: the key of each row, marked on the one that has a line above it (the heading over the files, or the note), which stands lower for it. */
export function stands(rows: readonly Row[], lineAbove: number): string[] {
  return rows.map((row, i) => (i === lineAbove ? `|${row.key}` : row.key));
}

/** The first row that does not stand where it stood before, and since when, on the clock of `Event.timeStamp`. */
export interface Shift {
  from: number;
  at: number;
}

/**
 * The shift after the list changed at `at`: from the first row that is new or stands somewhere else. The same object when no
 * row that is there now has moved. A change on the heels of another counts from the higher of the two places.
 */
export function shifted(before: readonly string[], now: readonly string[], last: Shift, at: number): Shift {
  let from = 0;
  while (from < now.length && before[from] === now[from]) from++;
  if (from === now.length) return last;
  return { from: at - last.at < AIM_TIME ? Math.min(from, last.from) : from, at };
}

/** Whether a click at `at` on the row at `index` was meant for that row: the row has stood there long enough to be seen. */
export function meant(index: number, shift: Shift, at: number): boolean {
  return index < shift.from || at - shift.at >= AIM_TIME;
}
