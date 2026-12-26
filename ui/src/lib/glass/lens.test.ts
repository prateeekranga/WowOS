import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EDGES, IDLE_IN_ALL, IDLE_MS, IDLE_PER_KIND, lens, lensStats, picturesKept, prewarm, resetLenses, specOf, warm, type LensSpec } from './lens';
import { capOf } from './optics';
import { forgetRims, rimOf } from './rim';
import { usePage, type Node, type Page } from './page';

// A page that is only a record of what was asked of it, so that the bookkeeping of the lenses can be held without a browser.
class Fake implements Node {
  attributes = new Map<string, string>();
  children: Fake[] = [];
  parent: Fake | null = null;
  sets = 0;
  constructor(readonly name: string) {}
  setAttribute(name: string, value: string): void {
    this.attributes.set(name, value);
    this.sets++;
  }
  append(...nodes: Node[]): void {
    for (const n of nodes as Fake[]) {
      n.parent = this;
      this.children.push(n);
    }
  }
  remove(): void {
    if (this.parent) this.parent.children = this.parent.children.filter((c) => c !== this);
    this.parent = null;
  }
  get(name: string): string {
    return this.attributes.get(name) ?? '';
  }
  num(name: string): number {
    return Number(this.attributes.get(name));
  }
  all(name: string): Fake[] {
    return [...(this.name === name ? [this] : []), ...this.children.flatMap((c) => c.all(name))];
  }
}

interface Setup {
  page: Page;
  stock: Fake;
  made: { width: number; height: number }[];
  decoding: Map<string, () => void>;
  hold: { on: boolean };
}

function fakePage(): Setup {
  const stock = new Fake('svg');
  const made: { width: number; height: number }[] = [];
  const decoding = new Map<string, () => void>();
  const hold = { on: false };
  const page: Page = {
    make(name, attributes, ...children) {
      const node = new Fake(name);
      for (const [k, v] of Object.entries(attributes)) node.setAttribute(k, String(v));
      node.sets = 0;
      node.append(...children);
      return node;
    },
    stock: () => stock,
    picture(_pixels, width, height) {
      made.push({ width, height });
      return `pic:${made.length}:${width}x${height}`;
    },
    decode(url) {
      if (!hold.on) return Promise.resolve();
      return new Promise((resolve) => decoding.set(url, resolve));
    },
  };
  return { page, stock, made, decoding, hold };
}

let fake: Setup;
beforeEach(() => {
  fake = fakePage();
  usePage(fake.page);
  resetLenses();
});
afterEach(() => {
  resetLenses();
  usePage(null);
  vi.useRealTimers();
});

const filters = () => fake.stock.children;
const spec = (name: Parameters<typeof specOf>[0] = 'shelf', r = 22): LensSpec => specOf(name, r);
const slots = (f: Fake) => f.all('feImage');

describe('the kinds of edge', () => {
  it('are the numbers of the drawing', () => {
    expect(EDGES.panel).toMatchObject({ bevel: 26, shift: 46 });
    expect(EDGES.bar).toMatchObject({ bevel: 9, shift: 10 });
    expect(EDGES.shelf).toMatchObject({ bevel: 22, shift: 34 });
    expect(EDGES.menu).toMatchObject({ bevel: 20, shift: 34 });
    expect(EDGES.drop).toMatchObject({ bevel: 11, shift: 9, fringe: 0.06, soften: 0.45 });
  });
});

describe('warm', () => {
  it('makes the one picture that every lens has from the start, once, and the lens that comes after it makes no more of it', () => {
    warm();
    warm();
    expect(fake.made).toEqual([{ width: 1, height: 1 }]);
    lens(spec());
    expect(fake.made.filter((m) => m.width === 1 && m.height === 1)).toHaveLength(1);
  });
});

describe('specOf', () => {
  it('takes the numbers of the kind of edge and the radius that is given', () => {
    expect(specOf('menu', 12)).toEqual({ r: 12, ...EDGES.menu });
  });

  it('makes no lens for corners rounder than 64 px, nor for a radius that is no number: a pill on a wide box would freeze the page', () => {
    expect(specOf('panel', 9999).r).toBe(64);
    expect(specOf('panel', Number.NaN).r).toBe(0);
    expect(specOf('panel', -3).r).toBe(0);
  });
});

describe('a lens', () => {
  it('is one filter in the stock: a flat middle, eight parts that make the map, three bends of it, and the colours put together again', () => {
    const l = lens(spec());
    expect(filters()).toHaveLength(1);
    const f = filters()[0]!;
    expect(f.get('id')).toBe(l.id);
    expect(f.get('filterUnits')).toBe('userSpaceOnUse');
    expect(f.get('color-interpolation-filters')).toBe('sRGB');
    expect(slots(f)).toHaveLength(8);
    expect(f.all('feFlood')).toHaveLength(1);
    expect(f.all('feMerge')[0]!.children).toHaveLength(9);
    expect(f.all('feDisplacementMap')).toHaveLength(3);
    expect(f.all('feColorMatrix')).toHaveLength(3);
    expect(f.all('feBlend')).toHaveLength(2);
    expect(f.all('feGaussianBlur')).toHaveLength(0);
  });

  it('has one bend and no colour work where there is no fringe, and a blur where it is asked for', () => {
    lens({ ...spec(), fringe: 0 });
    const plain = filters()[0]!;
    expect(plain.all('feDisplacementMap')).toHaveLength(1);
    expect(plain.all('feColorMatrix')).toHaveLength(0);
    expect(plain.all('feBlend')).toHaveLength(0);
    lens(specOf('drop', 12));
    expect(filters()[1]!.all('feGaussianBlur')[0]!.get('stdDeviation')).toBe('0.45');
  });

  it('gives every part of the map a picture from the start: a part without one makes the page draw the filter as nothing', () => {
    lens(spec());
    for (const image of slots(filters()[0]!)) expect(image.get('href')).toMatch(/^pic:/);
    // ... also the parts that a short map does not use, after it has been given a size.
    const second = lens(spec('shelf', 22));
    second.size(480, 64);
    for (const image of slots(filters()[1]!)) expect(image.get('href')).toMatch(/^pic:/);
  });

  it('is cut in eight parts for a long and tall map: corners as large as the cap, sides that are stretched between them', () => {
    const cap = capOf(26, 26);
    const l = lens(spec('panel', 26));
    l.size(324, 400);
    const f = filters()[0]!;
    expect(f.num('width')).toBe(324);
    expect(f.num('height')).toBe(400);
    const boxes = slots(f).map((s) => [s.num('x'), s.num('y'), s.num('width'), s.num('height')]);
    expect(boxes.filter((b) => b[2] === cap && b[3] === cap)).toHaveLength(4);
    // The four corners are where the corners are.
    expect(boxes).toContainEqual([0, 0, cap, cap]);
    expect(boxes).toContainEqual([324 - cap, 0, cap, cap]);
    expect(boxes).toContainEqual([0, 400 - cap, cap, cap]);
    expect(boxes).toContainEqual([324 - cap, 400 - cap, cap, cap]);
    // The sides reach one pixel under each corner, so that no seam shows.
    expect(boxes).toContainEqual([cap - 1, 0, 324 - 2 * cap + 2, cap]);
    expect(boxes).toContainEqual([0, cap - 1, cap, 400 - 2 * cap + 2]);
  });

  it('is cut in three parts for a short side, and in one for a small thing, and the unused parts are of no size', () => {
    const l = lens(spec('shelf', 22));
    l.size(480, 64);
    const f = filters()[0]!;
    const used = slots(f).filter((s) => s.num('width') > 0 && s.num('height') > 0);
    expect(used).toHaveLength(3);
    // The short side is drawn whole, at its own length.
    expect(used.every((s) => s.num('height') === 64)).toBe(true);
    const small = lens(specOf('drop', 12));
    small.size(40, 30);
    const one = slots(filters()[1]!).filter((s) => s.num('width') > 0);
    expect(one).toHaveLength(1);
    expect([one[0]!.num('width'), one[0]!.num('height')]).toEqual([40, 30]);
  });

  it('only sets attributes when its size changes, and makes no picture: it can be called on every frame of the magnification', () => {
    const l = lens(spec('shelf', 22));
    l.size(480, 64);
    const before = fake.made.length;
    const f = filters()[0]!;
    for (let w = 481; w <= 700; w += 3) l.size(w, 64);
    expect(fake.made.length).toBe(before);
    expect(f.num('width')).toBe(700);
    // The same size again changes nothing at all.
    const marks = slots(f).map((s) => s.sets);
    const top = f.sets;
    l.size(f.num('width'), 64);
    expect(f.sets).toBe(top);
    expect(slots(f).map((s) => s.sets)).toEqual(marks);
  });

  it('draws a side whole while it is short, cuts it when it is long, and does not make a picture twice', () => {
    const l = lens(spec('panel', 26));
    l.size(324, 400);
    const afterLong = fake.made.length;
    l.size(324, 60);
    expect(fake.made.length).toBeGreaterThan(afterLong);
    const afterShort = fake.made.length;
    l.size(324, 400);
    l.size(324, 60);
    l.size(324, 400);
    expect(fake.made.length).toBe(afterShort);
  });

  it('shares its pictures with every lens of the same corners, whatever their sizes', () => {
    const a = lens(spec('panel', 26));
    a.size(324, 400);
    const made = fake.made.length;
    const b = lens(spec('panel', 26));
    b.size(500, 700);
    expect(fake.made.length).toBe(made);
    expect(a.id).not.toBe(b.id);
  });

  it('ignores a size that is nothing', () => {
    const l = lens(spec());
    const f = filters()[0]!;
    const before = f.sets;
    for (const [w, h] of [[0, 10], [10, 0], [-5, 10], [Number.NaN, 10], [10, Number.NaN]] as const) l.size(w, h);
    expect(f.sets).toBe(before);
  });

  it('bends as much as asked: from nothing to the full shift, the colour fringe a little more and less', () => {
    const l = lens(spec('panel', 26));
    const maps = () => filters()[0]!.all('feDisplacementMap').map((m) => m.num('scale'));
    expect(maps()).toEqual([2 * 46 * 0.95, 2 * 46, 2 * 46 * 1.05]);
    l.strength(0.5);
    expect(maps().map((v) => Math.round(v * 100) / 100)).toEqual([43.7, 46, 48.3]);
    l.strength(0);
    expect(maps()).toEqual([0, 0, 0]);
    l.strength(7);
    expect(l.strengthNow).toBe(1);
    l.strength(-1);
    expect(l.strengthNow).toBe(0);
    l.strength(Number.NaN);
    expect(l.strengthNow).toBe(0);
  });
});

describe('ready', () => {
  it('is there at once when the pictures are, and `within` says so', async () => {
    const l = lens(spec());
    l.size(480, 64);
    await expect(l.within(100)).resolves.toBe(true);
  });

  it('says false after the time when the pictures are not there yet, and true when they come', async () => {
    vi.useFakeTimers();
    fake.hold.on = true;
    const l = lens(spec());
    l.size(480, 64);
    const slow = l.within(100);
    await vi.advanceTimersByTimeAsync(101);
    await expect(slow).resolves.toBe(false);
    const fast = l.within(100);
    for (const done of fake.decoding.values()) done();
    await expect(fast).resolves.toBe(true);
    await expect(l.ready).resolves.toBeUndefined();
  });
});

describe('the pool', () => {
  it('gives a lens back to the next surface of its kind, at full strength, and makes no new filter', () => {
    const a = lens(spec());
    a.size(480, 64);
    a.strength(0.2);
    const id = a.id;
    a.release();
    expect(lensStats()).toEqual({ busy: 0, idle: 1 });
    const b = lens(spec());
    expect(b.id).toBe(id);
    expect(b.strengthNow).toBe(1);
    expect(filters()).toHaveLength(1);
    expect(lensStats()).toEqual({ busy: 1, idle: 0 });
  });

  it('does not give one lens to two surfaces, nor a lens of one kind to another', () => {
    const a = lens(spec('shelf', 22));
    const b = lens(spec('shelf', 22));
    expect(a.id).not.toBe(b.id);
    a.release();
    const c = lens(spec('shelf', 20));
    expect(c.id).not.toBe(a.id);
  });

  it('forgives a lens that is released twice', () => {
    const a = lens(spec());
    a.release();
    a.release();
    expect(lensStats()).toEqual({ busy: 0, idle: 1 });
    expect(filters()).toHaveLength(1);
  });

  it('keeps a few of a kind and takes the others out of the page at once', () => {
    const all = Array.from({ length: IDLE_PER_KIND + 3 }, () => lens(spec()));
    expect(filters()).toHaveLength(IDLE_PER_KIND + 3);
    for (const l of all) l.release();
    expect(lensStats().idle).toBe(IDLE_PER_KIND);
    expect(filters()).toHaveLength(IDLE_PER_KIND);
  });

  it('keeps a few in all, the oldest going first, and never takes away one that is in use', () => {
    const kinds = Array.from({ length: IDLE_IN_ALL + 4 }, (_, i) => lens(spec('shelf', 10 + i)));
    const keep = lens(spec('panel', 26));
    for (const l of kinds) l.release();
    expect(lensStats()).toEqual({ busy: 1, idle: IDLE_IN_ALL });
    expect(filters()).toHaveLength(IDLE_IN_ALL + 1);
    expect(filters().some((f) => f.get('id') === keep.id)).toBe(true);
  });

  it('empties itself when nothing has asked for a lens for a while: none stays behind when a surface goes', () => {
    vi.useFakeTimers();
    const a = lens(spec('shelf', 22));
    a.size(480, 64);
    const b = lens(spec('panel', 26));
    const made = fake.made.length;
    a.release();
    vi.advanceTimersByTime(IDLE_MS / 2);
    b.release();
    expect(filters()).toHaveLength(2);
    vi.advanceTimersByTime(IDLE_MS / 2 + 100);
    expect(filters()).toHaveLength(1);
    vi.advanceTimersByTime(IDLE_MS / 2 + 100);
    expect(filters()).toHaveLength(0);
    expect(lensStats()).toEqual({ busy: 0, idle: 0 });
    // Its pictures are still there, so the next one is made at once.
    const c = lens(spec('shelf', 22));
    c.size(480, 64);
    expect(fake.made.length).toBe(made);
  });

  it('is used again by a menu that is opened a hundred times: one filter, and no new picture after the first time', () => {
    let made = 0;
    for (let i = 0; i < 100; i++) {
      const l = lens(spec('menu', 14));
      l.size(236 + (i % 7), 330 + (i % 5));
      if (i === 0) made = fake.made.length;
      l.release();
    }
    expect(filters()).toHaveLength(1);
    expect(fake.made.length).toBe(made);
    expect(lensStats()).toEqual({ busy: 0, idle: 1 });
  });

  it('keeps no more pictures than a page could ever need: four hundred radii leave the most that it keeps, and not more', () => {
    for (let i = 1; i <= 400; i++) {
      const l = lens(specOf('drop', i / 7));
      l.size(300, 300);
      l.release();
    }
    expect(picturesKept()).toBe(160);
  });
});

describe('prewarm', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  /** Runs the idle moments that the page would have, one after the other. */
  const idle = async () => {
    for (let i = 0; i < 20; i++) await vi.advanceTimersByTimeAsync(150);
  };

  it('makes the pictures of a kind ahead, so that the first surface of it makes none', async () => {
    prewarm([['panel', 22]]);
    expect(fake.made.length).toBe(0);
    await idle();
    const made = fake.made.length;
    expect(made).toBeGreaterThan(2);
    // A panel as large as the Control Hub: the same tile and the same cells.
    const first = lens(specOf('panel', 22));
    first.size(324, 560);
    expect(fake.made.length).toBe(made);
    first.release();
  });

  it('makes the light on the rim of a sheet for both schemes, and none for the drop', async () => {
    prewarm([['panel', 22]]);
    await idle();
    const made = fake.made.length;
    rimOf(22, EDGES.panel.bevel, 'dark', 1);
    rimOf(22, EDGES.panel.bevel, 'light', 1);
    expect(fake.made.length).toBe(made);
    forgetRims();
    fake.made.length = 0;
    prewarm([['drop', 13]]);
    await idle();
    const pictures = fake.made.length;
    expect(pictures).toBeGreaterThan(0);
    // Made without a rim: the same count with the rims asked for after it adds the two pictures of the rim (the drop has none).
    rimOf(13, EDGES.drop.bevel, 'dark', 1);
    expect(fake.made.length).toBe(pictures + 1);
  });

  it('takes one kind in each idle moment, and gives each lens back to the pool', async () => {
    prewarm([
      ['panel', 22],
      ['menu', 12],
      ['drop', 13],
    ]);
    expect(fake.made.length).toBe(0);
    await vi.advanceTimersByTimeAsync(110);
    const one = fake.made.length;
    expect(one).toBeGreaterThan(0);
    await vi.advanceTimersByTimeAsync(110);
    expect(fake.made.length).toBeGreaterThan(one);
    await idle();
    expect(lensStats()).toEqual({ busy: 0, idle: 3 });
  });

  it('makes a kind once, however often a page asks', async () => {
    prewarm([['menu', 12]]);
    await idle();
    const made = fake.made.length;
    prewarm([['menu', 12]]);
    prewarm([['menu', 12]]);
    await idle();
    expect(fake.made.length).toBe(made);
    expect(lensStats().idle).toBe(1);
  });

  it('leaves no lens in use, and in the page only what the pool keeps for a while', async () => {
    prewarm([
      ['panel', 18],
      ['drop', 12],
    ]);
    await idle();
    expect(lensStats().busy).toBe(0);
    await vi.advanceTimersByTimeAsync(IDLE_MS + 500);
    expect(lensStats()).toEqual({ busy: 0, idle: 0 });
  });
});
