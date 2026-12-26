// The sums of the liquid glass, apart from the page: how far a ray is bent by a rounded edge, how far a point is from the edge and where the edge
// lies, the map that tells the filter how far to move each pixel, the light that lies along the rim, and how the map is cut in parts that are drawn
// once and stretched. `lens.ts` puts the results on the page.

/** How the glass bends light: the height of its curve, a base thickness, and the index of refraction (1.5 is glass). */
export interface Optics {
  depth: number;
  base: number;
  index: number;
}
export const OPTICS: Optics = { depth: 1, base: 1.15, index: 1.5 };

/** How far a ray that comes straight down is moved by a rounded edge: `t` runs from the rim (0) to where the glass is flat (1). Zero from 1 on. */
export function bend(t: number, { depth, base, index }: Optics = OPTICS): number {
  if (!(t < 1)) return 0;
  // A rim cannot be a step: the curve is read from just inside it, where the slope is finite.
  const u = 1 - Math.max(t, 0.012);
  const inner = 1 - u ** 4;
  const height = inner ** 0.25;
  const slope = (u ** 3 / inner ** 0.75) * depth;
  const into = Math.atan(slope);
  const inside = Math.asin(Math.sin(into) / index);
  return (height * depth + base) * Math.tan(into - inside);
}

/** `bend` as a share of its greatest value, read from a table of 257 steps so that it costs nothing per pixel. */
export function curveOf(optics: Optics = OPTICS): (t: number) => number {
  const most = bend(0, optics);
  const table = Float64Array.from({ length: 257 }, (_, i) => bend(i / 256, optics) / most);
  return (t) => {
    const at = Math.min(1, Math.max(0, t)) * 256;
    const i = Math.min(255, Math.floor(at));
    return table[i]! + (table[i + 1]! - table[i]!) * (at - i);
  };
}

/**
 * The roundest corner that a map or a rim is made for. A pill on a wide box has a radius of half its height, and a style can say 9999px: the sums of
 * a corner grow with the square of its radius, so a radius of that size would freeze the page for seconds. Corners that round are made as 64.
 */
export const MAX_RADIUS = 64;

/** A radius that can be made: not less than nothing (a number that is none is nothing), and not more than `MAX_RADIUS`. */
export const clampRadius = (r: number) => Math.min(MAX_RADIUS, Math.max(0, Number.isNaN(r) ? 0 : r));

/** How round the lines of equal depth stay inside a corner of radius `r`: never sharper than this, or the light would crease along the diagonal. */
export const softOf = (r: number, bevel: number) => Math.min(r, bevel * 0.9);

/**
 * How far from each side of a map the corners reach. A line of equal depth `d` has its corner arc end at `d + max(r - d, soft)` from the side, which
 * is never more than `max(r, bevel + soft)` for the depths inside the bevel; one more pixel for the rounding. Beyond that the map depends on the
 * distance to the nearest side only, so one line of it can be stretched to any length without a difference.
 */
export const capOf = (r: number, bevel: number) => Math.ceil(Math.max(r, bevel + softOf(r, bevel))) + 1;

/** A point's depth inside the edge (the distance to the nearest part of it) and the direction towards that part, a unit vector or zero. */
export interface Depth {
  d: number;
  nx: number;
  ny: number;
}

/**
 * Where a point is in a rounded rectangle of half sizes `hw` and `hh`, the point given from the middle: how deep inside the edge (0 on it), and
 * which way the edge lies. The lines of equal depth are rectangles with a corner radius of `r - d`, but never less than `soft`.
 * `reach` is how deep anything is looked for: the depth is found by halving 14 times, from there, so that the same point of an edge has the same
 * depth whatever the size of the rectangle is. A point deeper than `reach` has a depth of about `reach`.
 */
export function depthAt(
  px: number,
  py: number,
  hw: number,
  hh: number,
  r: number,
  soft: number,
  into: Depth = { d: 0, nx: 0, ny: 0 },
  reach = Number.POSITIVE_INFINITY,
): Depth {
  const x = Math.abs(px);
  const y = Math.abs(py);
  const radiusAt = (d: number) => Math.min(Math.max(r - d, soft), hw - d, hh - d);
  // Negative inside the rectangle that lies `d` inside the edge, and positive outside it.
  const outside = (d: number) => {
    const radius = radiusAt(d);
    const qx = x - (hw - d - radius);
    const qy = y - (hh - d - radius);
    return Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - radius;
  };
  let low = 0;
  if (outside(0) < 0) {
    let high = Math.min(hw, hh, reach + 1);
    for (let i = 0; i < 14; i++) {
      const mid = (low + high) / 2;
      if (outside(mid) < 0) low = mid;
      else high = mid;
    }
  }
  const radius = radiusAt(low);
  const qx = Math.max(x - (hw - low - radius), 0);
  const qy = Math.max(y - (hh - low - radius), 0);
  const l = Math.hypot(qx, qy) || 1;
  into.d = low;
  into.nx = (qx / l) * Math.sign(px);
  into.ny = (qy / l) * Math.sign(py);
  return into;
}

/**
 * The map of a pane of `w` by `h` pixels, as RGBA: red is how far the picture is taken from along x, green along y, and the middle of the scale (128)
 * is none. The picture is taken from further IN, so that the rim shows what lies behind a little further inside, bent.
 */
export function mapPixels(w: number, h: number, r: number, bevel: number, optics: Optics = OPTICS): Uint8ClampedArray {
  const out = new Uint8ClampedArray(w * h * 4);
  const curve = curveOf(optics);
  const soft = softOf(r, bevel);
  const depth: Depth = { d: 0, nx: 0, ny: 0 };
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const px = x + 0.5 - w / 2;
      const py = y + 0.5 - h / 2;
      let shiftX = 0;
      let shiftY = 0;
      if (Math.min(w / 2 - Math.abs(px), h / 2 - Math.abs(py)) < bevel) {
        depthAt(px, py, w / 2, h / 2, r, soft, depth, bevel);
        const s = curve(depth.d / bevel);
        shiftX = -depth.nx * s;
        shiftY = -depth.ny * s;
      }
      const at = (y * w + x) * 4;
      out[at] = Math.round(127.5 + shiftX * 127);
      out[at + 1] = Math.round(127.5 + shiftY * 127);
      out[at + 2] = 128;
      out[at + 3] = 255;
    }
  }
  return out;
}

/** The value that the map has where the glass is flat. */
export const NEUTRAL = 128;

// ---- the map in parts ------------------------------------------------------------------------------------------------

/** A part of a map along one side: where it is cut from in the picture that was drawn, and where it goes. */
export interface Span {
  from: number;
  to: number;
  size: number;
  /** The size it is drawn at: more than `size` where the part is stretched. */
  length: number;
}

/**
 * How one side of a map of `length` is cut. Up to 2 * cap + 1 it is drawn whole, for that length. Beyond that two ends of `cap` are drawn once and
 * the one line between them is stretched (and reaches one pixel under each end, so that no seam can show).
 */
export function cutOf(length: number, cap: number): { whole: boolean; spans: Span[] } {
  // A whole side is a picture of whole pixels, drawn at the exact length (which a page can give in fractions of a pixel).
  if (length <= 2 * cap + 1) return { whole: true, spans: [{ from: 0, to: 0, size: Math.max(1, Math.round(length)), length }] };
  return {
    whole: false,
    spans: [
      { from: 0, to: 0, size: cap, length: cap },
      { from: cap, to: cap - 1, size: 1, length: length - 2 * cap + 2 },
      { from: cap + 1, to: length - cap, size: cap, length: cap },
    ],
  };
}

/** One picture of the parts: a piece of the drawn map and where it lies in the whole, in pixels. */
export interface Cell {
  sx: number;
  sy: number;
  sw: number;
  sh: number;
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * The map of `w` by `h` as it is drawn: the size of the picture that is drawn, and the cells that are cut from it. The flat middle has none.
 * The cells come in the order they are laid in: the stretched ones first, so that the unstretched ones lie over their ends.
 */
export function partsOf(w: number, h: number, cap: number): { width: number; height: number; cells: Cell[] } {
  const xs = cutOf(w, cap);
  const ys = cutOf(h, cap);
  const cells: { cell: Cell; stretched: number }[] = [];
  xs.spans.forEach((a, i) =>
    ys.spans.forEach((b, j) => {
      const across = !xs.whole && i === 1;
      const down = !ys.whole && j === 1;
      if (across && down) return;
      const cell = { sx: a.from, sy: b.from, sw: a.size, sh: b.size, x: a.to, y: b.to, w: a.length, h: b.length };
      cells.push({ cell, stretched: Number(across) + Number(down) });
    }),
  );
  cells.sort((p, q) => q.stretched - p.stretched);
  return {
    width: xs.whole ? Math.max(1, Math.round(w)) : 2 * cap + 1,
    height: ys.whole ? Math.max(1, Math.round(h)) : 2 * cap + 1,
    cells: cells.map((c) => c.cell),
  };
}

/**
 * The map that the parts make, put together the way the page puts them together, a stretched part showing its one line over and over: for
 * comparison with the map drawn whole. Where the glass is flat the map is `NEUTRAL`.
 */
export function assembleMap(w: number, h: number, r: number, bevel: number, optics: Optics = OPTICS): Uint8ClampedArray {
  const cap = capOf(r, bevel);
  const { width, height, cells } = partsOf(w, h, cap);
  const tile = mapPixels(width, height, r, bevel, optics);
  const out = new Uint8ClampedArray(w * h * 4);
  for (let i = 0; i < w * h; i++) out.set([NEUTRAL, NEUTRAL, NEUTRAL, 255], i * 4);
  for (const c of cells)
    for (let y = 0; y < c.h; y++)
      for (let x = 0; x < c.w; x++) {
        // A part that is drawn at its own size is copied; a stretched one is the same line at every position.
        const sx = c.sx + (c.sw === c.w ? x : Math.min(c.sw - 1, Math.floor((x * c.sw) / c.w)));
        const sy = c.sy + (c.sh === c.h ? y : Math.min(c.sh - 1, Math.floor((y * c.sh) / c.h)));
        const from = (sy * width + sx) * 4;
        out.set(tile.subarray(from, from + 4), ((c.y + y) * w + c.x + x) * 4);
      }
  return out;
}

// ---- the light on the rim --------------------------------------------------------------------------------------------

/** How the light on the rim is made: the bright line, the soft band inside it, and the shade where the glass bends away. */
export interface Light {
  line: number;
  band: number;
  shade: number;
}
/** The light for each scheme. On light glass the rim needs more, or it would not be seen. */
export const LIGHT: Record<'dark' | 'light', Light> = {
  dark: { line: 0.8, band: 0.17, shade: 0.16 },
  light: { line: 1.25, band: 0.5, shade: 0.05 },
};

/**
 * The light on the same edge as a small picture that `border-image` stretches to any size: a bright line along the rim, brightest towards the light at
 * the top left and where it leaves again at the bottom right, a soft band inside it, and a little shade where the glass bends away. `cap` is how far
 * the corners reach; everything between them only repeats itself. `scale` is how many pixels of the picture go to a pixel of the page. `most` is the
 * widest cap that the sheet has room for (half its shorter side): a pill needs no more than its radius, and the picture is then made for that exactly.
 */
export function rimPixels(
  r: number,
  bevel: number,
  { line, band, shade }: Light,
  scale: number,
  most = Number.POSITIVE_INFINITY,
): { pixels: Uint8ClampedArray; size: number; cap: number } {
  const cap = Math.max(1, Math.min(Math.ceil(Math.max(r, bevel) + 4), Math.floor(most)));
  const side = 2 * cap + 2;
  const size = Math.round(side * scale);
  const pixels = new Uint8ClampedArray(size * size * 4);
  const soft = softOf(r, bevel);
  const depth: Depth = { d: 0, nx: 0, ny: 0 };
  const inside = (x: number, y: number) => {
    const qx = Math.abs(x) - (side / 2 - r);
    const qy = Math.abs(y) - (side / 2 - r);
    return r - Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) - Math.min(Math.max(qx, qy), 0);
  };
  for (let j = 0; j < size; j++) {
    for (let i = 0; i < size; i++) {
      const px = (i + 0.5) / scale - side / 2;
      const py = (j + 0.5) / scale - side / 2;
      const cover = Math.min(1, Math.max(0, inside(px, py) * scale + 0.5));
      if (!cover) continue;
      depthAt(px, py, side / 2, side / 2, r, soft, depth, bevel);
      if (depth.d >= bevel) continue;
      const t = depth.d / bevel;
      const towards = depth.nx * -0.6 + depth.ny * -0.8;
      const facing = Math.abs(towards) ** 1.5 * (towards > 0 ? 1 : 0.7);
      const rim = Math.exp(-((depth.d / 0.95) ** 2)) * (0.2 + 0.8 * facing);
      const haze = (1 - t) ** 2.4 * (0.35 + 0.65 * facing);
      const white = Math.min(1, rim * line + haze * band);
      const black = Math.exp(-(((t - 0.3) / 0.22) ** 2)) * (1 - facing) * shade * (1 - rim);
      const alpha = (white + black * (1 - white)) * cover;
      const at = (j * size + i) * 4;
      pixels[at] = pixels[at + 1] = pixels[at + 2] = alpha ? (white / (white + black * (1 - white))) * 255 : 0;
      pixels[at + 3] = alpha * 255;
    }
  }
  return { pixels, size, cap };
}
