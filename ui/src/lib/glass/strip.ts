// What a surface that lies on a strip of the wallpaper (the menu bar and the dock) draws, and when it may draw it. The core sends such a surface a picture
// with the pane it was cut for (scheme, material, step), and the surface shows what the message says and nothing else: a picture never stands with the
// tint or the text colour of another. A new picture takes a moment to be decoded, and the old one stays, with its own tint, until it is: `holdStrip`.

import type { GlassStrip, Pane } from '../types';
import { EDGES, type Edge } from './lens';
import { drawsLiquid, paneStyleText, tintOf, type Surface } from './steps';

/** How long a picture may take to be decoded. After that the surface stops waiting and draws its solid colour, which always reads. */
export const LOAD_MS = 2000;

/** What a surface draws for a strip. */
export interface Look {
  /** The pane that the attributes of the root and the tints come from. Its step is `solid` where the surface draws its solid colour: no sheet, no ring. */
  pane: Pane;
  /** The picture, or null where the surface draws its solid colour. */
  image: string | null;
  /** The colour that the core names for the solid surface (a maximised window under the bar); null: the theme's own. */
  colour: string | null;
  /** The surface draws its solid colour and no glass. */
  solid: boolean;
  /** Liquid glass is drawn: a sheet with the picture, its tint and its rim, in place of the picture, tint and hairline of the surface's own CSS. */
  sheet: boolean;
}

/** The look of a strip on a surface of this kind (`bar` or `shelf`). */
export function lookOf(strip: GlassStrip, surface: Surface): Look {
  const solid = strip.solid !== null || strip.image === null || strip.step === 'solid';
  const pane: Pane = { scheme: strip.scheme, material: strip.material, step: solid ? 'solid' : strip.step };
  return {
    pane,
    image: solid ? null : strip.image,
    colour: strip.solid,
    solid,
    // The sheet asks the same of its pane (`Liquid.svelte`: `active`), except for a Windows contrast theme, which the stylesheets of the surfaces handle.
    sheet: drawsLiquid(pane, solid ? null : strip.image) && tintOf(pane, surface) !== null,
  };
}

/**
 * The part of a menu bar's strip that is bent. Only its lower edge is an edge of glass, and the edge reaches `bevel` pixels in: above that the map is flat, and
 * the picture is the strip itself. A lens as large as the strip costs a filter as large as the strip (several pictures of it in the page's graphics memory), so
 * the lens is made for the lowest part only, and the rest of the strip is the plain picture.
 *
 * `shown` is how much of the strip's lower end the bent picture is drawn over (a few pixels more than the edge reaches, for its rounding). `reach` is the
 * height of the lens: `shown`, and above it what must be there and is not seen: the picture that a ray at the rim is taken from (`shift` pixels further in,
 * and a little more for the colour fringe), and the upper edge of the lens, which bends too and has to lie above what is shown (`bevel` pixels).
 */
export function bandOf(height: number, edge: Edge = EDGES.bar): { shown: number; reach: number } {
  const h = Math.max(0, Math.round(height));
  const shown = Math.max(0, Math.min(Math.ceil(edge.bevel) + 3, h - Math.ceil(edge.bevel)));
  const above = Math.max(Math.ceil(edge.shift * (1 + edge.fringe)) + 2, Math.ceil(edge.bevel) + 1);
  return { shown, reach: Math.min(h, shown + above) };
}

/**
 * The tints of the pane as the text of a `style` attribute, for the root of the surface. Frosted glass at the usual strength has none: its tints are those of
 * `app.css` (a test holds the two equal), which are what it has always drawn, and they are not written a second time.
 */
export function tintStyle(pane: Pane): string {
  return pane.material === 'frosted' && pane.step === 'standard' ? '' : paneStyleText(pane);
}

/** Resolves to true when the picture is decoded, to false when it cannot be or takes longer than `LOAD_MS`. Never rejects. */
export type Load = (url: string) => Promise<boolean>;

/** The browser's: an image of the address, decoded, so that the surface draws it from the cache and not after a gap. Where there are no images, at once. */
export const decoded: Load = (url) => {
  if (typeof Image === 'undefined') return Promise.resolve(true);
  return new Promise<boolean>((resolve) => {
    const timer = setTimeout(() => resolve(false), LOAD_MS);
    const done = (ok: boolean) => {
      clearTimeout(timer);
      resolve(ok);
    };
    const image = new Image();
    image.src = url;
    image.decode().then(
      () => done(true),
      () => done(false),
    );
  });
};

const same = (a: GlassStrip, b: GlassStrip) =>
  a.image === b.image && a.solid === b.solid && a.scheme === b.scheme && a.material === b.material && a.step === b.step;

/** Whether this strip has a picture that is not yet the one on show, so that it has to be loaded before it is drawn. */
const waits = (strip: GlassStrip, shown: GlassStrip) => strip.image !== null && strip.solid === null && strip.step !== 'solid' && strip.image !== shown.image;

export interface Held {
  /** The core sent this strip. */
  give(strip: GlassStrip): void;
  /** The surface goes: nothing is shown after this. */
  stop(): void;
}

/**
 * Calls `show` with the strip to draw: at once for a strip that needs no picture (solid, or the picture that is on show already), and for one with a new
 * picture when the picture is decoded. Until then the strip before stays on show, with its own scheme, material, step and tint. A strip is never shown
 * after a newer one: of two pictures that load at once the newer wins, and an older one that finishes first is shown only if nothing newer is. A picture
 * that cannot be decoded is shown as no picture, which is the solid surface: legible, and never the old tint over the wrong picture.
 */
export function holdStrip(first: GlassStrip, show: (strip: GlassStrip) => void, load: Load = decoded): Held {
  let shown = first;
  let given = 0;
  let shownAt = 0;
  let stopped = false;
  const put = (strip: GlassStrip, at: number) => {
    shownAt = at;
    if (same(strip, shown)) return;
    shown = strip;
    show(strip);
  };
  return {
    give(strip) {
      const at = ++given;
      const image = strip.image;
      if (image === null || !waits(strip, shown)) return put(strip, at);
      void load(image).then((ok) => {
        // Something newer is on show, or the surface has gone.
        if (stopped || at < shownAt) return;
        put(ok ? strip : { ...strip, image: null }, at);
      });
    },
    stop() {
      stopped = true;
    },
  };
}
