import { dayText } from '../locale';
import { fileSize } from '../quick';
import { t } from '../strings';
import type { DockItem, Peek } from '../types';
import type { GlyphName } from '../ui/Glyph.svelte';
import { kindWords, plain } from './files';
import { kindKey, titleOf } from './describe';
import type { Look } from './peek.svelte';
import type { Result } from './sources';

// What the pane beside Search's list says of the chosen row. Worked out here, as plain data, so that the page only draws it and what it says
// can be tested: a file by what Windows says of it, an app by the windows it has open, a sum large, anything else by its name and kind. Every
// text that comes from outside (a name, a window title, the beginning of a file) is drawn isolated by the page and is cleaned here.

/** The pane for one row. */
export interface PaneView {
  /** What shape the picture has: a file's own (large), an icon of an app or a kind of file, a symbol, or a sum, which is the text itself. */
  look: 'file' | 'icon' | 'symbol' | 'sum';
  /** `file:<word>`: Windows' picture of the file, once the look has come. */
  picture: string | null;
  /** The key of an icon (`bridge.iconUrl`), or a symbol to draw when there is none. */
  icon: string | null;
  glyph: GlyphName | null;
  title: string;
  /** One quieter line: what kind of thing it is. */
  subtitle: string;
  /** Short facts, each on a line of its own: size, how large a picture is, how many things a folder has, when it changed. */
  facts: string[];
  /** The beginning of a text file. */
  text: string | null;
  /** The titles of the windows an app has open, or none for an app that is not open (`windows` is then empty and `closed` is true). */
  windows: string[];
  closed: boolean;
  /** One quiet sentence at the foot: where the file is not, that the text goes on, or what Enter does. */
  note: string;
}

/** How many lines of an app's windows are shown. */
const MOST_WINDOWS = 6;

const blank = (): PaneView => ({ look: 'symbol', picture: null, icon: null, glyph: null, title: '', subtitle: '', facts: [], text: null, windows: [], closed: false, note: '' });

/** Titles from other programs: each is cleaned of what could turn the text round it, as a file's name is. */
const titles = (windows: readonly { title: string }[]): string[] => windows.map((win) => plain(win.title)).filter((title) => title !== '');

/** The beginning of a file as lines: line ends are one kind, a tab is a few spaces, and what could turn the text round it is shown as what it is. */
const linesOf = (text: string): string => text.replace(/\r\n?/g, '\n').replace(/\t/g, '    ').split('\n').map(plain).join('\n');

/** The facts of a file's look: its size, how large its picture is, how many things it has, and when it changed. */
export function factsOfPeek(peek: Peek, modified: number | null, locale: string | undefined): string[] {
  const number = (value: number) => new Intl.NumberFormat(locale).format(value);
  const day = dayText(peek.modified ?? modified, locale);
  return [
    peek.here ? fileSize(peek.size, locale) : '',
    peek.pixels ? t('quick.pixels', { width: number(peek.pixels[0]), height: number(peek.pixels[1]) }) : '',
    peek.items === null ? '' : peek.items === 0 ? t('quick.items.none') : peek.items === 1 ? t('quick.items.one') : t('quick.items', { count: number(peek.items) }),
    day && t('quick.modified', { day }),
  ].filter((fact) => fact !== '');
}

/**
 * What the pane shows for `result`. `look` is what the core said of a file, and `dock` the apps that are in the dock, for the windows of an app.
 * Nothing is asked of the core here: a file whose look has not come shows what its row says, and is filled in when it does.
 */
export function viewOf(result: Result, look: Look, dock: readonly DockItem[], locale: string | undefined): PaneView {
  const view = blank();
  view.title = titleOf(result);

  if (result.kind === 'file' && result.file) {
    const file = result.file;
    view.look = 'file';
    view.icon = result.icon ?? null;
    view.title = plain(result.title);
    view.subtitle = kindWords(file);
    view.facts = [dayText(file.modified, locale) && t('quick.modified', { day: dayText(file.modified, locale) })].filter((fact) => fact !== '');
    if (look.is === 'gone') {
      view.note = t('search.files.gone');
    } else if (look.is === 'here') {
      const peek = look.peek;
      if (peek.typeName !== '') view.subtitle = plain(peek.typeName);
      view.facts = factsOfPeek(peek, file.modified, locale);
      view.picture = peek.picture;
      view.text = peek.text !== null && peek.text !== '' ? linesOf(peek.text) : null;
      if (!peek.here) view.note = t('search.pane.elsewhere');
      else if (peek.more) view.note = t('search.pane.more');
      else if (peek.app) view.note = t('search.pane.opens', { app: plain(peek.app) });
    }
    return view;
  }

  if (result.kind === 'sum') {
    view.look = 'sum';
    // A conversion says how the question was read, and a sum what it was.
    view.title = result.title;
    view.subtitle = result.detail ? plain(result.detail) : t(kindKey(result));
    view.note = t('search.copyHint');
    return view;
  }

  view.icon = result.icon ?? null;
  view.glyph = result.glyph ?? null;
  view.look = result.icon !== undefined ? 'icon' : 'symbol';
  view.subtitle = t(kindKey(result));

  if (result.run.do === 'app') {
    const id = result.run.id;
    const open = dock.find((item) => item.kind === 'app' && item.id === id);
    const windows = open && open.kind === 'app' ? titles(open.windows) : [];
    view.windows = windows.slice(0, MOST_WINDOWS);
    view.closed = windows.length === 0;
  } else if (result.kind === 'window') {
    view.title = plain(result.title);
    view.subtitle = t('search.pane.window', { app: plain(result.detail ?? '') });
  } else if (result.kind === 'web') {
    view.subtitle = result.key === 'web' ? t('search.pane.web', { engine: result.detail ?? '' }) : t('search.pane.address');
    view.title = result.key === 'web' ? plain(result.title) : result.title;
  }
  return view;
}
