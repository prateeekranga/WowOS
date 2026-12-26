import type { Anchor, DockPosition, Rect } from '../types';

// The dock is worked out along one axis (`layout.ts`), and is the same at each of the three edges it can be on. What is different
// is where a point of its window is: how far along the dock, and how far up from the edge. "Up" and "bottom" are meant that way in
// all of the dock's code: a dock at the left has its bottom at the left, and what is above it is to the right of it.

/** The dock's window: the edge it is at, and its size. */
export interface Frame {
  edge: DockPosition;
  width: number;
  height: number;
}

/** A point of the window as the dock has it. */
export interface Spot {
  /** How far along the dock, from its middle: to the right, or down. */
  along: number;
  /** How far from the edge. */
  up: number;
}

/** A stretch of the window: from `start` along the dock, and from `bottom` up. */
export interface Stretch {
  start: number;
  length: number;
  bottom: number;
  depth: number;
}

/** At the side of the display, with the icons one below the other. */
export const isUpright = (edge: DockPosition): boolean => edge !== 'bottom';

/** How long the window is along the dock. */
export const lengthOf = (f: Frame): number => (isUpright(f.edge) ? f.height : f.width);

/** How far the window reaches up from the edge. */
export const depthOf = (f: Frame): number => (isUpright(f.edge) ? f.width : f.height);

export function spotAt(f: Frame, x: number, y: number): Spot {
  if (f.edge === 'left') return { along: y - f.height / 2, up: x };
  if (f.edge === 'right') return { along: y - f.height / 2, up: f.width - x };
  return { along: x - f.width / 2, up: f.height - y };
}

/** Where a stretch is in the window. */
export function rectOf(f: Frame, { start, length, bottom, depth }: Stretch): Rect {
  if (f.edge === 'left') return { x: bottom, y: f.height / 2 + start, width: depth, height: length };
  if (f.edge === 'right') return { x: f.width - bottom - depth, y: f.height / 2 + start, width: depth, height: length };
  return { x: f.width / 2 + start, y: f.height - bottom - depth, width: length, height: depth };
}

/**
 * Where the shelf is in the window: `from` the start of the window along the dock and `length` long, `margin` from the edge and `thickness` deep.
 * This is the box that the glass of the shelf lies in, in the picture of the whole window, and it is what the shelf's style says (`left`, `width`, `bottom`,
 * `height` for a dock at the bottom, the same turned for one at a side).
 */
export function shelfBox(f: Frame, from: number, length: number, margin: number, thickness: number): Rect {
  return rectOf(f, { start: from - lengthOf(f) / 2, length, bottom: margin, depth: thickness });
}

/** The other way round: which stretch a rectangle of the window is. */
export function stretchOf(f: Frame, { x, y, width, height }: Rect): Stretch {
  if (f.edge === 'left') return { start: y - f.height / 2, length: height, bottom: x, depth: width };
  if (f.edge === 'right') return { start: y - f.height / 2, length: height, bottom: f.width - x - width, depth: width };
  return { start: x - f.width / 2, length: width, bottom: f.height - y - height, depth: height };
}

/** Moves something by so much along the dock and up, for a style. */
export function shift(edge: DockPosition, along: number, up: number): string {
  const [x, y] = edge === 'bottom' ? [along, -up] : [edge === 'left' ? up : -up, along];
  // Never "-0": it is a new value to the browser each time it takes turns with "0".
  return `translate3d(${x + 0}px,${y + 0}px,0)`;
}

/** The side of an icon on which its menu opens: away from the edge. */
export const opensOn = (edge: DockPosition): Anchor['side'] => (edge === 'bottom' ? 'above' : edge === 'left' ? 'right' : 'left');
