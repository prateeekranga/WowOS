// What the cards of the page Control Hub in Settings draw: the hub in each of its four looks, as plain shapes, for a made-up laptop that has everything
// (a battery, a brightness to set, both radios, music playing), so that every part that is switched on shows and none is left out because of this computer.
// Pure, so that heights, places and the one scale of the four pictures can be tested without a screen; `art/HubPicture.svelte` only draws what is said here.
//
//   const drawings = drawingsOf(hub.modules, hub.switches, dark, hub.today === 'tab');   // one drawing for each look
//   const scale = scaleOf(Object.values(drawings));                                      // the same for all four
//
// Sizes are CSS pixels of the real hub. The widths, radii, paddings and gaps are `LOOKS`; the heights of the parts are those of the drawings that List,
// Board and Rings were made from (366, 244 and 429 high for the usual parts, and 522, 328 and 603 with all of them), and for Tiles what the real hub
// measures on the stage (406 and 560). Text is little bars, never words, and a symbol is a dot: at the size of a card nothing else could be read, and
// a picture with English in it would be one more thing to translate.

import { LOOKS, blocksOf, quickOf, type Block, type Quick } from './hub';
import type { HubLook, HubSwitch, SystemStatus } from './types';

/** What a shape is filled or stroked with: a token of the stylesheet, so that the picture follows the scheme, the kind of glass and the accent. */
export type Tone =
  | 'tile' // --tile: a part of the panel
  | 'well' // --well: a track, an off disc
  | 'fg' // --fg: text and what is full
  | 'dim' // --fg-dim: second lines
  | 'faint' // --fg-faint: an open ring, a slot
  | 'accent' // --accent: what is on
  | 'on' // --accent-fg: text and symbols on what is on
  | 'onDim' // the same, a little softer: the second line on what is on
  | 'soft' // the same, a veil: the cap of a key that is lit
  | 'panel' // --panel-solid: a hole, a line across a cap
  | 'rule' // --separator: a line between groups
  | 'edge' // an outline only: a button that has no fill
  | 'knob'; // the white of a knob

export type Shape =
  | { shape: 'rect'; x: number; y: number; w: number; h: number; r: number; tone: Tone }
  | { shape: 'disc'; x: number; y: number; r: number; tone: Tone }
  /** A ring that begins at the lower left and goes round as far as `sweep` says (0.75 is the open ring of Rings, 1 a closed one). `x`, `y` is its middle. */
  | { shape: 'arc'; x: number; y: number; r: number; width: number; sweep: number; tone: Tone };

export interface Drawing {
  look: HubLook;
  /** The size of the real panel. */
  width: number;
  height: number;
  radius: number;
  /** In the panel's own pixels, from its top left corner. */
  shapes: Shape[];
}

/** The box of a card is 100 by 70 units (10 to 7, as `Cards` makes it); the panel hangs under the strip of the menu bar, in the middle. */
export const PICTURE = {
  width: 100,
  height: 70,
  /** The strip of the menu bar. */
  bar: 6.4,
  /** Between the bar and the panel, and under the panel. */
  gap: 3,
  bottom: 3,
  /** Units of the box for one pixel of the real hub, at the most: Board, the widest, is then 91 of the 100. */
  most: 0.2,
} as const;

/** The height that the tallest drawing may have in the box. */
export const ROOM = PICTURE.height - PICTURE.bar - PICTURE.gap - PICTURE.bottom;

/**
 * The scale of all four drawings: the largest at which the tallest of them fits the box, and never more than `PICTURE.most`. One scale, so that Board stays wide
 * and Rings tall, and one picture can be held against the next.
 */
export function scaleOf(drawings: readonly Drawing[]): number {
  const tallest = Math.max(...drawings.map((one) => one.height));
  return Math.min(PICTURE.most, ROOM / tallest);
}

// What the made-up laptop says ----------------------------------------------------------------------------------------------------

/** How far each level and each reading is, 0 to 1. */
const AT = { display: 0.7, sound: 0.45, processor: 0.12, memory: 0.46 } as const;

/** The laptop of the pictures: it has a battery and a brightness to set, which is all `blocksOf` asks of it. */
const MADE_UP: Pick<SystemStatus, 'brightness' | 'battery'> = { brightness: AT.display, battery: { present: true, percent: 82, charging: false, saver: false } };

/** A toggle of the first kind: a radio or a quick switch with a state. Wi-Fi is on and Bluetooth off, so that both states are drawn. */
interface Item {
  id: string;
  kind: 'radio' | 'state';
  on: boolean;
}
/** A quick switch that does something once or opens a page of Windows Settings. */
interface Press {
  id: string;
  page: boolean;
}

/** About as wide as the word is in the hub, in pixels. A word that is not here is of the width of an average one. */
const WORD: Record<string, number> = {
  wifi: 28,
  bluetooth: 52,
  dark: 56,
  awake: 60,
  lock: 26,
  desktop: 72,
  nightLight: 64,
  quiet: 80,
  hotspot: 82,
  display: 42,
  sound: 34,
  processor: 54,
  memory: 42,
  battery: 42,
};
const wide = (id: string): number => WORD[id] ?? 50;
/** Names of two words, which may go on two lines when they do not fit; a single word never breaks. */
const SPACED = new Set(['dark', 'awake', 'desktop', 'nightLight', 'quiet', 'hotspot']);
/** The small word under a name: Home, Off, On. */
const detailOf = (item: Item): number => (item.kind === 'radio' ? (item.id === 'wifi' ? 28 : 16) : item.on ? 14 : 16);
/** The bars of a name in `room` pixels: one, or two that together are about as long as the word, the first a little longer. */
const lines = (id: string, room: number): number[] => {
  const width = wide(id);
  return width <= room || !SPACED.has(id) ? [width] : [Math.ceil(width / 2) + 3, Math.floor(width / 2) - 3];
};

/** What the toggles of one block are: the radios and quick switches with a state, in the person's order, and the ones that only press, after them. */
function togglesOf(block: Block, quick: readonly Quick[]): { items: Item[]; presses: Press[] } {
  const items: Item[] = [];
  for (const part of block.parts) {
    if (part === 'connections') items.push({ id: 'wifi', kind: 'radio', on: true }, { id: 'bluetooth', kind: 'radio', on: false });
    else for (const one of quick) if (one.kind === 'switch') items.push({ id: one.id, kind: 'state', on: one.on });
  }
  const presses = block.parts.includes('switches') ? quick.filter((one) => one.kind !== 'switch').map((one) => ({ id: one.id, page: one.kind === 'page' })) : [];
  return { items, presses };
}

// Drawing ---------------------------------------------------------------------------------------------------------------------------

class Pen {
  readonly shapes: Shape[] = [];

  rect(x: number, y: number, w: number, h: number, r: number, tone: Tone): void {
    this.shapes.push({ shape: 'rect', x, y, w, h, r: Math.min(r, w / 2, h / 2), tone });
  }

  disc(x: number, y: number, r: number, tone: Tone): void {
    this.shapes.push({ shape: 'disc', x, y, r, tone });
  }

  /** A ring from the lower left, `sweep` of the way round. Nothing at 0: a round cap on no length would be a dot. */
  arc(x: number, y: number, r: number, width: number, sweep: number, tone: Tone): void {
    if (sweep > 0) this.shapes.push({ shape: 'arc', x, y, r, width, sweep, tone });
  }

  /** A word: a bar as long as it would be, with its middle at `y`, from `x`. */
  word(x: number, y: number, w: number, tone: Tone = 'fg', h = 6): void {
    this.rect(x, y - h / 2, w, h, h / 2, tone);
  }

  /** A word with its middle at `cx`. */
  said(cx: number, y: number, w: number, tone: Tone = 'fg', h = 6): void {
    this.word(cx - w / 2, y, w, tone, h);
  }

  /** What stands for a symbol. */
  mark(x: number, y: number, tone: Tone = 'fg', r = 4.5): void {
    this.disc(x, y, r, tone);
  }

  /** A pill of a switch, 38 by 22, ending at `right`, with its white knob. */
  pill(right: number, cy: number, on: boolean): void {
    this.rect(right - 38, cy - 11, 38, 22, 11, on ? 'accent' : 'well');
    this.disc(right - 38 + (on ? 29 : 11), cy, 9, 'knob');
  }

  /** Marks for previous, pause and next, the last one at `right`. */
  transport(right: number, cy: number): void {
    this.mark(right - 60, cy, 'fg', 4);
    this.mark(right - 30, cy, 'fg', 5);
    this.mark(right, cy, 'fg', 4);
  }

  /** The line that the hub has when nothing is shown: a sentence and a button to the page in Settings. Returns its height. */
  empty(x: number, top: number, w: number): number {
    const h = 96;
    this.rect(x, top, w, h, 15, 'tile');
    this.word(x + 14, top + 26, 150, 'fg', 7);
    this.word(x + 14, top + 41, 96, 'dim', 6);
    this.rect(x + 14, top + 56, 118, 26, 13, 'well');
    this.word(x + 28, top + 69, 90, 'fg', 6);
    return h;
  }
}

/** A point of a ring, `at` (0 to 1) of the way round its 270 degrees from the lower left. */
function along(x: number, y: number, r: number, at: number): [number, number] {
  const angle = ((135 + 270 * at) * Math.PI) / 180;
  return [x + r * Math.cos(angle), y + r * Math.sin(angle)];
}

/** Parts one under the other with a gap between them. */
class Column {
  y: number;
  constructor(
    start: number,
    readonly gap: number,
  ) {
    this.y = start;
  }

  /** `draw` gets the top of the part and says how high it is. */
  put(draw: (top: number) => number): void {
    this.y += draw(this.y) + this.gap;
  }

  /** The lower edge of the panel: the end of the last part, `room` below it. */
  bottom(room: number): number {
    return this.y - this.gap + room;
  }
}

/** The two levels of a block of levels, as many as it has. */
const levelsOf = (block: Block): ('display' | 'sound')[] => block.parts.filter((part): part is 'display' | 'sound' => part === 'display' || part === 'sound');

// Tiles ----------------------------------------------------------------------------------------------------------------------------

/** The grid of toggles, two to a row, as Tiles.svelte draws it: with an odd number the first has a row to itself. */
function tileGrid(pen: Pen, x: number, top: number, cw: number, items: readonly Item[]): number {
  const gap = LOOKS.tiles.gap;
  const h = 52.5;
  const w = (cw - gap) / 2;
  const odd = items.length % 2 === 1;
  items.forEach((item, i) => {
    const alone = odd && i === 0;
    const slot = odd ? i - 1 : i;
    const row = alone ? 0 : (odd ? 1 : 0) + Math.floor(slot / 2);
    const tx = alone ? x : x + (slot % 2) * (w + gap);
    const ty = top + row * (h + gap);
    pen.rect(tx, ty, alone ? cw : w, h, 15, 'tile');
    pen.disc(tx + 27, ty + h / 2, 15, item.on ? 'accent' : 'well');
    pen.mark(tx + 27, ty + h / 2, item.on ? 'on' : 'fg', 4.5);
    pen.word(tx + 57, ty + 21, wide(item.id));
    pen.word(tx + 57, ty + 34, detailOf(item), 'dim', 5);
  });
  const rows = Math.ceil(items.length / 2);
  return rows * h + (rows - 1) * gap;
}

/** The buttons that only do something or open a page, together in one tile as round buttons with their names, five at most to a row. */
function shortcuts(pen: Pen, x: number, top: number, cw: number, presses: readonly Press[]): number {
  const h = 86.4;
  pen.rect(x, top, cw, h, 15, 'tile');
  const column = (cw - 8) / presses.length;
  presses.forEach((one, i) => {
    const cx = x + 4 + (i + 0.5) * column;
    pen.disc(cx, top + 28, 17, 'well');
    pen.mark(cx, top + 28, 'fg', 5);
    if (one.page) {
      pen.disc(cx + 12, top + 16, 7, 'fg');
      pen.mark(cx + 12, top + 16, 'panel', 2.2);
    }
    lines(one.id, column - 6).forEach((w, line) => pen.said(cx, top + 59 + line * 12, w, 'fg', 5));
  });
  return h;
}

/** A level as Tiles draws it: a bar that is full as far as the level, with a symbol at its start. */
function bar(pen: Pen, x: number, cy: number, w: number, at: number): void {
  pen.rect(x, cy - 11, w, 22, 11, 'well');
  pen.rect(x, cy - 11, 22 + (w - 22) * at, 22, 11, 'fg');
  pen.mark(x + 11, cy, 'panel', 4);
}

function tilesDrawing(blocks: readonly Block[], quick: readonly Quick[]): Drawing {
  const { width, radius, padding, gap } = LOOKS.tiles;
  const cw = width - 2 * padding;
  const pen = new Pen();
  const column = new Column(padding, gap);
  /** A part that is one tile of its own height; `inside` draws what is on it. */
  const tile = (h: number, inside: (top: number) => void): void =>
    column.put((top) => {
      pen.rect(padding, top, cw, h, 15, 'tile');
      inside(top);
      return h;
    });

  if (blocks.length === 0) column.put((top) => pen.empty(padding, top, cw));
  for (const block of blocks) {
    if (block.kind === 'toggles') {
      const { items, presses } = togglesOf(block, quick);
      if (items.length > 0) column.put((top) => tileGrid(pen, padding, top, cw, items));
      if (presses.length > 0) column.put((top) => shortcuts(pen, padding, top, cw, presses));
    } else if (block.kind === 'levels') {
      for (const id of levelsOf(block)) {
        if (id === 'display') {
          tile(67, (top) => {
            pen.word(padding + 12, top + 17.5, wide('display'));
            bar(pen, padding + 12, top + 44, cw - 24, AT.display);
          });
        } else {
          tile(70, (top) => {
            pen.word(padding + 12, top + 19, wide('sound'));
            pen.word(padding + cw - 12 - 52, top + 19, 44, 'dim', 5);
            pen.mark(padding + cw - 14, top + 19, 'dim', 2);
            bar(pen, padding + 12, top + 47, cw - 24 - 28 - 8, AT.sound);
            pen.disc(padding + cw - 12 - 14, top + 47, 14, 'well');
            pen.mark(padding + cw - 12 - 14, top + 47, 'fg', 4);
          });
        }
      }
    } else if (block.kind === 'playing') {
      tile(54, (top) => {
        pen.word(padding + 12, top + 21, 74);
        pen.word(padding + 12, top + 35, 104, 'dim', 5);
        pen.transport(padding + cw - 23, top + 27);
      });
    } else {
      for (const part of block.parts) {
        if (part === 'readings') {
          tile(47.6, (top) => {
            const w = (cw - 24 - 16) / 2;
            (['processor', 'memory'] as const).forEach((id, i) => {
              const left = padding + 12 + i * (w + 16);
              pen.word(left, top + 18, wide(id));
              pen.said(left + w - 11, top + 18, 22, 'dim', 5);
              pen.rect(left, top + 28, w, 4, 2, 'well');
              pen.rect(left, top + 28, w * AT[id], 4, 2, 'fg');
            });
          });
        } else {
          tile(36, (top) => {
            pen.rect(padding + 12, top + 13, 22, 10, 3, 'fg');
            pen.word(padding + 44, top + 18, wide('battery'));
            pen.word(padding + 92, top + 18, 58, 'dim', 5);
            pen.word(padding + cw - 12 - 26, top + 18, 26);
          });
        }
      }
    }
  }
  return { look: 'tiles', width, height: column.bottom(padding), radius, shapes: pen.shapes };
}

// List -----------------------------------------------------------------------------------------------------------------------------

function listDrawing(blocks: readonly Block[], quick: readonly Quick[]): Drawing {
  const { width, radius, padding } = LOOKS.list;
  const cw = width - 2 * padding;
  const ROW = 34;
  /** Where a symbol's box begins, where words begin, and where a switch ends: every row is on this grid. */
  const left = padding + 6;
  const words = left + 36;
  const right = padding + cw - 6;
  const pen = new Pen();

  /** The groups of rows; between two of them a hairline begins where the words begin. */
  const groups: ((top: number) => number)[] = [];

  /** A level: its name on a line above, then the symbol, a thin line with its knob, and the figure. */
  const level = (top: number, id: 'display' | 'sound'): number => {
    pen.word(words, top + 16, wide(id));
    if (id === 'sound') {
      pen.word(words + 92, top + 16, 52, 'dim', 5);
      pen.mark(right + 2, top + 16, 'dim', 2.5);
    }
    const cy = top + 39;
    const end = right - 44;
    pen.mark(left + 15, cy, 'fg', 5);
    pen.rect(words, cy - 2, end - words, 4, 2, 'well');
    pen.rect(words, cy - 2, 7 + (end - words - 14) * AT[id], 4, 2, 'fg');
    pen.disc(words + 7 + (end - words - 14) * AT[id], cy, 7, 'knob');
    pen.said(right - 12, cy, 24);
    return 58;
  };

  for (const block of blocks) {
    if (block.kind === 'toggles') {
      const { items, presses } = togglesOf(block, quick);
      if (items.length > 0) {
        groups.push((top) => {
          items.forEach((item, i) => {
            const cy = top + i * ROW + ROW / 2;
            pen.mark(left + 15, cy, item.on ? 'fg' : 'dim', 5);
            pen.word(words, cy, wide(item.id));
            pen.word(words + 92, cy, detailOf(item), 'dim', 5);
            pen.pill(right, cy, item.on);
          });
          return items.length * ROW;
        });
      }
      if (presses.length > 0) {
        groups.push((top) => {
          presses.forEach((one, i) => {
            const x = left + (i % 2) * 132;
            const cy = top + Math.floor(i / 2) * ROW + ROW / 2;
            pen.mark(x + 15, cy, 'fg', 5);
            pen.word(x + 36, cy, wide(one.id));
            if (one.page) pen.mark(x + (i % 2 === 0 ? 120 : 138), cy, 'dim', 2.5);
          });
          return Math.ceil(presses.length / 2) * ROW;
        });
      }
    } else if (block.kind === 'levels') {
      groups.push((top) => levelsOf(block).reduce((used, id) => used + level(top + used, id), 0));
    } else if (block.kind === 'playing') {
      groups.push((top) => {
        pen.mark(left + 15, top + 22, 'fg', 5);
        pen.word(words, top + 16, 76);
        pen.word(words, top + 30, 108, 'dim', 5);
        pen.transport(right - 6, top + 22);
        return 44;
      });
    } else {
      for (const part of block.parts) {
        if (part === 'readings') {
          groups.push((top) => {
            (['processor', 'memory'] as const).forEach((id, i) => {
              const at = top + i * 36;
              pen.mark(left + 15, at + 15, 'fg', 5);
              pen.word(words, at + 15, wide(id));
              pen.said(right - 12, at + 15, 22);
              pen.rect(words, at + 27, right - words, 2, 1, 'well');
              pen.rect(words, at + 27, (right - words) * AT[id], 2, 1, 'fg');
            });
            return 72;
          });
        } else {
          groups.push((top) => {
            pen.rect(left + 6, top + 12.5, 18, 9, 3, 'fg');
            pen.word(words, top + ROW / 2, wide('battery'));
            pen.word(words + 92, top + ROW / 2, 58, 'dim', 5);
            pen.said(right - 12, top + ROW / 2, 24);
            return ROW;
          });
        }
      }
    }
  }

  let y = padding;
  if (blocks.length === 0) y += pen.empty(padding, y, cw);
  groups.forEach((draw, i) => {
    if (i > 0) {
      pen.rect(words, y, right - words, 1, 0.5, 'rule');
      y += 4;
    }
    y += draw(y);
    if (i < groups.length - 1) y += 4;
  });
  return { look: 'list', width, height: y + padding, radius, shapes: pen.shapes };
}

// Board ----------------------------------------------------------------------------------------------------------------------------

function boardDrawing(blocks: readonly Block[], quick: readonly Quick[]): Drawing {
  const { width, radius, padding, gap } = LOOKS.board;
  const cw = width - 2 * padding;
  const pen = new Pen();

  // Board keeps its own order: the keys stand at the left and the faders at the right, then Now playing beside the battery, then the readings.
  const items: Item[] = [];
  const presses: Press[] = [];
  const faders: ('display' | 'sound')[] = [];
  let playing = false;
  let readings = false;
  let battery = false;
  for (const block of blocks) {
    if (block.kind === 'toggles') {
      const found = togglesOf(block, quick);
      items.push(...found.items);
      presses.push(...found.presses);
    } else if (block.kind === 'levels') faders.push(...levelsOf(block));
    else if (block.kind === 'playing') playing = true;
    else {
      readings ||= block.parts.includes('readings');
      battery ||= block.parts.includes('battery');
    }
  }

  const column = new Column(padding, gap);
  const FADER = 50;
  const SIDE = 30;
  const fadersWidth = faders.reduce((sum, id, i) => sum + (i > 0 ? 12 : 0) + FADER + (id === 'sound' ? SIDE : 0), 0);
  const hasKeys = items.length + presses.length > 0;
  const keysWidth = faders.length > 0 && hasKeys ? cw - fadersWidth - 12 : cw;
  const col = (keysWidth - 3 * gap) / 4;

  // Keys: the radios and switches two to a row (the first row 52 high, the others 64), then the buttons four to a row, 58 high.
  const itemRows = Math.ceil(items.length / 2);
  const padRows = Math.ceil(presses.length / 4);
  const rows = [...Array.from({ length: itemRows }, (_, i) => (i === 0 ? 52 : 64)), ...Array.from({ length: padRows }, () => 58)];
  const natural = rows.reduce((sum, h) => sum + h, 0) + Math.max(rows.length - 1, 0) * gap;
  /** The faders have to stay tall, so the keys stand as high as they are; the second row of keys takes up what is left. */
  const top = Math.max(natural, faders.length > 0 ? 160 : 0);
  if (itemRows > 1) rows[1]! += top - natural;
  const rowTops = rows.map((_, i) => rows.slice(0, i).reduce((sum, h) => sum + h + gap, 0));

  const key = (x: number, y: number, w: number, h: number, item: Item): void => {
    const lit = item.on;
    pen.rect(x, y, w, h, 8, lit ? 'accent' : 'tile');
    pen.rect(x + (item.kind === 'radio' ? 12 : 10), y, 16, 3, 1.5, lit ? 'on' : 'faint');
    if (item.kind === 'radio') {
      pen.rect(x + 4, y + 4, 40, h - 8, 4, lit ? 'soft' : 'well');
      pen.mark(x + 24, y + h / 2 + 1, lit ? 'on' : 'fg', 6.5);
      pen.word(x + 52, y + 20, wide(item.id), lit ? 'on' : 'fg');
      pen.word(x + 52, y + 34, detailOf(item), lit ? 'onDim' : 'dim', 5);
    } else {
      pen.mark(x + 18, y + 21, lit ? 'on' : 'fg', 6);
      pen.said(x + w - 10 - detailOf(item) / 2, y + 21, detailOf(item), lit ? 'onDim' : 'dim', 5);
      pen.word(x + 10, y + h - 14, wide(item.id), lit ? 'on' : 'fg');
    }
  };

  if (rows.length > 0 || faders.length > 0) {
    column.put((at) => {
      const keyW = 2 * col + gap;
      items.forEach((item, i) => key(padding + (i % 2) * (keyW + gap), at + rowTops[Math.floor(i / 2)]!, keyW, rows[Math.floor(i / 2)]!, item));
      presses.forEach((one, i) => {
        const r = itemRows + Math.floor(i / 4);
        const px = padding + (i % 4) * (col + gap);
        const py = at + rowTops[r]!;
        pen.rect(px, py, col, 58, 8, 'edge');
        pen.mark(px + 15, py + 17, 'fg', 6);
        if (one.page) pen.mark(px + col - 9, py + 11, 'dim', 2.5);
        lines(one.id, col - 14).forEach((w, line, all) => pen.word(px + 7, py + 58 - 9 - (all.length - 1 - line) * 11, w, 'fg', 5));
      });

      // The faders: a number above a well with a capped slot, then the symbol and the name.
      let fx = padding + (hasKeys ? keysWidth + 12 : 0);
      const well = top - 82;
      for (const id of faders) {
        const wellTop = at + 24;
        const bottom = wellTop + well;
        const travel = well - 6 - 22;
        const middle = bottom - 3 - 11 - travel * AT[id];
        pen.said(fx + 25, at + 9, 30, 'fg', 7);
        pen.rect(fx, wellTop, FADER, well, 8, 'well');
        pen.rect(fx + 23, wellTop + 14, 4, travel, 2, 'faint');
        pen.rect(fx + 23, middle, 4, bottom - 14 - middle, 2, 'fg');
        pen.rect(fx + 6, middle - 11, 38, 22, 5, 'fg');
        pen.rect(fx + 12, middle - 1, 26, 2, 1, 'panel');
        pen.mark(fx + 25, bottom + 14, 'dim', 5);
        pen.said(fx + 25, bottom + 32, wide(id));
        if (id === 'sound') {
          pen.said(fx + 25, bottom + 45, 40, 'dim', 5);
          pen.rect(fx + FADER + 4, wellTop, 26, 26, 6, 'well');
          pen.mark(fx + FADER + 17, wellTop + 13, 'fg', 4);
          pen.rect(fx + FADER + 4, bottom - 26, 26, 26, 6, 'well');
          pen.mark(fx + FADER + 17, bottom - 13, 'fg', 3);
        }
        fx += FADER + (id === 'sound' ? SIDE : 0) + 12;
      }
      return top;
    });
  }

  if (playing || battery) {
    column.put((at) => {
      const BATTERY = 104;
      const beside = playing && battery;
      const playW = beside ? cw - gap - BATTERY : cw;
      if (playing) {
        pen.rect(padding, at, playW, 52, 8, 'tile');
        pen.word(padding + 12, at + 19, 74);
        pen.word(padding + 12, at + 33, 108, 'dim', 5);
        pen.rect(padding + playW - 6 - 38 - 32, at + 7, 38, 38, 6, 'well');
        pen.transport(padding + playW - 22, at + 26);
      }
      if (battery) {
        const bx = beside ? padding + playW + gap : padding;
        pen.rect(bx, at, beside ? BATTERY : cw, 52, 8, 'tile');
        pen.rect(bx + 12, at + 21, 22, 10, 3, 'fg');
        pen.word(bx + 43, at + 20, 30);
        pen.word(bx + 43, at + 34, 46, 'dim', 5);
      }
      return 52;
    });
  }
  if (readings) {
    column.put((at) => {
      pen.rect(padding, at, cw, 46, 8, 'tile');
      (['processor', 'memory'] as const).forEach((id, i) => {
        const x = padding + (i * cw) / 2 + 12;
        pen.rect(x, at + 8, 6, 30, 3, 'well');
        pen.rect(x, at + 8 + 30 * (1 - AT[id]), 6, 30 * AT[id], 3, 'fg');
        pen.word(x + 16, at + 23, wide(id));
        pen.said(x + cw / 2 - 48, at + 23, 24, 'fg', 7);
      });
      pen.rect(padding + cw / 2, at + 8, 1, 30, 0.5, 'rule');
      return 46;
    });
  }
  if (blocks.length === 0) column.put((at) => pen.empty(padding, at, cw));
  return { look: 'board', width, height: column.bottom(padding), radius, shapes: pen.shapes };
}

// Rings ----------------------------------------------------------------------------------------------------------------------------

/** A ring of the look: its track, and as much of it as is full, from the lower left. */
function ring(pen: Pen, x: number, y: number, r: number, width: number, at: number): void {
  pen.arc(x, y, r, width, 0.75, 'well');
  pen.arc(x, y, r, width, 0.75 * at, 'fg');
}

function ringsDrawing(blocks: readonly Block[], quick: readonly Quick[]): Drawing {
  const { width, radius, padding, gap } = LOOKS.rings;
  const cw = width - 2 * padding;
  const pen = new Pen();
  const column = new Column(padding, gap);
  const COLUMN = cw / 4;
  const ORB = 88;
  /** Round buttons stand four to a row, 88 high each, with a gap between the rows. Five that do one thing each stand in one row. */
  const rowsOf = (count: number): number => Math.ceil(count / 4);
  const gridHeight = (count: number): number => rowsOf(count) * ORB + (rowsOf(count) - 1) * gap;

  /** A round button with the ring around it (closed and full when it is on, open and faint when off) and its name in one or two lines under it. */
  const orb = (cx: number, top: number, item: { id: string; on: boolean; ring: boolean; second?: number; badge?: boolean }, room = COLUMN - 24): void => {
    const { id, on } = item;
    if (item.ring) pen.arc(cx, top + 27, 26, 2, on ? 1 : 0.75, on ? 'fg' : 'faint');
    pen.disc(cx, top + 27, 22, on ? 'accent' : 'well');
    pen.mark(cx, top + 27, on ? 'on' : 'fg', 6.5);
    if (item.badge) {
      pen.disc(cx + 15, top + 12, 8.5, 'fg');
      pen.mark(cx + 15, top + 12, 'panel', 2.4);
    }
    lines(id, room).forEach((w, line) => pen.said(cx, top + 66 + line * 12, w));
    if (item.second !== undefined) pen.said(cx, top + 79, item.second, 'dim', 5);
  };

  if (blocks.length === 0) column.put((top) => pen.empty(padding, top, cw));
  for (const block of blocks) {
    if (block.kind === 'toggles') {
      const { items, presses } = togglesOf(block, quick);
      if (items.length > 0) {
        column.put((top) => {
          items.forEach((item, i) => {
            // A radio says what it is connected to; a quick switch only its name.
            const second = item.kind === 'radio' ? detailOf(item) : undefined;
            orb(padding + (i % 4) * COLUMN + COLUMN / 2, top + Math.floor(i / 4) * (ORB + gap), { id: item.id, on: item.on, ring: true, second });
          });
          return gridHeight(items.length);
        });
      }
      if (presses.length > 0) {
        column.put((top) => {
          // A hairline above, then the buttons: they have no ring, and the ones that open a page carry an arrow on the disc.
          pen.rect(padding, top - 4, cw, 1, 0.5, 'rule');
          const across = cw / Math.max(4, presses.length);
          const left = padding + (cw - presses.length * across) / 2;
          presses.forEach((one, i) => orb(left + (i + 0.5) * across, top + 12, { id: one.id, on: false, ring: false, badge: one.page }, across - 10));
          return 12 + ORB;
        });
      }
    } else if (block.kind === 'levels') {
      column.put((top) => {
        const dials = levelsOf(block);
        dials.forEach((id, i) => {
          const cx = dials.length === 1 ? padding + cw / 2 : padding + (i + 0.5) * (cw / 2);
          const cy = top + 62;
          ring(pen, cx, cy, 53, 10, AT[id]);
          const [kx, ky] = along(cx, cy, 53, AT[id]);
          pen.disc(kx, ky, 8.5, 'fg');
          pen.disc(kx, ky, 3, 'panel');
          pen.said(cx, top + 58, 44, 'fg', 14);
          pen.disc(cx, top + 95, 15, id === 'sound' ? 'well' : 'faint');
          pen.mark(cx, top + 95, id === 'sound' ? 'fg' : 'panel', 4.5);
          pen.said(cx, top + 126, wide(id));
          pen.said(cx, top + 144, id === 'sound' ? 52 : 46, 'dim', 5);
        });
        return 152;
      });
    } else if (block.kind === 'playing') {
      column.put((top) => {
        pen.rect(padding, top, cw, 56, 28, 'tile');
        pen.word(padding + 20, top + 21, 76);
        pen.word(padding + 20, top + 35, 106, 'dim', 5);
        const end = padding + cw - 8;
        pen.mark(end - 64, top + 28, 'fg', 4);
        pen.arc(end - 36, top + 28, 19, 2, 1, 'fg');
        pen.disc(end - 36, top + 28, 15, 'accent');
        pen.mark(end - 36, top + 28, 'on', 4.5);
        pen.mark(end - 8, top + 28, 'fg', 4);
        return 56;
      });
    } else {
      // Readings and the battery share one card: a section of 40 each, with a hairline and 12 either side between two.
      const sections = block.parts.length;
      column.put((top) => {
        const h = 24 + 40 * sections + 24 * (sections - 1);
        const x = padding + 16;
        const inner = cw - 32;
        pen.rect(padding, top, cw, h, 14, 'tile');
        block.parts.forEach((part, i) => {
          const y = top + 12 + i * 64;
          if (i > 0) pen.rect(x, y - 12, inner, 1, 0.5, 'rule');
          if (part === 'readings') {
            (['processor', 'memory'] as const).forEach((id, n) => {
              const gx = x + n * (inner / 2 + 8);
              ring(pen, gx + 20, y + 20, 17, 4.5, AT[id]);
              pen.mark(gx + 20, y + 20, 'dim', 4);
              pen.word(gx + 50, y + 12, wide(id));
              pen.word(gx + 50, y + 28, 30, 'fg', 9);
            });
          } else {
            ring(pen, x + 20, y + 20, 17, 4.5, 0.82);
            pen.mark(x + 20, y + 20, 'dim', 4);
            pen.word(x + 50, y + 14, wide('battery'));
            pen.word(x + 50, y + 28, 58, 'dim', 5);
            pen.said(x + inner - 14, y + 20, 28, 'fg', 8);
          }
        });
        return h;
      });
    }
  }
  return { look: 'rings', width, height: column.bottom(padding), radius, shapes: pen.shapes };
}

// All four --------------------------------------------------------------------------------------------------------------------------

/**
 * A drawing with the two tabs above its parts, as `surfaces/panel/Tabs.svelte` draws them: the outline round both, the mark under Controls, which is
 * the tab that shows, the two words, and the gear beside them. What was drawn goes down by as much as they need.
 */
function withTabs(drawing: Drawing): Drawing {
  const { padding } = LOOKS[drawing.look];
  const HIGH = 30;
  const corner = drawing.look === 'list' || drawing.look === 'board' ? 8 : 15;
  const wide = drawing.width - 2 * padding - HIGH - 6;
  const half = (wide - 4) / 2;
  const middle = padding + HIGH / 2;
  const pen = new Pen();
  pen.rect(padding, padding, wide, HIGH, corner, 'edge');
  pen.rect(padding + 2, padding + 2, half, HIGH - 4, corner - 2, 'tile');
  pen.said(padding + 2 + half / 2, middle, 50);
  pen.said(padding + 2 + half * 1.5, middle, 36, 'dim');
  pen.mark(drawing.width - padding - HIGH / 2, middle, 'dim', 5.5);
  const down = padding + HIGH;
  return { ...drawing, height: drawing.height + down, shapes: [...pen.shapes, ...drawing.shapes.map((one) => ({ ...one, y: one.y + down }))] };
}

/**
 * The four drawings of the hub for what the person has switched on. `modules` and `switches` are the settings; the laptop is the made-up one, so
 * nothing is left out for a missing battery. `dark` is whether Dark Mode shows as on, and `tabs` whether the day is a tab in the hub (`hub.today`).
 */
export function drawingsOf(modules: readonly string[], switches: readonly string[], dark: boolean, tabs = false): Record<HubLook, Drawing> {
  const quick = quickOf(switches, { dark, awake: true });
  const blocks = blocksOf(modules, MADE_UP, switches as readonly HubSwitch[]);
  const made = (drawing: Drawing): Drawing => (tabs ? withTabs(drawing) : drawing);
  return {
    tiles: made(tilesDrawing(blocks, quick)),
    list: made(listDrawing(blocks, quick)),
    board: made(boardDrawing(blocks, quick)),
    rings: made(ringsDrawing(blocks, quick)),
  };
}
