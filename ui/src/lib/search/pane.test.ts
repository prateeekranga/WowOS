import { describe, expect, it } from 'vitest';
import type { DockApp, DockItem, FileRow, Peek } from '../types';
import { dayText } from '../locale';
import { fileResult } from './files';
import { factsOfPeek, viewOf } from './pane';
import type { Look } from './peek.svelte';
import { search, type SearchContext } from './sources';

/** The day of 1_700_000_000 in this computer's own time zone, which is what a person is shown. */
const MODIFIED = `Modified ${dayText(1_700_000_000, 'en-US')}`;
const none: Look = { is: 'none' };
const peek = (over: Partial<Peek> = {}): Peek => ({
  typeName: 'Text Document',
  size: 2048,
  modified: 1_700_000_000,
  items: null,
  pixels: null,
  here: true,
  text: null,
  more: false,
  picture: null,
  app: null,
  ...over,
});
const here = (over: Partial<Peek> = {}): Look => ({ is: 'here', peek: peek(over) });

const row = (over: Partial<FileRow> = {}): FileRow => ({
  row: 0,
  name: 'Notes.txt',
  place: '~\\Documents',
  path: 'C:\\Users\\someone\\Documents\\Notes.txt',
  folder: false,
  modified: 1_700_000_000,
  ext: 'txt',
  runs: false,
  icon: 'ext:txt',
  ...over,
});

const app = (id: string, name: string, titles: string[]): DockApp => ({
  kind: 'app',
  id,
  name,
  icon: id,
  pinned: true,
  running: titles.length > 0,
  attention: false,
  launching: false,
  elevated: false,
  windows: titles.map((title, i) => ({ id: i + 1, title, minimized: false, focused: i === 0 })),
});

const dock: DockItem[] = [app('browser', 'Browser', ['Holiday plans', 'Inbox', '']), app('paint', 'Paint', [])];
const context: SearchContext = { apps: [{ id: 'browser', name: 'Browser' }, { id: 'paint', name: 'Paint' }], dock, engine: 'bing', theme: 'dark', locale: 'en-US' };
const first = (query: string, over: Partial<SearchContext> = {}) => search(query, { ...context, ...over })[0]!;

describe('the pane for a file', () => {
  it('says what its row says until the look comes', () => {
    const view = viewOf(fileResult(row(), 1), none, dock, 'en-US');
    expect(view).toMatchObject({ look: 'file', icon: 'ext:txt', picture: null, title: 'Notes.txt', subtitle: 'TXT', text: null, note: '' });
    expect(view.facts).toEqual([MODIFIED]);
  });

  it('says what Windows says of it when the look has come: its kind, size, size in pixels and day, and Windows\u2019 picture of it', () => {
    const view = viewOf(fileResult(row({ name: 'Harbour.jpg', ext: 'jpg' }), 1), here({ typeName: 'JPG File', size: 1_572_864, pixels: [4000, 3000], picture: 'file:abc', text: null }), dock, 'en-US');
    expect(view).toMatchObject({ look: 'file', picture: 'file:abc', subtitle: 'JPG File', text: null });
    expect(view.facts).toEqual(['1.5 MB', '4,000 \u00d7 3,000', MODIFIED]);
  });

  it('gives the beginning of a text, and says when it goes on', () => {
    const view = viewOf(fileResult(row(), 1), here({ text: 'first\r\nsecond', more: true, app: 'Notepad' }), dock, 'en-US');
    expect(view.text).toBe('first\nsecond');
    expect(view.note).toBe('The text goes on.');
    expect(viewOf(fileResult(row(), 1), here({ text: 'short', app: 'Notepad' }), dock, 'en-US').note).toBe('Opens with Notepad');
  });

  it('says how many things a folder has', () => {
    const folder = fileResult(row({ name: 'Reports', folder: true, ext: '', icon: 'folder' }), 1);
    expect(viewOf(folder, here({ typeName: 'File folder', size: null, items: 12 }), dock, 'en-US').facts).toEqual(['12 items', MODIFIED]);
    expect(viewOf(folder, here({ typeName: 'File folder', size: null, items: 1 }), dock, 'en-US').facts[0]).toBe('1 item');
    expect(viewOf(folder, here({ typeName: 'File folder', size: null, items: 0 }), dock, 'en-US').facts[0]).toBe('Empty');
    expect(viewOf(folder, none, dock, 'en-US').subtitle).toBe('Folder');
  });

  it('says that nothing of a file on a server or in the cloud is read, and that a file that is gone is gone', () => {
    const view = viewOf(fileResult(row(), 1), here({ here: false, typeName: '', size: null, text: null }), dock, 'en-US');
    expect(view.note).toBe('Not on this computer. Nothing of it is read here.');
    expect(view.text).toBeNull();
    expect(view.facts).toEqual([MODIFIED]);
    expect(viewOf(fileResult(row(), 1), { is: 'gone' }, dock, 'en-US').note).toBe('That item is no longer there.');
  });

  it('cleans a name and the beginning of a file of what could turn the text round it', () => {
    const view = viewOf(fileResult(row({ name: 'invoice\u202Etxt.exe' }), 1), here({ text: 'a\u202Eb', typeName: 'A\u2067B' }), dock, 'en-US');
    expect(view.title).toBe('invoice\ufffdtxt.exe');
    expect(view.text).toBe('a\ufffdb');
    expect(view.subtitle).toBe('A\ufffdB');
  });
});

describe('the pane for the rest', () => {
  it('lists the windows an app has open, and says when it is not open', () => {
    const open = viewOf(first('browser'), none, dock, 'en-US');
    expect(open).toMatchObject({ look: 'icon', icon: 'browser', title: 'Browser', subtitle: 'App', windows: ['Holiday plans', 'Inbox'], closed: false });
    const closed = viewOf(first('paint'), none, dock, 'en-US');
    expect(closed).toMatchObject({ title: 'Paint', windows: [], closed: true });
  });

  it('shows no more windows than the pane has room for', () => {
    const many = [app('browser', 'Browser', Array.from({ length: 20 }, (_, i) => `Window ${i}`))];
    expect(viewOf(first('browser', { dock: many }), none, many, 'en-US').windows).toHaveLength(6);
  });

  it('shows a sum large, with how it was asked below it', () => {
    const view = viewOf(first('12 * 12'), none, dock, 'en-US');
    expect(view).toMatchObject({ look: 'sum', title: '144', subtitle: '12 * 12', note: 'Enter to copy' });
    const conversion = viewOf(first('12 km in miles'), none, dock, 'en-US');
    expect(conversion).toMatchObject({ look: 'sum', title: '7.456454 mi', subtitle: '12 km' });
  });

  it('names a window by its title and its app, and the web row by what it searches', () => {
    expect(viewOf(first('holiday'), none, dock, 'en-US')).toMatchObject({ title: 'Holiday plans', subtitle: 'Open window of Browser', look: 'icon' });
    const web = search('cats', context).at(-1)!;
    expect(viewOf(web, none, dock, 'en-US')).toMatchObject({ look: 'symbol', glyph: 'search', title: 'cats', subtitle: 'Searches the web with Bing' });
    const address = search('https://example.com', context)[0]!;
    expect(viewOf(address, none, dock, 'en-US')).toMatchObject({ title: 'example.com', subtitle: 'Opens in your browser' });
  });

  it('names a page and an action by their kind, with a symbol', () => {
    expect(viewOf(first('display'), none, dock, 'en-US')).toMatchObject({ look: 'symbol', glyph: 'gear', title: 'Display', subtitle: 'Windows Settings' });
    expect(viewOf(first('lock screen'), none, dock, 'en-US')).toMatchObject({ glyph: 'shield', subtitle: 'Action' });
    expect(viewOf(first('dock'), none, dock, 'en-US')).toMatchObject({ glyph: 'logo', title: 'Dock', subtitle: 'WowOS Settings' });
  });
});

describe('factsOfPeek', () => {
  it('leaves out what is not known, and the size of a file that is not here', () => {
    expect(factsOfPeek(peek({ size: null, modified: null }), null, 'en-US')).toEqual([]);
    expect(factsOfPeek(peek({ here: false, size: 99 }), null, 'en-US')).toEqual([MODIFIED]);
    expect(factsOfPeek(peek({ size: 12 }), 5, 'en-US')[0]).toBe('12 bytes');
  });
});
