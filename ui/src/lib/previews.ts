import type { PreviewWindow, Rect } from './types';

// How the previews over the dock are laid out: a card for each window of an app, in up to three rows. A card has a line with the
// window's title, and below it the place for the window's picture. Windows draws the pictures itself, over whatever the page has
// there (`src-tauri/src/previews.rs`), so nothing else may be in those places. Lengths are CSS pixels, from the corner of the content.

/** Space around the cards, between them, and inside each. */
export const PANEL_PAD = 8;
export const CARD_GAP = 4;
export const CARD_PAD = 8;
/** The line with the title, and the space between it and the picture. */
export const TITLE = 22;
export const TITLE_GAP = 6;
/** The line that says how many windows are not shown. */
export const MORE = 24;

/** The largest a picture is drawn. A window that is smaller than this is not enlarged. */
const PICTURE = { width: 216, height: 124 };
/** The least a card is wide inside, so that there is room for some of the title. */
const MIN_INNER = 132;
/** Rows are no longer than this while everything fits, so that the way to each window is short. */
const ROW = 960;
const MOST_ROWS = 3;
/** When the windows do not fit, their pictures are made smaller in these steps before any is left out. */
const SMALLER = [1, 0.9, 0.8, 0.7, 0.6, 0.55];

interface Size {
  width: number;
  height: number;
}

export interface PreviewCard {
  window: PreviewWindow;
  rect: Rect;
  picture: Rect;
}

export interface PreviewLayout extends Size {
  cards: PreviewCard[];
  /** How many windows are not shown. The line that says so is below the cards. */
  more: number;
}

/** How large the picture of a window is drawn. One without a picture gets a place for the icon of its app. */
function pictureOf(window: PreviewWindow, scale: number): Size {
  const most = { width: PICTURE.width * scale, height: PICTURE.height * scale };
  if (!(window.width > 0 && window.height > 0)) return { width: Math.min(MIN_INNER, most.width), height: most.height };
  const fit = Math.min(1, most.width / window.width, most.height / window.height);
  return { width: window.width * fit, height: window.height * fit };
}

/** Puts things of these lengths into rows no longer than `limit`, in their order. A row has at least one, however long that is. */
function fill(lengths: readonly number[], gap: number, limit: number): number[][] {
  const rows: number[][] = [];
  let length = 0;
  lengths.forEach((one, i) => {
    const row = rows.at(-1);
    if (row && length + gap + one <= limit) {
      row.push(i);
      length += gap + one;
    } else {
      rows.push([i]);
      length = one;
    }
  });
  return rows;
}

/** The same with as few rows, but with the longest of them as short as it can be, so that no row is nearly empty. */
function fillEvenly(lengths: readonly number[], gap: number, limit: number): number[][] {
  let rows = fill(lengths, gap, limit);
  let [low, high] = [Math.max(0, ...lengths) - 1, limit];
  while (high - low > 1) {
    const middle = (low + high) / 2;
    const tried = fill(lengths, gap, middle);
    if (tried.length > rows.length) low = middle;
    else [rows, high] = [tried, middle];
  }
  return rows;
}

/**
 * Lays the windows out.
 *
 * @param room the most there is, the space around the cards included
 * @param ratio device pixels per CSS pixel: everything is put on whole device pixels, as the pictures are
 * @param hidden how many windows the app has besides these
 */
export function layoutPreviews(windows: readonly PreviewWindow[], room: Size, ratio = 1, hidden = 0): PreviewLayout {
  // The sums are done in device pixels, so that none is off by a part of one.
  const px = (css: number) => Math.round(css * ratio);
  const [pad, gap, inside, moreLine] = [px(PANEL_PAD), px(CARD_GAP), px(CARD_PAD), px(MORE)];
  const above = inside + px(TITLE) + px(TITLE_GAP);
  const across = Math.floor(room.width * ratio) - pad * 2;
  const down = Math.floor(room.height * ratio) - pad * 2;

  const arrange = (scale: number, limit: number, into: typeof fill) => {
    const pictures = windows.map((window) => {
      const { width, height } = pictureOf(window, scale);
      return { width: Math.max(1, px(width)), height: Math.max(1, px(height)) };
    });
    const widths = pictures.map((picture) => Math.max(picture.width, px(MIN_INNER)) + inside * 2);
    const rows = into(widths, gap, limit);
    const heights = rows.map((row) => above + Math.max(...row.map((i) => pictures[i]!.height)) + inside);
    /** How many of the rows there is room for. */
    const fitting = (most: number) => {
      let used = -gap;
      const over = heights.findIndex((height) => (used += gap + height) > most);
      return Math.min(MOST_ROWS, over < 0 ? rows.length : over);
    };
    return { pictures, widths, rows, heights, fitting };
  };

  const tries = [{ scale: 1, limit: Math.min(px(ROW), across) }, ...SMALLER.map((scale) => ({ scale, limit: across }))];
  const most = down - (hidden > 0 ? moreLine : 0);
  let chosen = tries.map(({ scale, limit }) => () => arrange(scale, limit, fillEvenly)).reduce<ReturnType<typeof arrange> | null>(
    (found, next) => {
      if (found) return found;
      const made = next();
      return made.fitting(most) >= made.rows.length ? made : null;
    },
    null,
  );
  let shown = chosen?.rows.length ?? 0;
  if (!chosen) {
    // Not even the smallest fit: the last ones are left out, and a line says how many. One row is shown whatever the room.
    chosen = arrange(SMALLER.at(-1)!, across, fill);
    shown = Math.max(1, chosen.fitting(down - moreLine));
  }

  const { pictures, widths, heights } = chosen;
  const rows = chosen.rows.slice(0, shown);
  const more = hidden + chosen.rows.slice(shown).reduce((sum, row) => sum + row.length, 0);
  const lengths = rows.map((row) => row.reduce((sum, i) => sum + widths[i]!, gap * (row.length - 1)));
  const longest = Math.max(0, ...lengths);

  const cards: PreviewCard[] = [];
  let y = pad;
  rows.forEach((row, r) => {
    const height = heights[r]!;
    let x = pad + Math.floor((longest - lengths[r]!) / 2);
    for (const i of row) {
      const [picture, width] = [pictures[i]!, widths[i]!];
      cards.push({
        window: windows[i]!,
        rect: { x: x / ratio, y: y / ratio, width: width / ratio, height: height / ratio },
        picture: {
          x: (x + Math.floor((width - picture.width) / 2)) / ratio,
          y: (y + above + Math.floor((height - above - inside - picture.height) / 2)) / ratio,
          width: picture.width / ratio,
          height: picture.height / ratio,
        },
      });
      x += width + gap;
    }
    y += height + gap;
  });
  const bottom = rows.length > 0 ? y - gap : y;
  return { width: (longest + pad * 2) / ratio, height: (bottom + (more > 0 ? moreLine : 0) + pad) / ratio, cards, more };
}
