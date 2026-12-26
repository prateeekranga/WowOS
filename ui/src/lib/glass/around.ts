// The colour that lies around each place of a wallpaper, for dark glass over something very bright: a pale sun in an orange glow takes the colour of
// its glow, where scaling it down alone would leave a grey disc. The core does the same sums for the real glass (`glass_around.rs`, where the reasons
// stand, and `glass_steps.rs`), and the two must give the same whole numbers: `glass_around_cases.json` holds both to them.
//
// What lies around is some forty means along the longer side of a copy of the wallpaper, each smoothed with the ones beside it, and mixed evenly
// between them. A very bright pixel counts less in them than a dimmer one, or the sun would be a part of its own surroundings.

import { amongOf, greyOf, holdPixels, limitOf, type Hold } from './limit';

/** How many means there are along the longer side. */
const CELLS = 40;

/** The means of one picture: red, green, blue and the grey of the three for each, row by row. */
export interface Around {
  columns: number;
  rows: number;
  cells: Uint8Array;
}

/** The part of a picture that a cut shows, as shares of the picture from 0 to 1, with what lies around in the whole of it. */
export interface Part {
  around: Around;
  x: number;
  y: number;
  width: number;
  height: number;
}

/** How much a pixel counts in a mean, from 256 for one that is at most half as bright as white down to 31 for white. */
const weightOf = (r: number, g: number, b: number): number => 256 - ((Math.max(0, ((54 * r + 183 * g + 19 * b) >> 8) - 128) * 227) >> 7);

/** The means of a picture whose pixels are RGBA, as `getImageData` gives them. None for one without pixels. */
export function aroundOf(data: Uint8ClampedArray, width: number, height: number): Around | null {
  if (width <= 0 || height <= 0 || data.length < width * height * 4) return null;
  const [long, short] = [Math.max(width, height), Math.min(width, height)];
  const more = Math.min(CELLS, long);
  const fewer = Math.min(Math.max(Math.floor((2 * CELLS * short + long) / (2 * long)), 1), short);
  const [columns, rows] = width >= height ? [more, fewer] : [fewer, more];
  // Every pixel once: its colours by what it weighs, and what it weighs.
  const sums = new Float64Array(columns * rows * 4);
  for (let row = 0; row < rows; row++) {
    for (let y = Math.floor((row * height) / rows); y < Math.floor(((row + 1) * height) / rows); y++) {
      for (let column = 0; column < columns; column++) {
        const to = (row * columns + column) * 4;
        const end = (y * width + Math.floor(((column + 1) * width) / columns)) * 4;
        for (let at = (y * width + Math.floor((column * width) / columns)) * 4; at < end; at += 4) {
          const [r, g, b] = [data[at]!, data[at + 1]!, data[at + 2]!];
          const weight = weightOf(r, g, b);
          sums[to] = sums[to]! + r * weight;
          sums[to + 1] = sums[to + 1]! + g * weight;
          sums[to + 2] = sums[to + 2]! + b * weight;
          sums[to + 3] = sums[to + 3]! + weight;
        }
      }
    }
  }
  // Each with the ones beside it, 1 2 1 across and 1 2 1 down; past the edge lies the edge again.
  const cells = new Uint8Array(columns * rows * 4);
  for (let row = 0; row < rows; row++) {
    for (let column = 0; column < columns; column++) {
      const sum = [0, 0, 0, 0];
      for (const [y, down] of [[Math.max(row - 1, 0), 1], [row, 2], [Math.min(row + 1, rows - 1), 1]] as const) {
        for (const [x, across] of [[Math.max(column - 1, 0), 1], [column, 2], [Math.min(column + 1, columns - 1), 1]] as const) {
          for (let c = 0; c < 4; c++) sum[c] = sum[c]! + sums[(y * columns + x) * 4 + c]! * down * across;
        }
      }
      const weight = sum[3]!;
      const mean = (c: number) => Math.floor((sum[c]! + Math.floor(weight / 2)) / weight);
      const rgb = [mean(0), mean(1), mean(2)] as const;
      cells.set([...rgb, Math.round(greyOf(...rgb) * 255)], (row * columns + column) * 4);
    }
  }
  return { columns, rows, cells };
}

/** Where `count` pixels lie that divide a stretch of a side with this many cells: the first mean, the second, and how much of the second in 256ths. */
export function placesOf(start: number, length: number, count: number, cells: number): [first: number, second: number, share: number][] {
  return Array.from({ length: count }, (_, at) => {
    const place = Math.min(Math.max((start + ((at + 0.5) * length) / count) * cells - 0.5, 0), cells - 1);
    const first = Math.floor(place);
    return [first, Math.min(first + 1, cells - 1), Math.floor((place - first) * 256 + 0.5)];
  });
}

/** One row of means as they are at a row of the picture, in 256ths. */
export function rowOf({ columns, cells }: Around, [first, second, down]: readonly [number, number, number]): Float64Array {
  const [above, below] = [first * columns * 4, second * columns * 4];
  return Float64Array.from({ length: columns * 4 }, (_, at) => cells[above + at]! * (256 - down) + cells[below + at]! * down);
}

/** The colour around one column of such a row, one channel of it. */
export const at = (row: Float64Array, [first, second, across]: readonly [number, number, number], channel: number): number =>
  Math.floor((row[first * 4 + channel]! * (256 - across) + row[second * 4 + channel]! * across + 32768) / 65536);

/**
 * Holds a whole picture under the limit of its glass, in place, as `holdPixels` does, with the colours around the part of the wallpaper that it shows.
 * `data` is RGBA, `width` pixels wide. Light glass, and a glass without a hold, know nothing of what lies around.
 */
export function holdPixelsAmong(data: Uint8ClampedArray, width: number, hold: Hold, part: Part | null): void {
  const limit = limitOf(hold);
  if (limit === null || !part || hold.scheme === 'light' || limit <= 0 || width <= 0) return holdPixels(data, hold);
  const height = Math.floor(data.length / 4 / width);
  const across = placesOf(part.x, part.width, width, part.around.columns);
  const down = placesOf(part.y, part.height, height, part.around.rows);
  for (let y = 0; y < height; y++) {
    const row = rowOf(part.around, down[y]!);
    for (let x = 0; x < width; x++) {
      const [to, place] = [(y * width + x) * 4, across[x]!];
      const held = amongOf(limit, data[to]!, data[to + 1]!, data[to + 2]!, () => [at(row, place, 0), at(row, place, 1), at(row, place, 2), at(row, place, 3)]);
      if (held) data.set(held, to);
    }
  }
}
