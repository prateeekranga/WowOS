// The dock while the App Grid is open: it stays in front of the grid, at its edge of the display, and an app that is let go of over it is
// kept there. Everything is in CSS pixels from the corner of the grid's page.

import { layoutDock, restLength } from '../dock/layout';
import { dockGeometry, fittingSize, LEAST_FITTED, type DockLook } from '../dock/metrics';
import { landing, type DragItem } from '../dock/reorder';
import type { DockPosition, Rect } from '../types';

/** Where the dock is on the display of the grid: its edge, and the strip that it keeps free for itself there. */
export interface DockStrip {
  edge: DockPosition;
  rect: Rect;
}

/** The strip says itself which edge it is at. */
export function stripAt(rect: Rect, width: number): DockStrip {
  const edge = rect.width >= rect.height ? 'bottom' : rect.x + rect.width / 2 < width / 2 ? 'left' : 'right';
  return { edge, rect };
}

/**
 * How much of the page is behind the dock, or beyond it, at each side. While the dock is not kept in view (`appGrid.dock`) the grid has its room
 * and only what lies beyond it is taken: the taskbar, which Windows keeps outside the strip that the dock reserves.
 */
export function takenBy(dock: DockStrip | null, width: number, height: number, keeps = true): { left: number; right: number; bottom: number } {
  const free = { left: 0, right: 0, bottom: 0 };
  if (!dock) return free;
  const { x, y, width: across, height: down } = dock.rect;
  if (dock.edge === 'left') free.left = keeps ? x + across : x;
  else if (dock.edge === 'right') free.right = keeps ? width - x : width - (x + across);
  // Under a dock at the bottom there may still be the taskbar.
  else free.bottom = keeps ? height - y : height - (y + down);
  return free;
}

/** Where something is seen whose middle is held at this point and which reaches `half` to each side: beside the dock and not behind it. */
export function besideDock(dock: DockStrip | null, at: { x: number; y: number }, half: number): { x: number; y: number } {
  if (!dock) return at;
  const { x, y, width } = dock.rect;
  if (dock.edge === 'left') return { x: Math.max(at.x, x + width + half), y: at.y };
  if (dock.edge === 'right') return { x: Math.min(at.x, x - half), y: at.y };
  return { x: at.x, y: Math.min(at.y, y - half) };
}

/** The place in the dock that an app would get. */
export interface DockPlace {
  /** The app it comes in front of, or null for the end of those that are kept. */
  before: string | null;
  /** The middle of that place, between two icons. */
  x: number;
  y: number;
}

/**
 * The place in the dock at this point, or null when the point is not over the dock. Beyond its ends an icon's length still counts, and so does
 * everything between it and the edge of the display.
 */
export function placeInDock(dock: DockStrip | null, items: readonly DragItem[], sizes: DockLook, x: number, y: number): DockPlace | null {
  if (!dock) return null;
  const { edge, rect } = dock;
  const over = edge === 'left' ? x < rect.x + rect.width : edge === 'right' ? x >= rect.x : y >= rect.y;
  if (!over) return null;
  const upright = edge !== 'bottom';
  // As the dock lays itself out in its window, which is as long as the strip (`Dock.svelte`).
  const separators = items.map((item) => item.kind === 'separator');
  const g = dockGeometry({ ...sizes, size: fittingSize(separators, sizes, upright ? rect.height : rect.width) }, edge, LEAST_FITTED);
  const middle = { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 };
  const along = upright ? y - middle.y : x - middle.x;
  if (Math.abs(along) > restLength(separators, g) / 2 + g.pad + g.tile) return null;
  const place = landing(items, layoutDock(separators, g, null, 0).slots, g.gap, along);
  return place && { before: place.before, x: upright ? middle.x : middle.x + place.at, y: upright ? middle.y + place.at : middle.y };
}
