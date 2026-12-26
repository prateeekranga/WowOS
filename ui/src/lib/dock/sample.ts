// What the sample on the page of the dock draws, and the four cards of the looks: the person's first icons on a shelf of the glass they have, laid
// out by the sums of the dock itself (`dockGeometry`, `layoutDock`), so that the sample can be wrong in nothing but its size. Pure, so that it is tried
// without a screen. `surfaces/settings/art/DockSample.svelte` draws it.

import type { DockItem, GlassStep, Pane, Scheme, Settings } from '../types';
import { schemeOfText } from '../settings/mini-of';
import { layoutDock, type DockLayout } from './layout';
import { dockGeometry, type DockGeometry, type DockLook } from './metrics';

/** The most items of the person's dock that the sample shows, separators included: more would only make the icons small. */
export const SAMPLE_ITEMS = 8;
/** The most items on a card of a look, where there is room for a handful. */
export const CARD_ITEMS = 3;
/**
 * Free room in the sample at both ends of the shelf and above the icons that grow, in the sample's own pixels. A card has more at the sides: the tick of
 * the chosen card lies on the corner of its picture (22 pixels wide), and the shelf of three icons stands clear of it.
 */
const SIDE = 18;
export const CARD_SIDE = 64;
const TOP = 14;

/** The settings of the dock that the sliders move while the thumb is on them, and the sample follows before they are written. */
export type Moving = Partial<Pick<DockLook, 'size' | 'magnifyScale' | 'magnifyReach' | 'edgeGap' | 'roundness' | 'spacing'>>;

/**
 * The glass of the shelf in the sample: the person's kind of glass, and the dock's own strength when it has one. The text colour is the one the person
 * asked for, and with `Automatic` it is the one of `theme`: what the core judged the picture under the real dock to be (`DockSample.svelte`).
 */
export function samplePane(appearance: Pick<Settings['appearance'], 'material' | 'glass' | 'text'>, dockGlass: Settings['dock']['glass'], theme: Scheme): Pane {
  const step: GlassStep = dockGlass === 'same' ? appearance.glass : dockGlass;
  return { scheme: schemeOfText(appearance.text, theme), material: appearance.material, step };
}

/** The items the sample shows: the first of the person's dock, with the separators that stand among them, and none at the end. */
export function sampleItems(items: readonly DockItem[], most: number): DockItem[] {
  const first = items.slice(0, most);
  while (first.length > 0 && first[first.length - 1]!.kind === 'separator') first.pop();
  return first;
}

export interface SamplePlan {
  geo: DockGeometry;
  layout: DockLayout;
  /** The size of the drawing at the scale of the real dock (CSS pixels), which the sample then makes smaller to fit its room. */
  width: number;
  height: number;
  /** How much smaller the drawing is made so that it fits: 1, or less. */
  scale: number;
  /** The index of the icon that the pointer is on, or null. */
  hovered: number | null;
}

/** The icon the pointer stands on in a sample that shows magnification: the third that is no separator, or the last there is. */
export function hoveredIcon(items: readonly DockItem[]): number | null {
  let seen = 0;
  let last: number | null = null;
  for (const [at, item] of items.entries()) {
    if (item.kind === 'separator') continue;
    last = at;
    if (++seen === 3) return at;
  }
  return last;
}

/**
 * Lays the dock out for a room of `room` pixels, at the scale of the real one, and says how much smaller it has to be drawn. The pointer is put on one
 * icon when `hover` says so and magnification is on: a sample that never shows the icons grow would say nothing of the sliders for it.
 */
export function samplePlan(items: readonly DockItem[], dock: DockLook, room: { width: number; height: number }, hover: boolean, side = SIDE): SamplePlan {
  const geo = dockGeometry(dock, 'bottom');
  const separators = items.map((item) => item.kind === 'separator');
  const hovered = hover && geo.maxScale > 1 ? hoveredIcon(items) : null;
  const at = hovered === null ? undefined : layoutDock(separators, geo, null, 0).slots[hovered];
  const layout = layoutDock(separators, geo, at ? at.start + at.length / 2 : null, 1);
  const half = Math.max(-layout.shelfStart, layout.shelfStart + layout.shelfLength) + side;
  const width = half * 2;
  const height = geo.edge + Math.max(geo.shelfHeight, geo.padBottom + Math.ceil(geo.tile * geo.maxScale)) + TOP;
  const scale = Math.max(0.05, Math.min(1, room.width / width, room.height / height));
  return { geo, layout, width, height, scale, hovered: at ? hovered : null };
}
