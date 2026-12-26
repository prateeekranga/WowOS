// The addresses of the small pictures that the Wallpaper page shows: a design in a set of colours as the settings would draw it, and what a
// display shows now. The core answers them in the scheme `paint`, for the Settings window only (`src-tauri/src/wallpapers.rs`, `ask_of`).

/** The longest side of a small picture; the core cuts a larger ask down to it. */
export const MOST_PIXELS = 640;

/** A design in a set of colours, light or dark, from a seed, turned round the wheel of colours by `hue` degrees (-180 to 180; none is 0), in `width` by `height` pixels. */
export interface DesignAsk {
  design: string;
  palette: string;
  dark: boolean;
  seed: number;
  width: number;
  height: number;
  hue?: number;
}

/**
 * What a display shows now, by its place in the list the core gave (`wallpaper_info().displays`), in `width` by `height` pixels. The core answers
 * only while the picture is WowOS's. `likeness` is for the stand-in, which has no display to look at: what it draws instead. The real address
 * never carries it.
 */
export interface NowAsk {
  now: number;
  width: number;
  height: number;
  likeness?: DesignAsk;
}

export type PaintAsk = DesignAsk | NowAsk;

export const isNow = (ask: PaintAsk): ask is NowAsk => 'now' in ask;

/** A whole number from `least` to `most`; a number that is none is the least. */
const within = (value: number, least: number, most: number): number => (Number.isFinite(value) ? Math.min(most, Math.max(least, Math.round(value))) : least);

/**
 * The address of a small picture, built by hand. Never with `convertFileSrc`: it writes every `/` as `%2F`, and the core splits the raw path and
 * decodes nothing, so every picture would be missing in the program while the stand-in looked right.
 *
 *   http://paint.localhost/<design>/<palette>/<light|dark>/<seed>?w=<w>&h=<h>&hue=<hue>
 *   http://paint.localhost/now/<display>?w=<w>&h=<h>
 *
 * Both sizes are needed and at most 640. `again` is a number that makes the engine ask afresh for an address it has had before (the picture on a
 * display is not kept, and changes under the same address); the core ignores it.
 */
export function paintAddress(ask: PaintAsk, again?: number): string {
  const size = `w=${within(ask.width, 1, MOST_PIXELS)}&h=${within(ask.height, 1, MOST_PIXELS)}`;
  const tail = again === undefined ? '' : `&v=${within(again, 0, Number.MAX_SAFE_INTEGER)}`;
  const base = 'http://paint.localhost';
  if (isNow(ask)) return `${base}/now/${within(ask.now, 0, 255)}?${size}${tail}`;
  const word = (text: string) => encodeURIComponent(text);
  const path = `${word(ask.design)}/${word(ask.palette)}/${ask.dark ? 'dark' : 'light'}/${within(ask.seed, 1, 1_000_000)}`;
  return `${base}/${path}?${size}&hue=${within(ask.hue ?? 0, -180, 180)}${tail}`;
}
