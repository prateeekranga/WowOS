// The App Grid in small, for the top of its page in Settings: where everything of the grid lies on the main display with what the person has
// chosen, as numbers for a drawing. It is worked out with the functions that the grid itself uses (`planOf`, `cellAt`), so that the picture shows
// what the grid will do, and not what a second set of sums would say.

import table from '../../../../crates/wowos-shell/src/glass_steps.json';
import { dockGeometry, reservedDepth } from '../dock/metrics';
import { isUpright } from '../dock/side';
import type { DisplayInfo, GridFrame, Rect, Settings } from '../types';
import { stripAt, type DockStrip } from './dock';
import { CELL_TOP, cellAt } from './layout';
import { planOf, type GridPlan } from './plan';

/** The display of a computer that has told us none: the stand-in's. */
const FALLBACK = { width: 1536, height: 960 };

/** One icon of the drawing, a square with rounded corners, and the line that stands for its name. */
export interface Cell {
  x: number;
  y: number;
  size: number;
  /** A folder is drawn with four small squares in it. */
  folder: boolean;
  /** Which colour of the palette, a number that goes on counting. */
  tint: number;
  name: Rect | null;
}

/** The dock: its shelf, and the icons on it. */
export interface Shelf {
  rect: Rect;
  radius: number;
  /** The icons stand alone, without a shelf under them (`dock.shelf`). */
  bare: boolean;
  icons: Rect[];
}

export interface Picture {
  /** The display in CSS pixels, which is the size of the page that the grid has. */
  width: number;
  height: number;
  plan: GridPlan;
  find: Rect;
  cells: Cell[];
  /** The middles of the dots below the icons: three pages, the first one the page that is shown. */
  dots: { x: number; y: number }[];
  /** The dock, or null where there is none in view (it is on another display, or the person keeps the grid clear of it). */
  shelf: Shelf | null;
  /** How dark the wallpaper is made at the top and at the bottom, from 0 to 1; null for a plain colour, which has nothing to darken. */
  dim: { top: number; bottom: number } | null;
}

/** The dock's own sizes, which the strip and the shelf are drawn from. */
function geometry(dock: Settings['dock']) {
  return dockGeometry(dock, dock.position);
}

/** The strip that the dock keeps for itself on this display, as the core reserves it: along its edge, in the part that is not the menu bar or the taskbar. */
export function stripOf(display: DisplayInfo, dock: Settings['dock']): DockStrip {
  const { bounds, work, scale } = display;
  const css = (length: number) => length / (scale > 0 ? scale : 1);
  const depth = reservedDepth(geometry(dock));
  const left = css(work.x - bounds.x);
  const top = css(work.y - bounds.y);
  const right = css(work.x + work.width - bounds.x);
  const bottom = css(work.y + work.height - bounds.y);
  const width = css(bounds.width);
  switch (dock.position) {
    case 'left':
      return stripAt({ x: left, y: top, width: depth, height: bottom - top }, width);
    case 'right':
      return stripAt({ x: right - depth, y: top, width: depth, height: bottom - top }, width);
    default:
      // A dock at the bottom is in the middle of the display, whatever stands at the sides of it.
      return stripAt({ x: 0, y: bottom - depth, width, height: depth }, width);
  }
}

/** The shelf of the dock with `count` icons on it, in the strip that it keeps. */
function shelfIn(strip: DockStrip, dock: Settings['dock'], count: number): Shelf | null {
  const g = geometry(dock);
  const along = g.pad * 2 + count * g.tile + (count - 1) * g.gap;
  const { rect, edge } = strip;
  const shelf: Rect = isUpright(edge)
    ? {
        x: edge === 'left' ? rect.x + g.edge : rect.x + rect.width - g.edge - g.shelfHeight,
        y: rect.y + (rect.height - along) / 2,
        width: g.shelfHeight,
        height: along,
      }
    : { x: rect.x + (rect.width - along) / 2, y: rect.y + rect.height - g.edge - g.shelfHeight, width: along, height: g.shelfHeight };
  const icons = Array.from({ length: count }, (_, i): Rect => {
    const at = g.pad + i * (g.tile + g.gap);
    return isUpright(edge)
      ? { x: shelf.x + g.padTop, y: shelf.y + at, width: g.tile, height: g.tile }
      : { x: shelf.x + at, y: shelf.y + g.padTop, width: g.tile, height: g.tile };
  });
  return { rect: shelf, radius: g.radius, bare: dock.shelf === 'none', icons };
}

/** The lengths of the lines that stand for names, as shares of the icon: not all the same, as names are not. */
const NAME_LENGTHS = [0.78, 0.6, 0.9, 0.68, 0.5, 0.84, 0.7];
/** The height of the line that stands for a name, and the room that a name has (`Board.svelte`), of which the line is in the middle. */
const NAME_HEIGHT = 7;
/** The space between an icon and its name (`.place` in `Board.svelte`), and between the last row and the dots. */
const NAME_GAP = 9;
const NAME_ROOM = 16;
const DOTS_BELOW = 21;
/** The place of the folder among the icons of a page, so that the picture has one. */
const FOLDER_AT = 6;
const DOCK_ICONS = 7;

/**
 * The picture of the grid on `display` with these settings. `frame` draws it as the other of the two frames, which is what the two cards of the
 * choice show: the same icons, as a whole screen and as a window in the middle.
 */
export function pictureOf(display: DisplayInfo | undefined, settings: Settings, frame: GridFrame = settings.appGrid.frame): Picture {
  const scale = display && display.scale > 0 ? display.scale : 1;
  const width = display ? Math.max(1, Math.round(display.bounds.width / scale)) : FALLBACK.width;
  const height = display ? Math.max(1, Math.round(display.bounds.height / scale)) : FALLBACK.height;
  const dock = display ? stripOf(display, settings.dock) : null;
  const plan = planOf(width, height, dock, { ...settings.appGrid, frame });
  const { lay } = plan;
  const { shape } = lay;

  const origin = { x: lay.centre - (shape.columns * shape.cellWidth) / 2, y: lay.top + (lay.deep - shape.rows * shape.cellHeight) / 2 };
  const cells = Array.from({ length: shape.perPage }, (_, i): Cell => {
    const at = cellAt(i, shape);
    const x = origin.x + at.x + (shape.cellWidth - shape.icon) / 2;
    const y = origin.y + at.y + CELL_TOP;
    const length = shape.icon * NAME_LENGTHS[i % NAME_LENGTHS.length]!;
    const nameY = y + shape.icon + NAME_GAP + (NAME_ROOM - NAME_HEIGHT) / 2;
    const name = shape.names ? { x: x + (shape.icon - length) / 2, y: nameY, width: length, height: NAME_HEIGHT } : null;
    return { x, y, size: shape.icon, folder: i === FOLDER_AT, tint: i, name };
  });

  const below = origin.y + shape.rows * shape.cellHeight + DOTS_BELOW;
  const dots = [-1, 0, 1].map((n) => ({ x: lay.centre + n * 24, y: below }));
  const find = { x: lay.centre - 130, y: lay.find, width: 260, height: 32 };
  const darkness = table.grid[settings.appGrid.darkness];
  return {
    width,
    height,
    plan,
    find,
    cells,
    dots,
    shelf: plan.dock ? shelfIn(plan.dock, settings.dock, DOCK_ICONS) : null,
    dim: settings.appGrid.background === 'plain' ? null : { top: darkness.top, bottom: darkness.bottom },
  };
}
