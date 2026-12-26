import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { piece, radiusOf } from './piece';

/** An element of a page, as far as these two look at it. */
class Element {
  attributes = new Set<string>();
  style: Record<string, unknown> = {};
  constructor(public radius: string) {}
  setAttribute(name: string) {
    this.attributes.add(name);
  }
  removeAttribute(name: string) {
    this.attributes.delete(name);
  }
}

beforeEach(() => void vi.stubGlobal('getComputedStyle', (e: Element) => ({ borderTopLeftRadius: e.radius })));
afterEach(() => vi.unstubAllGlobals());

describe('radiusOf', () => {
  const r = (value: string, w = 100, h = 60) => radiusOf(new Element(value) as unknown as globalThis.Element, w, h);

  it('reads pixels', () => {
    expect(r('16px')).toBe(16);
    expect(r('9.5px')).toBe(9.5);
  });

  it('takes the first of two values, the horizontal one', () => {
    expect(r('20px 8px')).toBe(20);
  });

  it('counts a percentage of the shorter side', () => {
    expect(r('25%', 100, 60)).toBe(15);
    expect(r('10%', 40, 200)).toBe(4);
  });

  it('is never more than half of the shorter side (a pill has a radius that large)', () => {
    expect(r('9999px', 100, 60)).toBe(30);
    expect(r('50%', 100, 60)).toBe(30);
  });

  it('is 0 for what is no length', () => {
    expect(r('')).toBe(0);
    expect(r('auto')).toBe(0);
    expect(r('NaNpx')).toBe(0);
  });
});

describe('piece', () => {
  it('marks the element as a piece of glass, and leaves it as it was when it goes', () => {
    const e = new Element('12px');
    const done = piece()(e as unknown as HTMLElement) as () => void;
    expect(e.attributes.has('data-piece')).toBe(true);
    done();
    expect(e.attributes.has('data-piece')).toBe(false);
  });

  it('puts no filter on it: every filter of a small piece keeps graphics memory, and shows nothing on a sheet that is blurred already', () => {
    const e = new Element('12px');
    piece()(e as unknown as HTMLElement);
    expect(e.style).toEqual({});
  });
});
