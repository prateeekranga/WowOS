// The limit that keeps text readable on clear glass, for the pixels of the browser stage. The core holds the picture of every strip and backdrop at
// the same limit as it cuts it (`glass_steps.rs`), and the two must give the same whole numbers: `glass_limit_cases.json` holds both to them.
//
// Glass is a tint laid over the picture: finished = alpha * tint + (1 - alpha) * picture. The step says how bright the finished glass may be (`hold`,
// a grey from 0 to 255); the picture is held to what that leaves for it:
//
//   limit = (hold - alpha * grey of the tint) / (1 - alpha) / 255
//
// where the grey of the tint is its red, green and blue added with the weights of WCAG luminance (dark glass) or of luma (light glass), as
// numbers from 0 to 255 as they are written, not linearised.
//
// Dark glass has light text, so what is too bright is scaled down. A pixel is "above the limit" when the grey that has its WCAG luminance
// (`have`, the luminance written as sRGB) is above `limit`. It is scaled by limit / have, and rounded DOWN, in each channel.
// Light glass has dark text, so what is too dark is mixed with white. A pixel is below the limit when its luma is. It is mixed with white by
// part = (limit - luma) / (1 - luma), so that its luma becomes the limit, and rounded UP in each channel (less a billionth, so that a
// number that is whole stays whole). A pixel that is not beyond the limit is not touched at all.
//
// Where the colour around a pixel is known (`around.ts`), a pixel of dark glass that is above the limit takes its colour from there first
// (`amongOf`): the sums are written out at the top of `glass_steps.rs`, and `glass_around_cases.json` holds both languages to them.

import type { Pane, Scheme } from '../types';
import { holdOf, tintOf, type Rgb, type Surface } from './steps';

/** What the limit is made from: the scheme of the text, the tint with its strength, and the grey the finished glass is held at. */
export interface Hold {
  scheme: Scheme;
  tint: Rgb;
  alpha: number;
  hold: number;
}

/** The weights of WCAG relative luminance, and of luma. */
const WCAG = [0.2126, 0.7152, 0.0722] as const;
const LUMA = [0.299, 0.587, 0.114] as const;

/** The linear value of each sRGB number from 0 to 255. */
const LINEAR = Float64Array.from({ length: 256 }, (_, c) => {
  const s = c / 255;
  return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
});

/** A linear luminance written as sRGB again, from 0 to 1. */
const encode = (y: number) => (y <= 0.0031308 ? y * 12.92 : 1.055 * y ** (1 / 2.4) - 0.055);

/** The grey, from 0 to 1, that has the WCAG luminance of a colour in whole numbers from 0 to 255. */
export const greyOf = (r: number, g: number, b: number): number => encode(WCAG[0] * LINEAR[r]! + WCAG[1] * LINEAR[g]! + WCAG[2] * LINEAR[b]!);

/** The number that the power of sRGB is taken of is so much larger than the grey, times 1.055. */
const TOE = 0.055;

/** The limit for the picture, from 0 to 1, or null when it is none (the glass cannot get beyond its hold, or it is not held). */
export function limitOf({ scheme, tint, alpha, hold }: Hold): number | null {
  if (!(alpha >= 0 && alpha < 1) || !Number.isFinite(hold)) return null;
  const weights = scheme === 'dark' ? WCAG : LUMA;
  const grey = tint[0] * weights[0] + tint[1] * weights[1] + tint[2] * weights[2];
  const limit = (hold - alpha * grey) / (1 - alpha) / 255;
  return scheme === 'dark' ? (limit >= 1 ? null : Math.max(limit, 0)) : limit <= 0 ? null : Math.min(limit, 1);
}

/** What the core holds for this pane on this surface, or null when the glass is not held (frosted standard and denser, solid). */
export function holdFor(pane: Pane, surface: Surface): Hold | null {
  const tint = tintOf(pane, surface);
  const hold = holdOf(pane, surface);
  return tint && hold !== null ? { scheme: pane.scheme, tint: tint.rgb, alpha: tint.alpha, hold } : null;
}

/** One pixel under the limit of dark glass. */
function darken(limit: number, r: number, g: number, b: number, out: Uint8ClampedArray | number[], at: number): void {
  const have = greyOf(r, g, b);
  if (have <= limit) {
    out[at] = r;
    out[at + 1] = g;
    out[at + 2] = b;
    return;
  }
  const k = limit / have;
  out[at] = Math.floor(r * k);
  out[at + 1] = Math.floor(g * k);
  out[at + 2] = Math.floor(b * k);
}

/**
 * One pixel of dark glass where it is known what lies around it: red, green, blue and their grey, all from 0 to 255. Null when it is not above the
 * limit, which has to be more than 0; only then is `around` asked.
 */
export function amongOf(limit: number, r: number, g: number, b: number, around: () => readonly [number, number, number, number]): [number, number, number] | null {
  const have = greyOf(r, g, b);
  if (have <= limit) return null;
  const near = around();
  const over = have / limit - 1;
  const lies = near[3] / 255 / limit;
  const part = Math.min(4 * over, 1) * Math.min(lies, 1);
  const mixed = [r + (near[0] - r) * part, g + (near[1] - g) * part, b + (near[2] - b) * part];
  const top = Math.max(...mixed);
  const deep = Math.min(over, Math.max(lies - 1, 0), 2) / 2;
  const rich = mixed.map((c) => c * (1 - deep * (1 - c / top)));
  const k = (limit + TOE) / (greyOf(Math.floor(rich[0]! + 0.5), Math.floor(rich[1]! + 0.5), Math.floor(rich[2]! + 0.5)) + TOE);
  const held = rich.map((c) => Math.floor(Math.min(255, Math.max(0, (c + 255 * TOE) * k - 255 * TOE))));
  const out: [number, number, number] = [0, 0, 0];
  darken(limit, held[0]!, held[1]!, held[2]!, out, 0);
  return out;
}

/** One pixel under the limit of light glass. */
function lighten(limit: number, r: number, g: number, b: number, out: Uint8ClampedArray | number[], at: number): void {
  const luma = (LUMA[0] * r + LUMA[1] * g + LUMA[2] * b) / 255;
  if (luma >= limit) {
    out[at] = r;
    out[at + 1] = g;
    out[at + 2] = b;
    return;
  }
  const part = (limit - luma) / Math.max(1 - luma, 1e-9);
  out[at] = Math.min(255, Math.ceil(r + (255 - r) * part - 1e-9));
  out[at + 1] = Math.min(255, Math.ceil(g + (255 - g) * part - 1e-9));
  out[at + 2] = Math.min(255, Math.ceil(b + (255 - b) * part - 1e-9));
}

/** One pixel of the picture as the glass holds it. Numbers that are not whole, or lie outside 0 to 255, are taken as the nearest pixel value. */
export function holdPixel(hold: Hold, pixel: readonly [number, number, number]): [number, number, number] {
  const limit = limitOf(hold);
  const c = pixel.map((v) => (Number.isFinite(v) ? Math.min(255, Math.max(0, Math.round(v))) : 0));
  const out: number[] = [0, 0, 0];
  if (limit === null) return [c[0]!, c[1]!, c[2]!];
  (hold.scheme === 'dark' ? darken : lighten)(limit, c[0]!, c[1]!, c[2]!, out, 0);
  return [out[0]!, out[1]!, out[2]!];
}

/** The same where it is known what lies around the pixel. Light glass, and a glass without a hold, know nothing of it. */
export function holdPixelAmong(hold: Hold, pixel: readonly [number, number, number], around: readonly [number, number, number, number]): [number, number, number] {
  const limit = limitOf(hold);
  if (limit === null || limit <= 0 || hold.scheme === 'light') return holdPixel(hold, pixel);
  return amongOf(limit, ...pixel, () => around) ?? [...pixel];
}

/**
 * The same for a whole picture, in place: `data` is RGBA as `getImageData` gives it (or RGB with `channels` 3). The stage holds the picture
 * of its glass with it before it draws it, as the core does for the picture of the real one.
 */
export function holdPixels(data: Uint8ClampedArray, hold: Hold, channels: 3 | 4 = 4): void {
  const limit = limitOf(hold);
  if (limit === null) return;
  const one = hold.scheme === 'dark' ? darken : lighten;
  for (let at = 0; at + 2 < data.length; at += channels) one(limit, data[at]!, data[at + 1]!, data[at + 2]!, data, at);
}
