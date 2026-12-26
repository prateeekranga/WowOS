import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { REACH, STALE_MS, follow, lampAt, stillNow, type Box } from './follow';

const BOX: Box = { left: 100, top: 50, width: 200, height: 80 };

describe('lampAt', () => {
  it('puts the lamp where the pointer is, counted from the corner of the sheet', () => {
    expect(lampAt(BOX, 150, 70)).toEqual({ near: true, x: 50, y: 20 });
  });

  it('lights the sheet from REACH outside its edge, and not further', () => {
    expect(lampAt(BOX, 100 - REACH + 1, 90).near).toBe(true);
    expect(lampAt(BOX, 100 - REACH, 90).near).toBe(false);
    expect(lampAt(BOX, 300 + REACH - 1, 90).near).toBe(true);
    expect(lampAt(BOX, 300 + REACH, 90).near).toBe(false);
    expect(lampAt(BOX, 150, 50 - REACH + 1).near).toBe(true);
    expect(lampAt(BOX, 150, 50 - REACH).near).toBe(false);
    expect(lampAt(BOX, 150, 130 + REACH - 1).near).toBe(true);
    expect(lampAt(BOX, 150, 130 + REACH).near).toBe(false);
  });

  it('counts the lamp from the sheet also when the pointer is outside it', () => {
    expect(lampAt(BOX, 90, 40)).toEqual({ near: true, x: -10, y: -10 });
  });

  it('takes the reach it is given', () => {
    expect(lampAt(BOX, 60, 90, 10).near).toBe(false);
    expect(lampAt(BOX, 60, 90, 100).near).toBe(true);
  });

  it('lights nothing for a box of nothing far from the pointer, and does not fail for one at the pointer', () => {
    expect(lampAt({ left: 0, top: 0, width: 0, height: 0 }, 500, 500).near).toBe(false);
    expect(lampAt({ left: 0, top: 0, width: 0, height: 0 }, 1, 1).near).toBe(true);
  });

  it('does not light anything for a pointer that is not a number', () => {
    expect(lampAt(BOX, Number.NaN, 70).near).toBe(false);
    expect(lampAt(BOX, 150, Number.NaN).near).toBe(false);
  });
});

describe('stillNow', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('is true where there is no page at all', () => {
    expect(stillNow()).toBe(true);
  });

  it('is true when the root element says data-still, which is kept as still() says', () => {
    vi.stubGlobal('document', { documentElement: { hasAttribute: (n: string) => n === 'data-still' } });
    expect(stillNow()).toBe(true);
  });

  it('is false when it does not', () => {
    vi.stubGlobal('document', { documentElement: { hasAttribute: () => false } });
    expect(stillNow()).toBe(false);
  });
});

// A page of a few lines: a scope that hears pointers, frames that come when told, a sheet whose box is counted when it is asked for.
class Sheet {
  attributes = new Set<string>();
  measured = 0;
  box = { ...BOX };
  getBoundingClientRect() {
    this.measured++;
    return this.box;
  }
  toggleAttribute(name: string, on: boolean) {
    if (on) this.attributes.add(name);
    else this.attributes.delete(name);
  }
  removeAttribute(name: string) {
    this.attributes.delete(name);
  }
}

describe('follow', () => {
  let scope: EventTarget;
  let sheet: Sheet;
  let lamp: { style: { transform: string } };
  let writes: string[];
  let frames: Map<number, (now: number) => void>;
  let next: number;
  let quiet: boolean;

  const move = (x: number, y: number) => scope.dispatchEvent(Object.assign(new Event('pointermove'), { clientX: x, clientY: y }));
  const frame = (now: number) => {
    const due = [...frames.values()];
    frames.clear();
    for (const f of due) f(now);
  };
  const start = () =>
    follow(sheet as unknown as HTMLElement, new Proxy(lamp, {}) as unknown as HTMLElement, scope as unknown as Document, () => quiet);

  beforeEach(() => {
    scope = new EventTarget();
    sheet = new Sheet();
    writes = [];
    lamp = {
      style: {
        get transform() {
          return writes.at(-1) ?? '';
        },
        set transform(v: string) {
          writes.push(v);
        },
      },
    };
    frames = new Map();
    next = 0;
    quiet = false;
    vi.stubGlobal('requestAnimationFrame', (f: (now: number) => void) => (frames.set(++next, f), next));
    vi.stubGlobal('cancelAnimationFrame', (id: number) => void frames.delete(id));
  });
  afterEach(() => vi.unstubAllGlobals());

  it('writes at most once for a frame, however many moves came, and says data-lit while near', () => {
    start();
    for (let i = 0; i < 30; i++) move(150 + i, 70);
    expect(frames.size).toBe(1);
    frame(1000);
    expect(writes).toEqual(['translate3d(79.0px, 20.0px, 0)']);
    expect(sheet.attributes.has('data-lit')).toBe(true);
  });

  it('writes nothing when the pointer is far away, and does not light the sheet', () => {
    start();
    move(900, 900);
    frame(1000);
    expect(writes).toEqual([]);
    expect(sheet.attributes.has('data-lit')).toBe(false);
  });

  it('puts the light out when the pointer goes away, and asks for no frame while it is far', () => {
    start();
    move(150, 70);
    frame(1000);
    expect(sheet.attributes.has('data-lit')).toBe(true);
    move(900, 900);
    frame(1010);
    expect(sheet.attributes.has('data-lit')).toBe(false);
    expect(frames.size).toBe(0);
  });

  it('writes nothing again for a pointer that is where it was', () => {
    start();
    move(150, 70);
    frame(1000);
    move(150, 70);
    frame(1016);
    expect(writes).toHaveLength(1);
  });

  it('measures the sheet at the first move and then only when the measure is old: no layout on a move', () => {
    start();
    move(150, 70);
    frame(1000);
    for (let t = 1016; t < 1000 + STALE_MS; t += 16) {
      move(160, 70);
      frame(t);
    }
    expect(sheet.measured).toBe(1);
    move(170, 70);
    frame(1000 + STALE_MS);
    expect(sheet.measured).toBe(2);
  });

  it('measures at once after it was told that the sheet moved', () => {
    const f = start();
    move(150, 70);
    frame(1000);
    sheet.box = { left: 500, top: 50, width: 200, height: 80 };
    move(160, 70);
    frame(1016);
    expect(sheet.attributes.has('data-lit')).toBe(true);
    f.dirty();
    move(160, 70);
    frame(1032);
    expect(sheet.measured).toBe(2);
    expect(sheet.attributes.has('data-lit')).toBe(false);
  });

  it('is off with fewer animations: no frame is asked for and nothing is written', () => {
    quiet = true;
    start();
    move(150, 70);
    expect(frames.size).toBe(0);
    expect(writes).toEqual([]);
    expect(sheet.attributes.has('data-lit')).toBe(false);
  });

  it('puts the light out at the next move when animations are turned off while it is on', () => {
    start();
    move(150, 70);
    frame(1000);
    expect(sheet.attributes.has('data-lit')).toBe(true);
    quiet = true;
    move(151, 70);
    expect(sheet.attributes.has('data-lit')).toBe(false);
    expect(frames.size).toBe(0);
  });

  it('puts the light out in a frame that was asked for before animations were turned off', () => {
    start();
    move(150, 70);
    frame(1000);
    move(152, 70);
    quiet = true;
    frame(1016);
    expect(sheet.attributes.has('data-lit')).toBe(false);
    expect(writes).toHaveLength(1);
  });

  it('puts the light out when the pointer leaves the page, but not when it goes into another element', () => {
    start();
    move(150, 70);
    frame(1000);
    scope.dispatchEvent(Object.assign(new Event('pointerout'), { relatedTarget: {} }));
    expect(sheet.attributes.has('data-lit')).toBe(true);
    scope.dispatchEvent(Object.assign(new Event('pointerout'), { relatedTarget: null }));
    expect(sheet.attributes.has('data-lit')).toBe(false);
  });

  it('forgets a frame that was asked for when the pointer leaves, and when it is stopped', () => {
    const f = start();
    move(150, 70);
    scope.dispatchEvent(Object.assign(new Event('pointerout'), { relatedTarget: null }));
    expect(frames.size).toBe(0);
    move(150, 70);
    f.stop();
    expect(frames.size).toBe(0);
  });

  it('hears nothing after it is stopped, and leaves the sheet unlit', () => {
    const f = start();
    move(150, 70);
    frame(1000);
    f.stop();
    expect(sheet.attributes.has('data-lit')).toBe(false);
    move(150, 70);
    expect(frames.size).toBe(0);
    expect(writes).toHaveLength(1);
  });
});
