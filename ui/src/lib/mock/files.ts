import { MAX_ROWS } from '../search/files';
import type { FileRow, NewestFile } from '../types';

// The files of the stand-in computer, for Search in the browser: all made up. The real core asks Windows' index; this
// answers from a short list, in the shape the core sends (`FileRow`), so that the rows, the notes and opening can be tried
// and tested without Windows. The ranking is a rough copy of the engine's: a name that starts with the first word comes
// first, then the others, each group in the order of the list.

interface Item {
  name: string;
  /** The folder as the core shows it: the profile folder is `~`. */
  place: string;
  /** The folder as Windows has it. */
  folder: string;
  isFolder?: boolean;
  /** Days before now, or null for an item the index has no date for. */
  ageDays: number | null;
  /** Never started from Search. */
  runs?: boolean;
  /** Opening it finds nothing there: the index was behind the disk. */
  gone?: boolean;
}

const PROFILE = 'C:\\Users\\someone';

/** What the stand-in knows. The names are made up; one holds an override character, as a name made to look like another can. */
const ITEMS: Item[] = [
  { name: 'Notes.txt', place: '~\\Documents', folder: `${PROFILE}\\Documents`, ageDays: 2 },
  { name: 'Notes from the trip.docx', place: '~\\Documents\\Travel', folder: `${PROFILE}\\Documents\\Travel`, ageDays: 40 },
  { name: 'Budget.xlsx', place: '~\\Documents\\Finance', folder: `${PROFILE}\\Documents\\Finance`, ageDays: 9 },
  // The index is behind the disk for this one: opening it says it is no longer there.
  { name: 'Budget 2026.pdf', place: 'D:\\Archive', folder: 'D:\\Archive', ageDays: 300, gone: true },
  { name: 'setup.exe', place: '~\\Downloads', folder: `${PROFILE}\\Downloads`, ageDays: 1, runs: true },
  // "invoice", the override U+202E, then "txt.exe": drawn naively it reads "invoiceexe.txt".
  { name: 'invoice\u202Etxt.exe', place: '~\\Downloads', folder: `${PROFILE}\\Downloads`, ageDays: 3, runs: true },
  { name: 'Reports', place: '~\\Documents', folder: `${PROFILE}\\Documents`, isFolder: true, ageDays: 20 },
  { name: 'Photos', place: 'D:\\Archive', folder: 'D:\\Archive', isFolder: true, ageDays: 400 },
  { name: 'تقرير.pdf', place: '~\\Documents', folder: `${PROFILE}\\Documents`, ageDays: 5 },
  { name: 'Roadmap.pptx', place: '\\\\office\\share\\Plans', folder: '\\\\office\\share\\Plans', ageDays: 14 },
  { name: 'Readme', place: '~\\Documents\\Projects\\Sketchbook', folder: `${PROFILE}\\Documents\\Projects\\Sketchbook`, ageDays: null },
  {
    name: 'Notes about the meeting with the whole team on the first of the month, final version, reviewed.txt',
    place: '~\\Documents\\Work\\Meetings\\A very long folder name that does not fit on a line of Search',
    folder: `${PROFILE}\\Documents\\Work\\Meetings\\A very long folder name that does not fit on a line of Search`,
    ageDays: 60,
  },
];

const DAY = 86_400;

/** The lower-case text after the last dot, as the core reads an extension: nothing for a folder or for a name without one. */
function extOf(item: Item): string {
  if (item.isFolder) return '';
  const dot = item.name.lastIndexOf('.');
  return dot < 0 ? '' : item.name.slice(dot + 1).toLowerCase();
}

function iconOf(item: Item, ext: string): string {
  if (item.isFolder) return 'folder';
  return /^[a-z0-9_+-]{1,20}$/.test(ext) ? `ext:${ext}` : 'ext:';
}

/** What the stand-in finds for a query that was already trimmed: every word must be in the name. Best first, at most five. */
export function findMockItems(query: string): Item[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  const found = ITEMS.filter((item) => {
    const name = item.name.toLowerCase();
    return words.every((word) => name.includes(word));
  });
  const first = words[0]!;
  const starts = found.filter((item) => item.name.toLowerCase().startsWith(first));
  return [...starts, ...found.filter((item) => !starts.includes(item))].slice(0, MAX_ROWS);
}

/** An item as the core sends it, for row `row` of a set. `now` is in seconds. */
export function mockRow(item: Item, row: number, now: number): FileRow {
  const ext = extOf(item);
  const path = `${item.folder}\\${item.name}`;
  return {
    row,
    name: item.name,
    place: item.place,
    path,
    folder: item.isFolder === true,
    modified: item.ageDays === null ? null : Math.floor(now - item.ageDays * DAY),
    ext,
    runs: item.runs === true,
    icon: iconOf(item, ext),
  };
}

/** Whether opening this item finds nothing: the index was behind the disk. */
export function isGone(item: Item): boolean {
  return item.gone === true;
}

export type MockItem = Item;

/** What came into the stand-in's Downloads: its name, the size of its picture in hundredths of the room for it, and what is special. */
interface Newcomer {
  name: string;
  picture?: [width: number, height: number];
  isFolder?: boolean;
  runs?: boolean;
  /** It has been taken away since the panel was opened. */
  gone?: boolean;
}

/** The newest first. The names are made up: long ones, one from right to left, one that pretends to be something else. */
const NEWEST: Newcomer[] = [
  { name: 'Harbour at dusk.jpg', picture: [100, 67] },
  { name: 'Boarding pass.pdf', picture: [71, 100] },
  { name: 'Floor plan.png', picture: [100, 100] },
  { name: 'Reader setup.exe', runs: true },
  { name: 'Annual report with all of its appendices, second draft, reviewed.docx', picture: [71, 100] },
  { name: 'Letters' , isFolder: true },
  { name: 'Panorama from the tower.jpg', picture: [100, 34] },
  { name: 'Invoice 0317.pdf', picture: [71, 100], gone: true },
  { name: 'theme-icons-2.4.1-source.zip' },
  { name: '\u0635\u0648\u0631\u0629.jpg', picture: [75, 100] },
  { name: 'invoice\u202Etxt.exe', runs: true },
  { name: 'Demo recording.mp3' },
  { name: 'Table of trains.xlsx', picture: [100, 80] },
  { name: 'Portrait.png', picture: [66, 100] },
  { name: 'notes', picture: [71, 100] },
];
/** How many files the stand-in's Downloads has, with older ones that are not sent. */
export const NEWEST_ALL = 1230;

/** The newest files as the core sends them, at most so many. */
export function mockNewest(most = NEWEST.length): (NewestFile & { gone: boolean })[] {
  const hex = (n: number, digits: number) => n.toString(16).padStart(digits, '0');
  return NEWEST.slice(0, most).map(({ name, picture, isFolder = false, runs = false, gone = false }, i) => ({
    name,
    folder: isFolder,
    runs,
    icon: iconOf({ name, place: '', folder: '', isFolder, ageDays: null }, extOf({ name, place: '', folder: '', isFolder, ageDays: null })),
    picture: picture ? `file:${hex(picture[0], 2)}${hex(picture[1], 2)}${hex(i + 1, 12)}` : null,
    gone,
  }));
}
