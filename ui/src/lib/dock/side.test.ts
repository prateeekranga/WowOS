import { describe, expect, it } from 'vitest';
import { depthOf, isUpright, lengthOf, opensOn, rectOf, shelfBox, shift, spotAt, stretchOf, type Frame } from './side';

const bottom: Frame = { edge: 'bottom', width: 1536, height: 155 };
const left: Frame = { edge: 'left', width: 357, height: 932 };
const right: Frame = { ...left, edge: 'right' };

describe('the dock at each edge', () => {
  it('is as long as the edge and as deep as its window', () => {
    expect([bottom, left, right].map((f) => [isUpright(f.edge), lengthOf(f), depthOf(f)])).toEqual([
      [false, 1536, 155],
      [true, 932, 357],
      [true, 932, 357],
    ]);
  });

  it('measures a point from the middle of the dock and from the edge', () => {
    // Ten pixels before the middle, and thirty from the edge.
    expect(spotAt(bottom, 758, 125)).toEqual({ along: -10, up: 30 });
    expect(spotAt(left, 30, 456)).toEqual({ along: -10, up: 30 });
    expect(spotAt(right, 327, 456)).toEqual({ along: -10, up: 30 });
  });

  it('puts the same stretch where it belongs at each', () => {
    const icon = { start: 100, length: 48, bottom: 15, depth: 60 };
    expect(rectOf(bottom, icon)).toEqual({ x: 868, y: 155 - 75, width: 48, height: 60 });
    expect(rectOf(left, icon)).toEqual({ x: 15, y: 566, width: 60, height: 48 });
    expect(rectOf(right, icon)).toEqual({ x: 357 - 75, y: 566, width: 60, height: 48 });
    for (const frame of [bottom, left, right]) expect(stretchOf(frame, rectOf(frame, icon))).toEqual(icon);
  });

  it('has the edge itself at the bottom of a stretch that begins there', () => {
    const shelf = { start: -200, length: 400, bottom: 0, depth: 69 };
    expect(rectOf(bottom, shelf).y + 69).toBe(155);
    expect(rectOf(left, shelf).x).toBe(0);
    expect(rectOf(right, shelf).x + 69).toBe(357);
  });

  it('moves things along the edge and away from it', () => {
    expect(shift('bottom', 12.5, 8)).toBe('translate3d(12.5px,-8px,0)');
    expect(shift('left', 12.5, 8)).toBe('translate3d(8px,12.5px,0)');
    expect(shift('right', 12.5, 8)).toBe('translate3d(-8px,12.5px,0)');
    // At rest it is the same words each time.
    expect([shift('bottom', 4, 0), shift('left', 4, 0), shift('right', 4, 0)]).toEqual([
      'translate3d(4px,0px,0)',
      'translate3d(0px,4px,0)',
      'translate3d(0px,4px,0)',
    ]);
  });

  it('has the glass of the shelf where its style puts it: from the start of the window along the dock, a margin from the edge', () => {
    // What `.shelf` says at the bottom: `left: 236px; width: 400px; bottom: 6px; height: 63px` in a window 1536 by 155.
    expect(shelfBox(bottom, 236, 400, 6, 63)).toEqual({ x: 236, y: 155 - 6 - 63, width: 400, height: 63 });
    // At the left: `top`, `height`, `left: 6px`, `width`; at the right: `right: 6px`.
    expect(shelfBox(left, 120, 300, 6, 63)).toEqual({ x: 6, y: 120, width: 63, height: 300 });
    expect(shelfBox(right, 120, 300, 6, 63)).toEqual({ x: 357 - 6 - 63, y: 120, width: 63, height: 300 });
  });

  it('opens menus away from the edge', () => {
    expect([opensOn('bottom'), opensOn('left'), opensOn('right')]).toEqual(['above', 'right', 'left']);
  });
});
