// WCAG contrast arithmetic. Pure, so the colours in app.css can be pinned by a test and the
// Windows accent can be given a foreground that reads on it.

/** Red, green and blue as sRGB numbers, 0 to 255. */
export interface Rgb {
  r: number;
  g: number;
  b: number;
}

/** A colour with transparency: `a` is 0 (clear) to 1 (solid). */
export interface Colour extends Rgb {
  a: number;
}

/** The linear value of one sRGB channel, from 0..255 to 0..1. */
function channel(c: number): number {
  const s = c / 255;
  return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
}

/** WCAG relative luminance of a colour. */
export function luminanceOf(c: Rgb): number {
  return 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
}

/** WCAG relative luminance of "#rrggbb" (the "#" is optional). Null for anything else. */
export function luminance(hex: string): number | null {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!m) return null;
  return luminanceOf({ r: parseInt(m[1]!, 16), g: parseInt(m[2]!, 16), b: parseInt(m[3]!, 16) });
}

/** The WCAG contrast ratio of two relative luminances, 1 to 21, whichever way round they come. */
export const contrast = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);

/**
 * White when it reads at 4.5:1 or better on `hex` (so the common blues keep their white), otherwise black.
 * Black always passes where white fails: white under 4.5 means a luminance over 0.183, which black beats at 4.67.
 * Anything that is not "#rrggbb" gets white, which is what the surfaces draw without an accent.
 */
export function readableOn(hex: string): '#fff' | '#000' {
  const l = luminance(hex);
  return l === null || contrast(1, l) >= 4.5 ? '#fff' : '#000';
}

/**
 * Reads the colour notations app.css uses: "#rgb", "#rrggbb", "rgb(r g b)", "rgb(r g b / a)" and the
 * comma form "rgba(r, g, b, a)". Alpha may be a number or a percentage. Null for anything else.
 */
export function parseColour(text: string): Colour | null {
  const s = text.trim().toLowerCase();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/.exec(s);
  if (hex) {
    const h = hex[1]!.length === 3 ? [...hex[1]!].map((d) => d + d).join('') : hex[1]!;
    return { r: parseInt(h.slice(0, 2), 16), g: parseInt(h.slice(2, 4), 16), b: parseInt(h.slice(4, 6), 16), a: 1 };
  }
  const fn = /^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)\s*(?:[/,]\s*([\d.]+)(%?)\s*)?\)$/.exec(s);
  if (!fn) return null;
  const [r, g, b] = [Number(fn[1]), Number(fn[2]), Number(fn[3])];
  const a = fn[4] === undefined ? 1 : fn[5] ? Number(fn[4]) / 100 : Number(fn[4]);
  if (![r, g, b, a].every(Number.isFinite) || r > 255 || g > 255 || b > 255 || a > 1) return null;
  return { r, g, b, a };
}

/** What `top` looks like laid over the solid colour `bottom`: CSS source-over blending, on sRGB numbers as browsers do. */
export function over(top: Colour, bottom: Rgb): Rgb {
  const mix = (t: number, b: number) => t * top.a + b * (1 - top.a);
  return { r: mix(top.r, bottom.r), g: mix(top.g, bottom.g), b: mix(top.b, bottom.b) };
}

/** The contrast of text in `fg` (it may be translucent) drawn over the solid background `bg`. */
export function textContrast(fg: Colour, bg: Rgb): number {
  return contrast(luminanceOf(over(fg, bg)), luminanceOf(bg));
}
