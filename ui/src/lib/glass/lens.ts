// The filter that bends the picture along the edge of a piece of liquid glass, as an SVG filter: a map says for each pixel how far inwards the
// picture is taken from there (`feImage`), and three `feDisplacementMap`, a little different in strength, give the colour fringe. The sums are in
// `optics.ts`; this file puts them on the page and keeps the lenses.
//
// ONE lens for every size. The map is made of nine parts: the four corners are drawn once for a radius and a kind of edge, each of the four sides
// between them is one line of it that is stretched, and the middle is flat. So `size(width, height)` only sets attributes of the filter, which
// is cheap enough for every frame of the dock's magnification, for a dock that stands upright and for a panel that grows. A side that is shorter than
// two corners is drawn whole, for its length.
//
// A lens costs a filter in the page, so lenses are kept for the next surface of the same kind (a menu is opened a hundred times a day) in a pool
// that is small, and that empties itself when nothing has asked for a lens for a while: none stays behind when a surface goes.

import { NEUTRAL, OPTICS, capOf, clampRadius, mapPixels, partsOf, type Cell } from './optics';
import { page, type Node } from './page';
import { rimOf, scaleOf } from './rim';

/** The kinds of edge that the drawing has: how far in it reaches (`bevel`), how far the picture is moved at the rim (`shift`), the colour fringe, a blur. */
export type EdgeName = 'bar' | 'pill' | 'shelf' | 'menu' | 'panel' | 'drop';
export interface Edge {
  bevel: number;
  shift: number;
  /** How much further blue is bent than red, as a share. 0 is no fringe at all, and then the filter has one displacement instead of three. */
  fringe: number;
  /** A blur (standard deviation, pixels) that takes the stair steps out of a very small lens. 0 for none. */
  soften: number;
}
export const EDGES: Readonly<Record<EdgeName, Edge>> = {
  panel: { bevel: 26, shift: 46, fringe: 0.05, soften: 0 },
  bar: { bevel: 9, shift: 10, fringe: 0.05, soften: 0 },
  // One of the two pieces of a rounded menu bar: a pill that is about 22 pixels high, so its edge reaches less far in than the bar's lower edge does.
  pill: { bevel: 8, shift: 8, fringe: 0.05, soften: 0 },
  shelf: { bevel: 22, shift: 34, fringe: 0.05, soften: 0 },
  menu: { bevel: 20, shift: 34, fringe: 0.05, soften: 0 },
  drop: { bevel: 11, shift: 9, fringe: 0.06, soften: 0.45 },
};

/** A lens: a kind of edge and the radius of the corners it is made for. */
export interface LensSpec extends Edge {
  r: number;
}
/** The lens for a kind of edge and corners of radius `r` (see `clampRadius` for the largest it is made for). */
export const specOf = (name: EdgeName, r: number): LensSpec => ({ r: clampRadius(r), ...EDGES[name] });
const keyOf = (s: LensSpec) => [s.r, s.bevel, s.shift, s.fringe, s.soften].join('|');

// ---- the pictures ----------------------------------------------------------------------------------------------------

/** The pictures that the nine parts are cut from. They depend on the corners and the bevel only, so every lens of a kind shares them. */
const pictures = new Map<string, string>();
const MOST_PICTURES = 160;

function remember(key: string, url: string): string {
  pictures.set(key, url);
  // The oldest go first. A page has a few kinds of edge, and a dock or a panel one size of each: this is not reached in use.
  if (pictures.size > MOST_PICTURES) pictures.delete(pictures.keys().next().value as string);
  return url;
}

/** The picture of one cell of a tile, from the cache or made now. The tile itself is made only when a cell of it is missing. */
function cellPicture(spec: LensSpec, tile: { width: number; height: number }, cell: Cell, pixels: () => Uint8ClampedArray): string {
  const key = [spec.r, spec.bevel, tile.width, tile.height, cell.sx, cell.sy, cell.sw, cell.sh].join('|');
  const hit = pictures.get(key);
  if (hit !== undefined) return hit;
  const from = pixels();
  const crop = new Uint8ClampedArray(cell.sw * cell.sh * 4);
  for (let y = 0; y < cell.sh; y++) {
    const start = ((cell.sy + y) * tile.width + cell.sx) * 4;
    crop.set(from.subarray(start, start + cell.sw * 4), y * cell.sw * 4);
  }
  return remember(key, page().picture(crop, cell.sw, cell.sh));
}

/**
 * What a cell that is not there shows. Every `feImage` of a filter must have a picture, or the page draws the whole filter as nothing at all (the
 * glass then shows the picture unbent), so a part that is not used shows one transparent pixel.
 */
let blank: string | null = null;
const blankPicture = () => (blank ??= page().picture(new Uint8ClampedArray(4), 1, 1));

/**
 * Makes the first picture of the page now. The first canvas of a page costs more than any picture after it (130 ms in a cold headless Chrome, where a
 * whole panel is 30), and it should not be the first panel that waits for it: `Liquid` has this done when the page is idle.
 */
export const warm = (): void => void blankPicture();

/** The kinds of lens that `prewarm` has made, so that a page asks for each once. */
const warmed = new Set<string>();

/**
 * Makes the pictures of lenses that a page is going to need while it is idle, so that the first surface of each kind finds them made: a panel that is
 * opened for the first time otherwise makes the tile of its map and a dozen pictures first (50 ms and more in a cold headless Chrome, and the first
 * opening is the one that must not be late). One kind in each idle moment. Each is made at a size that is longer than two corners, which is the shape
 * that every surface of the kind has but the smallest; the lens itself goes back to the pool, and the pictures stay. A kind is made once. A sheet that
 * has light on its rim (everything but the bar and the drop) has that picture made too, for both schemes, at the scale of the display.
 */
export function prewarm(wanted: readonly (readonly [EdgeName, number])[]): void {
  const todo = wanted.map(([name, r]) => ({ name, spec: specOf(name, r) })).filter(({ spec }) => !warmed.has(keyOf(spec)));
  for (const { spec } of todo) warmed.add(keyOf(spec));
  const later = (work: () => void) => (typeof requestIdleCallback === 'function' ? void requestIdleCallback(work, { timeout: 4000 }) : void setTimeout(work, 100));
  const next = () => {
    const one = todo.shift();
    if (!one) return;
    const { name, spec } = one;
    const lensed = pool.take(spec);
    lensed.size(8 * capOf(spec.r, spec.bevel), 8 * capOf(spec.r, spec.bevel));
    // The light on the rim of a sheet (the drop and the bar have none) is a picture of its own, for each scheme.
    if (name !== 'drop' && name !== 'bar') {
      const scale = scaleOf(typeof devicePixelRatio === 'number' ? devicePixelRatio : 1);
      for (const scheme of ['dark', 'light'] as const) rimOf(spec.r, spec.bevel, scheme, scale);
    }
    void lensed.ready.then(() => {
      lensed.release();
      later(next);
    });
  };
  later(next);
}

/** How many pictures are kept (for tests). */
export const picturesKept = () => pictures.size;
/** For tests: forget every picture. */
export function forgetPictures(): void {
  pictures.clear();
  warmed.clear();
  blank = null;
}

// ---- one lens --------------------------------------------------------------------------------------------------------

/** The most cells a map is cut in: four corners and four sides. */
const SLOTS = 8;
let count = 0;

/** The matrix that keeps one channel (0 red, 1 green, 2 blue) and drops the others. */
const only = (channel: number) =>
  [0, 1, 2].map((row) => (row === channel ? [0, 1, 2].map((c) => (c === channel ? 1 : 0)).join(' ') + ' 0 0' : '0 0 0 0 0')).join(' ') + ' 0 0 0 1 0';

export class Lens {
  /** The id to write in `filter: url(#id)`. */
  readonly id: string;
  readonly spec: LensSpec;
  private readonly filter: Node;
  private readonly images: Node[] = [];
  private readonly bends: [Node, number][] = [];
  private readonly boxes: number[][] = [];
  private readonly hrefs: string[] = [];
  private shape = '';
  private width = 0;
  private height = 0;
  private level = 1;
  private waiting: Promise<void> = Promise.resolve();
  /** Whether it is out in the pool, ready to be taken again. */
  idle = false;
  /** When it went into the pool. */
  idleSince = 0;

  constructor(spec: LensSpec) {
    this.spec = spec;
    this.id = `wowos-lens-${++count}`;
    const make = page().make;
    for (let i = 0; i < SLOTS; i++) {
      this.images.push(make('feImage', { href: blankPicture(), x: 0, y: 0, width: 0, height: 0, preserveAspectRatio: 'none', result: `part${i}` }));
      this.boxes.push([0, 0, 0, 0]);
      this.hrefs.push(blankPicture());
    }
    // The flat middle is a flood of the middle of the scale, under the parts.
    const flat = make('feFlood', { 'flood-color': `rgb(${NEUTRAL} ${NEUTRAL} ${NEUTRAL})`, 'flood-opacity': 1, result: 'flat' });
    const nodes = this.images.map((_, i) => make('feMergeNode', { in: `part${i}` }));
    const map = make('feMerge', { result: 'map' }, make('feMergeNode', { in: 'flat' }), ...nodes);
    const kids: Node[] = [...this.images, flat, map];
    const { fringe, soften } = spec;
    const parts = fringe > 0 ? [1 - fringe, 1, 1 + fringe] : [1];
    parts.forEach((part, i) => {
      const bend = make('feDisplacementMap', { in: 'SourceGraphic', in2: 'map', scale: 0, xChannelSelector: 'R', yChannelSelector: 'G', result: `bend${i}` });
      this.bends.push([bend, part]);
      kids.push(bend);
      if (fringe > 0) kids.push(make('feColorMatrix', { in: `bend${i}`, type: 'matrix', values: only(i), result: `channel${i}` }));
    });
    // The three channels, each bent a little differently, are put together again.
    if (fringe > 0) {
      kids.push(make('feBlend', { in: 'channel0', in2: 'channel1', mode: 'screen', result: 'both' }));
      kids.push(make('feBlend', { in: 'both', in2: 'channel2', mode: 'screen' }));
    }
    if (soften > 0) kids.push(make('feGaussianBlur', { stdDeviation: soften }));
    this.filter = make(
      'filter',
      {
        id: this.id,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        filterUnits: 'userSpaceOnUse',
        primitiveUnits: 'userSpaceOnUse',
        'color-interpolation-filters': 'sRGB',
      },
      ...kids,
    );
    page().stock().append(this.filter);
    this.strength(1);
  }

  /**
   * The lens for a surface of this size, in CSS pixels. Only attributes are set (the pictures change only when a side becomes short enough to be drawn
   * whole, or long enough to be cut), so this is made for being called on every frame. A size of nothing is ignored.
   */
  size(width: number, height: number): void {
    if (!(width > 0 && height > 0) || (width === this.width && height === this.height)) return;
    this.width = width;
    this.height = height;
    const { r, bevel } = this.spec;
    const { width: tileWidth, height: tileHeight, cells } = partsOf(width, height, capOf(r, bevel));
    const shape = `${tileWidth}x${tileHeight}x${cells.length}`;
    if (shape !== this.shape) {
      this.shape = shape;
      let tile: Uint8ClampedArray | null = null;
      const pixels = () => (tile ??= mapPixels(tileWidth, tileHeight, r, bevel, OPTICS));
      const urls = cells.map((cell) => cellPicture(this.spec, { width: tileWidth, height: tileHeight }, cell, pixels));
      this.images.forEach((image, i) => {
        // A cell that is not there is a part of no size.
        const href = urls[i] ?? blankPicture();
        if (this.hrefs[i] !== href) {
          this.hrefs[i] = href;
          image.setAttribute('href', href);
        }
      });
      this.waiting = Promise.all([blankPicture(), ...urls].map((url) => page().decode(url))).then(() => undefined);
    }
    this.filter.setAttribute('width', String(width));
    this.filter.setAttribute('height', String(height));
    this.images.forEach((image, i) => {
      const cell = cells[i];
      const box = this.boxes[i]!;
      const next = cell ? [cell.x, cell.y, cell.w, cell.h] : [0, 0, 0, 0];
      ['x', 'y', 'width', 'height'].forEach((name, k) => {
        if (box[k] !== next[k]) {
          box[k] = next[k]!;
          image.setAttribute(name, String(next[k]));
        }
      });
    });
  }

  /** How much the picture is bent, from 0 (not at all) to 1 (the full bend of the edge). */
  strength(value: number): void {
    const level = Math.min(1, Math.max(0, Number.isFinite(value) ? value : 0));
    this.level = level;
    for (const [node, part] of this.bends) node.setAttribute('scale', String(2 * this.spec.shift * part * level));
  }

  /** The strength it has now. */
  get strengthNow(): number {
    return this.level;
  }

  /** Resolves when the pictures of the map are there. Before that the filter bends nothing, or only a part. */
  get ready(): Promise<void> {
    return this.waiting;
  }

  /** True when the lens is ready, false when it was not ready after `ms` milliseconds (a panel is then shown without it, and it comes when it is). */
  async within(ms: number): Promise<boolean> {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<false>((resolve) => (timer = setTimeout(() => resolve(false), ms)));
    try {
      return await Promise.race([this.waiting.then(() => true as const), late]);
    } finally {
      clearTimeout(timer);
    }
  }

  /** Gives the lens back, for the next surface of its kind. It must not be used after this. */
  release(): void {
    pool.release(this);
  }

  /** @internal Takes the filter out of the page. */
  remove(): void {
    this.filter.remove();
  }
}

// ---- the pool --------------------------------------------------------------------------------------------------------

/** Lenses kept for each kind, and in all. */
export const IDLE_PER_KIND = 2;
export const IDLE_IN_ALL = 8;
/** How long an idle lens is kept: after that none of it is left in the page, and the pictures still make the next one quickly. */
export const IDLE_MS = 45_000;

class Pool {
  private readonly idle = new Map<string, Lens[]>();
  private readonly busy = new Set<Lens>();
  private sweeper: ReturnType<typeof setTimeout> | undefined;

  take(spec: LensSpec): Lens {
    const key = keyOf(spec);
    const lens = this.idle.get(key)?.pop() ?? new Lens(spec);
    lens.idle = false;
    this.busy.add(lens);
    lens.strength(1);
    return lens;
  }

  release(lens: Lens): void {
    if (lens.idle || !this.busy.delete(lens)) return;
    lens.idle = true;
    lens.idleSince = Date.now();
    const key = keyOf(lens.spec);
    const list = this.idle.get(key) ?? [];
    list.push(lens);
    this.idle.set(key, list);
    while (list.length > IDLE_PER_KIND) list.shift()!.remove();
    // In all, the oldest go first.
    while (this.idleCount() > IDLE_IN_ALL) {
      const oldest = [...this.idle.values()].filter((l) => l.length).sort((a, b) => a[0]!.idleSince - b[0]!.idleSince)[0]!;
      oldest.shift()!.remove();
    }
    this.sweep();
  }

  idleCount(): number {
    let n = 0;
    for (const list of this.idle.values()) n += list.length;
    return n;
  }

  busyCount(): number {
    return this.busy.size;
  }

  /** Takes out of the page what has been idle for long enough, and comes again for the rest. */
  private sweep(): void {
    clearTimeout(this.sweeper);
    this.sweeper = undefined;
    const now = Date.now();
    let next = Number.POSITIVE_INFINITY;
    for (const [key, list] of this.idle) {
      const keep = list.filter((lens) => {
        const left = lens.idleSince + IDLE_MS - now;
        if (left <= 0) lens.remove();
        else next = Math.min(next, left);
        return left > 0;
      });
      if (keep.length) this.idle.set(key, keep);
      else this.idle.delete(key);
    }
    if (next < Number.POSITIVE_INFINITY) this.sweeper = setTimeout(() => this.sweep(), next + 50);
  }

  /** Takes every idle lens out of the page now. */
  clear(): void {
    clearTimeout(this.sweeper);
    this.sweeper = undefined;
    for (const list of this.idle.values()) for (const lens of list) lens.remove();
    this.idle.clear();
  }

  /** For tests: forget everything, busy lenses too. */
  reset(): void {
    this.clear();
    for (const lens of this.busy) lens.remove();
    this.busy.clear();
  }
}

const pool = new Pool();

/** A lens of this kind, from the pool or new. Give it back with `release()` when the surface goes. */
export function lens(spec: LensSpec): Lens {
  return pool.take(spec);
}

/** What the pool holds: lenses in use, and kept for next time. */
export const lensStats = () => ({ busy: pool.busyCount(), idle: pool.idleCount() });
/** For tests: forgets every lens and every picture. */
export function resetLenses(): void {
  pool.reset();
  forgetPictures();
}
