// The light on the rim of a sheet of glass, as a picture that `border-image` stretches to any size: made once for a radius and a scheme, and
// kept. The sums are in `optics.ts` (`rimPixels`); the glass of the shelf, the panels and the menus all take theirs from here.

import type { Scheme } from '../types';
import { LIGHT, clampRadius, rimPixels } from './optics';
import { page } from './page';

/** The light reaches this far in at most: further in than this, the picture behind is left alone by it. */
export const RIM_REACH = 16;

export interface Rim {
  url: string;
  /** The width of the border that carries it, in CSS pixels. */
  cap: number;
  /** The width of the corner in the picture, in its own pixels. */
  slice: number;
}

const rims = new Map<string, Rim>();

/** How many pixels of the picture go to a pixel of the page: whole numbers, 1 to 3, so that it is sharp on a display at 125 % or 150 % too. */
export const scaleOf = (devicePixelRatio: number) => Math.min(3, Math.max(1, Math.ceil(Number.isFinite(devicePixelRatio) ? devicePixelRatio - 1e-6 : 1)));

/**
 * The light for corners of this radius (at most `MAX_RADIUS`) on glass of this scheme (it needs more on light glass, or it would not be seen). `most`
 * is half the shorter side of the sheet: only a sheet that is no wider than the corners need gets a picture of its own, made for exactly that width.
 */
export function rimOf(radius: number, bevel: number, scheme: Scheme, scale: number, most = Number.POSITIVE_INFINITY): Rim {
  const r = clampRadius(radius);
  const reach = Math.min(bevel, RIM_REACH);
  const room = Math.floor(most) < Math.ceil(Math.max(r, reach) + 4) ? Math.max(1, Math.floor(most)) : Number.POSITIVE_INFINITY;
  const key = [r, reach, scheme, scale, room].join('|');
  const hit = rims.get(key);
  if (hit) return hit;
  const { pixels, size, cap } = rimPixels(r, reach, LIGHT[scheme], scale, room);
  const made = { url: page().picture(pixels, size, size), cap, slice: Math.round(cap * scale) };
  rims.set(key, made);
  // A page has a handful of radii; this is only here so that a window that is resized for a day does not collect one for every radius it had.
  if (rims.size > 24) rims.delete(rims.keys().next().value as string);
  return made;
}

/**
 * The two properties of the element that carries the light: a transparent border with the picture over it. `most` is half the shorter side of the
 * sheet: a border wider than that would make the element taller than the sheet (a pill of radius 31 on a shelf 63 high is 70 high with a border of
 * 35), and its light would be drawn below the glass. The corners of the picture are then drawn a little smaller instead.
 */
export const rimStyle = ({ url, cap, slice }: Rim, most = Number.POSITIVE_INFINITY): { border: string; borderImage: string } => {
  const width = Math.max(1, Math.min(cap, Math.floor(most)));
  return { border: `${width}px solid transparent`, borderImage: `url("${url}") ${slice} / ${width}px stretch` };
};

/** For tests: forget every picture. */
export function forgetRims(): void {
  rims.clear();
}
