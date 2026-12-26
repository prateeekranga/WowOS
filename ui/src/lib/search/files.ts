import { t, type StringKey } from '../strings';
import type { FileRow, FilesAnswer, FilesNote } from '../types';
import type { FileInfo, Result } from './sources';

// Files and folders in Search: when to ask for them, which answer to believe, and how a row is written.
// Pure, so the rules (and above all "a late answer never changes what Enter does") can be tested without a page.
//
// The core searches on a thread of its own and answers with an event. The page numbers every request, and an
// answer says which request it is for and what text it searched; an answer is believed only while both still
// match. Rows for an older text are never on screen: the text changing clears them at once.

/** A request is made for text of at least this many characters (counted as people count them, not as UTF-16 units). */
export const MIN_CHARS = 2;
/** How long typing must pause before a request is made, in milliseconds. */
export const ASK_DELAY = 150;
/** The core cuts a longer text to this many characters; the page does it first so that the echo can be compared. */
export const MAX_QUERY = 256;
/** The most file rows the core sends, and the most the page draws. */
export const MAX_ROWS = 5;

const BLANK = /[\s\u0085]/;

/**
 * The text without the white space at its ends: the core's list of white space (it includes U+0085, which `trim()` leaves)
 * and U+FEFF. Walked and not matched: a pattern for "white space up to the end" starts again at every space of a run, and
 * a pasted page can hold a run of many thousands.
 */
function trimmed(text: string): string {
  let start = 0;
  let end = text.length;
  while (start < end && BLANK.test(text.charAt(start))) start++;
  while (end > start && BLANK.test(text.charAt(end - 1))) end--;
  return text.slice(start, end);
}

/**
 * The text as the core is asked about it and echoes it back: trimmed the way the core trims, and cut to `MAX_QUERY`
 * characters. The core does both again and finds nothing to do, so what it echoes is what was sent.
 */
export function queryOf(text: string): string {
  // A character is at most two UTF-16 units, so this much holds every character that is kept, and a pasted
  // megabyte is not turned into an array of its characters.
  const characters = Array.from(trimmed(text).slice(0, MAX_QUERY * 2));
  // The cut can fall behind a space.
  return trimmed(characters.slice(0, MAX_QUERY).join(''));
}

/** Whether to ask the core for files: the switch is on and there are two characters after trimming. */
export function shouldAsk(text: string, on: boolean): boolean {
  return on && Array.from(queryOf(text)).length >= MIN_CHARS;
}

/** Whether an answer is for the newest request and for the text that is in the box now. Everything else is dropped without a word. */
export function accepts(answer: Pick<FilesAnswer, 'ask' | 'query'>, latestAsk: number, currentText: string): boolean {
  return answer.ask === latestAsk && answer.query === queryOf(currentText);
}

// What the core sent --------------------------------------------------------------------------------------

const notes: readonly string[] = ['busy', 'slow', 'unavailable', 'failed', 'off'] satisfies FilesNote[];
/** The keys the icon protocol answers for a file: the picture of its type, never of the file itself. */
const ICON_KEY = /^(?:folder|ext:[a-z0-9_+-]{0,20})$/;

function readRow(value: unknown): FileRow | null {
  if (typeof value !== 'object' || value === null) return null;
  const r = value as Record<string, unknown>;
  const { row, name, place, path, folder, modified, ext, runs, icon } = r;
  if (typeof row !== 'number' || !Number.isSafeInteger(row) || row < 0) return null;
  if (typeof name !== 'string' || typeof place !== 'string' || typeof path !== 'string' || typeof ext !== 'string') return null;
  if (typeof folder !== 'boolean' || typeof runs !== 'boolean') return null;
  if (modified !== null && modified !== undefined && (typeof modified !== 'number' || !Number.isFinite(modified))) return null;
  // A key the icon protocol would not know is replaced by the plain picture rather than sent on to it.
  const key = typeof icon === 'string' && ICON_KEY.test(icon) ? icon : folder ? 'folder' : 'ext:';
  return { row, name, place, path, folder, modified: modified ?? null, ext, runs, icon: key };
}

/**
 * The answer in what the core sent on `search://files`, or null when it is not one. A page is not handed
 * what it can trust: every field is checked, a row that is wrong makes the whole answer wrong (it is
 * dropped, not half shown), and rows past the fifth are left out.
 */
export function readAnswer(payload: unknown): FilesAnswer | null {
  if (typeof payload !== 'object' || payload === null) return null;
  const a = payload as Record<string, unknown>;
  const { ask, query, set, hits, note } = a;
  if (typeof ask !== 'number' || !Number.isFinite(ask) || typeof query !== 'string') return null;
  if (typeof set !== 'number' || !Number.isSafeInteger(set) || set < 0 || !Array.isArray(hits)) return null;
  if (note !== null && note !== undefined && (typeof note !== 'string' || !notes.includes(note))) return null;
  const rows: FileRow[] = [];
  const seen = new Set<number>();
  for (const hit of hits.slice(0, MAX_ROWS)) {
    const row = readRow(hit);
    // Two rows with one number could not be told apart when one of them is opened.
    if (!row || seen.has(row.row)) return null;
    seen.add(row.row);
    rows.push(row);
  }
  // Rows of "no set" could never be opened, so they are not shown.
  if (rows.length > 0 && set === 0) return null;
  return { ask, query, set, hits: rows, note: (note as FilesNote | null | undefined) ?? null };
}

// What the page keeps about the files -----------------------------------------------------------------------------

/** The notes the page draws a line for; `off` says nothing. */
export type ShownNote = Exclude<FilesNote, 'off'>;

export interface FileFeed {
  /** The number of the newest request. Hiding and showing Search takes a number too, so that an answer for the last showing is never taken. */
  ask: number;
  /** The rows for the text in the box, best first. Empty until an answer for it is taken. */
  rows: FileRow[];
  /** Names the rows for `open_file`. */
  set: number;
  /** The one quiet line that stands where the rows would be, or null. */
  note: ShownNote | null;
  /** The core said the file search is not there: no more asking until Search is opened again. */
  gaveUp: boolean;
  /** The core has answered for the text in the box, with rows or with none. False from the moment the text changes until its answer is taken. */
  settled: boolean;
}

export function newFeed(ask = 0): FileFeed {
  return { ask, rows: [], set: 0, note: null, gaveUp: false, settled: false };
}

/** The text changed: rows and note for the old text are gone at once, and the answer for it is awaited. The same object when there was nothing to clear. */
export function typed(feed: FileFeed): FileFeed {
  return feed.rows.length === 0 && feed.note === null && feed.set === 0 && !feed.settled ? feed : { ...feed, rows: [], set: 0, note: null, settled: false };
}

/**
 * Whether an answer about files is still to come for `text`: files are on, the core has not given up, the text is long enough to be asked about and the answer
 * for it has not been taken. Search says "No results" only when this is false, so that the line never stands over rows that are about to arrive.
 */
export function awaiting(feed: FileFeed, text: string, on: boolean): boolean {
  return on && !feed.gaveUp && shouldAsk(text, on) && !feed.settled;
}

/** Search was prepared or hidden: a late answer for that showing must not be taken, and the next showing may ask again. */
export function reset(feed: FileFeed): FileFeed {
  return newFeed(feed.ask + 1);
}

/** The core refused the request `ask` (the command itself failed): no answer will come for it, so none is awaited. Another request's number is no business of this one. */
export function refused(feed: FileFeed, ask: number): FileFeed {
  return feed.ask === ask && !feed.settled ? { ...feed, settled: true } : feed;
}

/** The request to make when the pause in typing is over, and the feed that has taken its number; null when nothing is to be asked. */
export function due(feed: FileFeed, text: string, on: boolean): { feed: FileFeed; ask: number; query: string } | null {
  if (feed.gaveUp || !shouldAsk(text, on)) return null;
  const ask = feed.ask + 1;
  return { feed: { ...feed, ask }, ask, query: queryOf(text) };
}

/**
 * What an answer does to the feed. The same object when it is not taken (not the right shape, for an older request,
 * for other text); otherwise the rows or the note it brings. `text` is what is in the box now.
 */
export function answered(feed: FileFeed, payload: unknown, text: string): FileFeed {
  const answer = readAnswer(payload);
  if (!answer || !accepts(answer, feed.ask, text)) return feed;
  const note = answer.hits.length === 0 && answer.note !== null && answer.note !== 'off' ? answer.note : null;
  return {
    ...feed,
    rows: answer.hits,
    set: answer.hits.length > 0 ? answer.set : 0,
    note,
    gaveUp: feed.gaveUp || note === 'unavailable',
    settled: true,
  };
}

// Rows ---------------------------------------------------------------------------------------------------------------

/**
 * Text that comes from a file's own name or folder, made safe to draw. The characters that start or end a
 * right-to-left override, embedding or isolate (U+202A to U+202E, U+2066 to U+2069) are what lets `invoice` + U+202E +
 * `txt.exe` be drawn as `invoiceexe.txt`; wrapping the name in `<bdi>` keeps them from reaching its neighbours but not
 * from reversing the rest of the name, so they are shown as the replacement character, which is how a person can tell.
 * Other control characters, which would break a one-line row, are the same. Real right-to-left names need none of these.
 */
export function plain(text: string): string {
  return text.replace(/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/g, '\ufffd');
}

/** The key of a file row: unique inside one list, and tied to the set so that a row of another list can never be mistaken for it. */
export function rowKey(set: number, row: number): string {
  return `file:${set}:${row}`;
}

/** What a row of the result list is made from. */
export function fileResult(row: FileRow, set: number): Result {
  const file: FileInfo = { place: row.place, path: row.path, folder: row.folder, modified: row.modified, ext: row.ext, runs: row.runs };
  return { key: rowKey(set, row.row), kind: 'file', title: row.name, icon: row.icon, file, run: { do: 'file', set, row: row.row } };
}

/** The word at the right of a file row: "Folder", "Show in folder" for what is never started, the ending in capitals, or "File". */
export function kindWords(file: FileInfo): string {
  if (file.folder) return t('search.kind.folder');
  if (file.runs) return t('search.files.reveal');
  const ext = plain(file.ext);
  return ext === '' ? t('search.kind.file') : ext.toUpperCase();
}

/**
 * Whether Ctrl+Enter does something that Enter does not: only for a file that Enter opens. A folder is opened either way, and
 * what is never started is shown in its folder either way.
 */
export function canReveal(file: FileInfo): boolean {
  return !file.folder && !file.runs;
}

/** The kind as one plain word, for what is read aloud: "Folder" or "File". */
export function kindWord(file: FileInfo): StringKey {
  return file.folder ? 'search.kind.folder' : 'search.kind.file';
}

/** A row as a screen reader is told it: its name, its kind and its place, and for one that is never started, what Enter does. */
export function spokenFile(result: Result): string {
  const file = result.file;
  if (!file) return result.title;
  const name = plain(result.title);
  const kind = t(kindWord(file));
  const place = plain(file.place);
  const said = place === '' ? t('search.spoken.file.here', { name, kind }) : t('search.spoken.file', { name, kind, place });
  return file.runs ? `${said}. ${t('search.files.revealSpoken')}` : said;
}

/** The string for the line that says why there are no file rows, or null when there is no such line. */
export function noteKey(note: ShownNote | null): StringKey | null {
  return note === null ? null : (`search.files.note.${note}` as const);
}

/** What `open_file` rejected with, as one of its four words; anything else is a failure. */
export function openProblem(error: unknown): 'stale' | 'gone' | 'failed' | 'off' {
  const text = (error instanceof Error ? error.message : String(error)).trim();
  return text === 'stale' || text === 'gone' || text === 'off' ? text : 'failed';
}
