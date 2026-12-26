import { dayText } from './locale';
import { t } from './strings';
import type { QuickShow } from './types';

// Quick Preview: in what way a file is shown, how large the window is for it, and what is said about it. The core reads the file
// (`src-tauri/src/quick.rs`). Lengths are CSS pixels.

export interface Size {
  width: number;
  height: number;
}

/** The line with the name and the buttons. */
export const HEADER = 46;
/** Space around what is shown, below that line. */
export const INSET = 8;
/** Space around a text, on its sheet. */
export const TEXT_PAD = 16;
/** The picture on the cover of a sound, or its icon where it has none, and the player below. */
export const COVER = 220;
export const ICON = 96;
export const PLAYER = 54;

/** What stays free of the display around the window. */
const MARGIN = 20;
/** With less, there is no room for the name beside the buttons. */
const LEAST: Size = { width: 440, height: 208 };
/** Room for lines of a little more than a hundred characters. */
const SHEET_WIDTH = 860;
/** The width at which a page of paper is about as large as on paper. The rest of it is reached with the wheel. */
const PAGES_WIDTH = 880;
/** Smaller than this, a film has no room for its buttons, and is enlarged. */
const FILM_WIDTH = 480;
/** The size of a film until it has said how large it is. */
const FILM: Size = { width: 640, height: 360 };
/** The part of the room that is filled by a drawing made of lines, which is sharp at any size. */
const DRAWING = { width: 0.6, height: 0.75 };

/** `text`: the text itself. `picture`: one that Windows made. `frame`: a film or a drawing, `sound` and `pages` (a PDF) are frames too. */
export type QuickShape = 'text' | 'picture' | 'frame' | 'sound' | 'pages' | 'card';

/** In what way it is shown. Where there is nothing to see, a card has its icon and what is known of it. */
export function shapeOf(show: Pick<QuickShow, 'kind' | 'frame' | 'picture' | 'text'>): QuickShape {
  if (show.frame !== null) return show.kind === 'sound' ? 'sound' : show.kind === 'pdf' ? 'pages' : 'frame';
  if (show.text) return 'text';
  return show.picture ? 'picture' : 'card';
}

export interface QuickLayout extends Size {
  /** How large the picture, the film or the drawing is drawn. Null for what fills the window. */
  content: Size | null;
}

/** Makes `size` smaller until it fits, or larger, but not by more than `most` times. */
function fit(size: Size, room: Size, most = 1): Size {
  const by = Math.min(most, room.width / size.width, room.height / size.height);
  return { width: Math.round(size.width * by), height: Math.round(size.height * by) };
}

/** How large a film or a drawing is drawn that says it is `natural`, in its own pixels. */
function drawn(show: QuickShow, natural: Size | null, ratio: number, room: Size): Size {
  const known = natural !== null && natural.width > 0 && natural.height > 0;
  if (show.grows) {
    // One that does not say how large it is has no shape of its own either.
    const size = known ? natural : { width: 1, height: 1 };
    return fit(size, room, Math.max(1, Math.min((room.width * DRAWING.width) / size.width, (room.height * DRAWING.height) / size.height)));
  }
  const size = known ? { width: natural.width / ratio, height: natural.height / ratio } : FILM;
  return fit(size, room, show.kind === 'video' ? Math.max(1, FILM_WIDTH / size.width) : 1);
}

/**
 * How large the window is for a file, and how large the file is drawn in it.
 *
 * @param natural what the frame has said of its size, in the file's own pixels; or how high a text is in a window of this width
 * @param ratio how many pixels of the display there are for one of the page
 * @param before the size of the window now, while it goes from file to file. It then grows, but it does not become smaller: a window
 * that jumps at every file is hard to look at.
 */
export function layoutQuick(show: QuickShow, natural: Size | null, ratio: number, before: Size | null): QuickLayout {
  const most = { width: Math.max(1, show.room.width - MARGIN * 2), height: Math.max(1, show.room.height - MARGIN * 2) };
  const room = { width: Math.max(1, most.width - INSET * 2), height: Math.max(1, most.height - HEADER - INSET) };
  const shape = shapeOf(show);
  let content: Size | null = null;
  let wanted: Size;
  if (shape === 'picture') wanted = content = fit(show.picture!, room);
  else if (shape === 'frame') wanted = content = drawn(show, natural, ratio || 1, room);
  else if (shape === 'pages') wanted = { width: PAGES_WIDTH, height: room.height };
  else if (shape === 'text') wanted = { width: SHEET_WIDTH, height: natural ? natural.height + TEXT_PAD * 2 : 0 };
  else if (shape === 'sound') wanted = { width: 0, height: (show.picture ? COVER : ICON) + PLAYER + 44 };
  else wanted = { width: 0, height: 0 };
  return {
    width: Math.min(most.width, Math.max(LEAST.width, before?.width ?? 0, wanted.width + INSET * 2)),
    height: Math.min(most.height, Math.max(LEAST.height, before?.height ?? 0, HEADER + wanted.height + INSET)),
    content,
  };
}

const UNITS = ['quick.size.kb', 'quick.size.mb', 'quick.size.gb', 'quick.size.tb'] as const;

/** The size of a file as File Explorer says it, in units of 1,024 bytes. Empty when it is not known. */
export function fileSize(bytes: number | null, locale: string | undefined): string {
  if (bytes === null || !Number.isFinite(bytes) || bytes < 0) return '';
  const number = (value: number, digits: number) => new Intl.NumberFormat(locale, { maximumSignificantDigits: digits }).format(value);
  if (bytes < 1000) return t(bytes === 1 ? 'quick.size.byte' : 'quick.size.bytes', { size: number(bytes, 3) });
  let size = bytes / 1024;
  let unit = 0;
  // Three digits are enough, so 1,000 of one unit are one of the next.
  while (size >= 999.5 && unit < UNITS.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return t(UNITS[unit]!, { size: number(size, 3) });
}

/** What is said about a file beside its name: how many are selected with it, its kind, its size, and how much is in it. */
export function factsOf(show: QuickShow, natural: Size | null, locale: string | undefined): string[] {
  const number = (value: number) => new Intl.NumberFormat(locale).format(value);
  const drawnSize = natural && natural.width > 0 && !show.grows ? ([natural.width, natural.height] as const) : null;
  const pixels = show.pixels ?? drawnSize;
  return [
    show.count > 1 ? t('quick.selected', { count: number(show.count) }) : '',
    show.typeName,
    fileSize(show.size, locale),
    pixels ? t('quick.pixels', { width: number(pixels[0]), height: number(pixels[1]) }) : '',
    show.items === null ? '' : show.items === 0 ? t('quick.items.none') : show.items === 1 ? t('quick.items.one') : t('quick.items', { count: number(show.items) }),
  ].filter((fact) => fact !== '');
}

/** What a card says below the icon: when it was changed, and why there is nothing more to see where the person would expect it. */
export function notesOf(show: QuickShow, locale: string | undefined): string[] {
  const day = dayText(show.modified, locale);
  return [
    day && t('quick.modified', { day }),
    show.here ? '' : t('quick.elsewhere'),
    show.locked ? t('quick.locked') : '',
    show.kind === 'text' && show.text === '' && !show.reading ? t('quick.empty') : '',
  ].filter((note) => note !== '');
}

/** What a frame has said: how large the file in it is, in its own pixels, or that it cannot be shown. Null for anything else. */
export function saidBy(data: unknown): Size | 'failed' | null {
  if (typeof data !== 'object' || data === null) return null;
  const { failed, width, height } = data as Record<string, unknown>;
  if (failed === true) return 'failed';
  const isLength = (n: unknown): n is number => typeof n === 'number' && n >= 0 && n <= 100_000;
  return isLength(width) && isLength(height) ? { width, height } : null;
}

/** How long the page may take to get this ready, while what is there stays on the screen, milliseconds. */
export function patienceFor(show: QuickShow): number {
  // Something better is on its way, and most of the time it is quicker than this.
  if (show.reading) return 250;
  const shape = shapeOf(show);
  return shape === 'text' || shape === 'card' ? 0 : 2000;
}
