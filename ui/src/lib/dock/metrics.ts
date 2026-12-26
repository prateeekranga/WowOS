import type { DockPosition, Settings } from '../types';
import { layoutDock, restLength, type DockMetrics } from './layout';
import { isUpright } from './side';

// Every size in the dock follows from the icon size, so one setting scales the whole thing.
// The core sizes the dock window with the same sums (`crates/wowos-shell/src/dock_metrics.rs`) and the tests on both sides read the same table
// of cases (`dock_metrics_cases.json`). Only the shelf, the gap to the edge, the size, the magnification and the position reach the core; the
// roundness, the space between the icons and the reach of the magnification are the page's own. "Up" and "bottom" are meant as in `side.ts`:
// seen from the edge the dock is on.

/** The smallest and the largest icons that a person can choose. */
export const LEAST_TILE = 24;
export const MOST_TILE = 96;
/** The smallest that they are made by themselves, for a dock that would not fit on its display otherwise (`fittingSize`). */
export const LEAST_FITTED = 16;

/** What the dock's sizes follow from: the settings of the dock, and no other. */
export type DockLook = Pick<Settings['dock'], 'size' | 'magnify' | 'magnifyScale' | 'shelf' | 'edgeGap' | 'roundness' | 'spacing' | 'magnifyReach'>;

export interface DockGeometry extends DockMetrics {
  /** Space above and below the icons inside the shelf. The bottom is deeper to hold the running dot. */
  padTop: number;
  padBottom: number;
  /** Space between the shelf and the edge of the screen: `dock.edgeGap`, or none where the shelf reaches the edge. */
  edge: number;
  /** Free space on the other side of the shelf, which windows are kept out of. None where the shelf reaches the edge. */
  clear: number;
  shelfHeight: number;
  radius: number;
  /**
   * How far the dock's window reaches up from the edge: the largest icon, the name above it, and the margins. It is a multiple of eight,
   * which is a whole number of the display's pixels at every scale in Windows' own list (at 187.5 percent a depth that is a multiple of four is not),
   * so that the page is exactly as large as its window.
   */
  windowDepth: number;
}

/** Room above the largest icon for the name that appears on hover. */
export const LABEL_ZONE = 44;
/** The same beside the icons of a dock at the side of the display, where a name needs room for its length. */
export const LABEL_ZONE_BESIDE = 260;
export const MAX_MAGNIFY = 2.2;
/** The most the shelf may be away from the edge, and the free space behind it where it is not at the edge. */
export const MOST_EDGE_GAP = 32;
export const CLEAR = 6;
/** The window's depth is a multiple of this many CSS pixels. */
export const DEPTH_STEP = 8;
/** How much of the screen's length is kept free at either end of the dock, so that the icon there can grow without leaving it. */
export const FREE_AT_THE_ENDS = 6;

const between = (value: number, least: number, most: number) => Math.max(least, Math.min(most, Number.isFinite(value) ? value : least));

/**
 * How far in from the end of a shelf the first icon must stand so that the corner of its square is inside the curve of a shelf with this radius:
 * the circle of the corner has its middle `radius` in from both sides, and the corner is `padTop` below the top.
 */
function insideTheCurve(radius: number, padTop: number): number {
  const down = radius - padTop;
  return down <= 0 ? 0 : radius - Math.sqrt(Math.max(0, radius * radius - down * down));
}

/** `least`: the smallest icons there may be. A dock whose size is one that `fittingSize` has given may be smaller than what can be chosen. */
export function dockGeometry(dock: DockLook, side: DockPosition = 'bottom', least = LEAST_TILE): DockGeometry {
  const tile = Math.round(between(dock.size, least, MOST_TILE));
  const maxScale = dock.magnify ? between(dock.magnifyScale, 1, MAX_MAGNIFY) : 1;
  const padTop = Math.round(tile * 0.125);
  const padBottom = Math.round(tile * 0.19);
  const atTheEdge = dock.shelf === 'edge';
  const edge = atTheEdge ? 0 : Math.round(between(dock.edgeGap, 0, MOST_EDGE_GAP));
  const shelfHeight = padTop + tile + padBottom;
  // 50 percent is the capsule, whose radius is half the thickness. A whole pixel is the most the corners can have: on a shelf of odd thickness the rounded
  // half (63 -> 32 at 48 px) is rounder than the shelf is thick, which the sheet of liquid glass draws as a second outline below the first.
  const radius = Math.min(Math.floor(shelfHeight / 2), Math.round((shelfHeight * between(dock.roundness, 0, 50)) / 100));
  const reach = edge + padBottom + Math.ceil(tile * maxScale) + (isUpright(side) ? LABEL_ZONE_BESIDE : LABEL_ZONE);
  return {
    tile,
    gap: Math.round((tile / 12) * between(dock.spacing, 0, 3)),
    // Today's space, and more where a rounder shelf would cut the corner off the icon at its end.
    pad: Math.max(Math.round(tile * 0.15), Math.ceil(insideTheCurve(radius, padTop))),
    separator: Math.round(tile / 4) + 1,
    maxScale,
    range: between(dock.magnifyReach, 1, 5),
    padTop,
    padBottom,
    edge,
    clear: atTheEdge ? 0 : CLEAR,
    shelfHeight,
    radius,
    windowDepth: Math.ceil(reach / DEPTH_STEP) * DEPTH_STEP,
  };
}

/** How much of the display's depth the dock keeps for itself at rest: the gap to the edge, the shelf and the free space behind it. */
export function reservedDepth(g: DockGeometry): number {
  return g.edge + g.shelfHeight + g.clear;
}

/**
 * The largest icons, up to those that were chosen, with which the whole dock is on a display that is `room` long, and the usual space
 * free at either end of it, also while the icon there is the one that is magnified. Someone who keeps very many apps in the dock, or
 * has it at the side of a low display or with large text, gets smaller icons than they asked for, and not a dock whose ends cannot be reached.
 * Never smaller than `LEAST_FITTED`, which is smaller than what can be chosen: a small icon can still be pressed, and one off the display cannot.
 */
export function fittingSize(separators: readonly boolean[], dock: DockLook, room: number): number {
  const wanted = dockGeometry(dock).tile;
  for (let tile = wanted; tile > LEAST_FITTED; tile--) {
    const g = dockGeometry({ ...dock, size: tile }, 'bottom', LEAST_FITTED);
    const end = FREE_AT_THE_ENDS + g.pad + ((g.maxScale - 1) * tile) / 2;
    if (restLength(separators, g) + end * 2 <= room) return tile;
  }
  return LEAST_FITTED;
}

/**
 * How much of the display's length a magnified dock keeps free at either end: the gap the shelf has to the edge of the display, and never more than
 * `fittingSize` keeps free for the dock at rest, which is all a dock that fills the display can give.
 */
export function endMargin(g: DockGeometry): number {
  return Math.min(g.edge, FREE_AT_THE_ENDS);
}

/**
 * The largest magnification, up to the one that was chosen, with which the dock stays inside a display that is `room` long, less `endMargin`
 * at either end, wherever the pointer is on it. `fittingSize` keeps the ends of a long dock in reach, which only holds for the
 * icon at an end; with the pointer in the middle the icons on both sides grow too, and a dock that fills the display would grow past it and have its end icons and
 * the rounded ends of its shelf cut. The icon under the pointer is smaller then, and never cut. A dock that has room for the full magnification is not touched
 * (the same number comes back), so the person who keeps few icons sees nothing change. Never less than 1: where even the dock at rest is not inside the margin,
 * it is the size of the icons that gives (`fittingSize`), not this.
 */
export function fittingScale(separators: readonly boolean[], g: DockGeometry, room: number): number {
  if (g.maxScale <= 1 || separators.length === 0 || !Number.isFinite(room)) return g.maxScale;
  const limit = room / 2 - endMargin(g);
  const pitch = Math.max(1, g.tile + g.gap);
  const outside = (maxScale: number): boolean => {
    const m = { ...g, maxScale };
    const half = restLength(separators, m) / 2;
    // The pointer is tried along the whole dock, a quarter of an icon apart, and at both ends.
    for (let at = -half; at < half + pitch / 8; at += pitch / 4) {
      const grown = layoutDock(separators, m, Math.min(at, half), 1);
      if (grown.shelfStart < -limit - EPSILON || grown.shelfStart + grown.shelfLength > limit + EPSILON) return true;
    }
    return false;
  };
  if (!outside(g.maxScale)) return g.maxScale;
  let [fits, cuts] = [1, g.maxScale];
  for (let step = 0; step < 14; step++) {
    const middle = (fits + cuts) / 2;
    if (outside(middle)) cuts = middle;
    else fits = middle;
  }
  return fits;
}

/** How little of a pixel is no overflow: the sums of the layout are floating point. */
const EPSILON = 1e-6;

/**
 * The most the shelf can grow on one side while magnified. The extra length is the sum of
 * (scale - 1) x tile over all icons, which is close to (maxScale - 1) x tile x range in total.
 */
export function maxGrowth(g: DockGeometry): number {
  return (g.maxScale - 1) * g.tile * (g.range / 2 + 0.75);
}
