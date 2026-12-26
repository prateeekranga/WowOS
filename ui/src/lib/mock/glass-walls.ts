// What the stage can lay behind its glass instead of its own drawing, to see glass over the worst pictures a wallpaper can be: `?wall=<word>`.
// Seven made ones (the worst cases), and any other word is a picture of our own painter, `/walls/<word>.jpg`, laid as Windows lays `fill`. The stage
// imports this file and nothing else does: it must not reach the pages of the program.

import { seeded } from './glass';

/** The made ones. */
export const MADE = ['white', 'black', 'checks', 'busy', 'bright', 'dark', 'lines'] as const;
export type Made = (typeof MADE)[number];

/** What `?wall=` asks for: a made picture, or the name of a picture of the painter. */
export type Wall = { made: Made } | { picture: string };

/** The words that name a picture: letters, digits and dashes, so that no word can reach beyond the folder of the pictures. */
const WORD = /^[a-z0-9-]{1,64}$/i;

/** What an address (`location.search`) asks for, or null for the stage's own drawing: a missing word, one that is none of the above. */
export function wallAsked(search: string): Wall | null {
  const word = new URLSearchParams(search).get('wall');
  if (word === null) return null;
  const made = MADE.find((one) => one === word);
  if (made) return { made };
  return WORD.test(word) ? { picture: word } : null;
}

/** Where the picture of a word is served: by the shared server and by `look.sh`, which both serve the folder of the painter's pictures. */
export const wallUrl = (word: string): string => `/walls/${word}.jpg`;

/** The part of a picture and the place it goes to when it covers a surface of `width` by `height` without being stretched: `fill`, as Windows has it. */
export function fillOf(picture: { width: number; height: number }, width: number, height: number) {
  const scale = Math.max(width / picture.width, height / picture.height);
  const [sw, sh] = [width / scale, height / scale];
  return { sx: (picture.width - sw) / 2, sy: (picture.height - sh) / 2, sw, sh, dx: 0, dy: 0, dw: width, dh: height };
}

/** The little of a canvas that a made picture is drawn with, so that a test can draw on something that records what was asked. */
export type Painter = Pick<
  CanvasRenderingContext2D,
  'fillStyle' | 'fillRect' | 'beginPath' | 'moveTo' | 'lineTo' | 'closePath' | 'fill' | 'arc' | 'createLinearGradient'
>;

/** The checks: black and white squares of this many physical pixels, with hard edges. */
export const SQUARE = 24;
/** The grey of `bright` and of `dark`, and how far the soft gradient across them goes either side. */
export const BRIGHT = 235;
export const DARK = 25;
export const SOFTNESS = 8;
/** The lines: one pair of lines, black one pixel wide and white two, every `PITCH` pixels, both ways, over mid grey. */
export const PITCH = 14;
export const GROUND = 128;

const grey = (level: number): string => `rgb(${level} ${level} ${level})`;

/** The most shapes that `busy` has: more would take long on a large display, and the shapes already cover it several times over. */
export const MOST_SHAPES = 36_000;

/** Draws a made picture over the whole of `width` by `height` pixels, which are physical pixels: every edge falls on a whole one, and stays hard. */
export function paintMade(ctx: Painter, made: Made, width: number, height: number): void {
  const flat = (level: number) => {
    ctx.fillStyle = grey(level);
    ctx.fillRect(0, 0, width, height);
  };
  if (made === 'white') return flat(255);
  if (made === 'black') return flat(0);
  if (made === 'bright' || made === 'dark') {
    const level = made === 'bright' ? BRIGHT : DARK;
    const slope = ctx.createLinearGradient(0, 0, width, height);
    slope.addColorStop(0, grey(level - SOFTNESS));
    slope.addColorStop(1, grey(level + SOFTNESS));
    ctx.fillStyle = slope;
    return ctx.fillRect(0, 0, width, height);
  }
  if (made === 'checks') {
    flat(255);
    ctx.fillStyle = grey(0);
    for (let row = 0; row * SQUARE < height; row++) for (let at = row % 2; at * SQUARE < width; at += 2) ctx.fillRect(at * SQUARE, row * SQUARE, SQUARE, SQUARE);
    return;
  }
  if (made === 'lines') {
    flat(GROUND);
    for (const [along, thick, level] of [[0, 1, 0], [6, 2, 255]] as const) {
      ctx.fillStyle = grey(level);
      for (let at = along; at < width; at += PITCH) ctx.fillRect(at, 0, thick, height);
      for (let at = along; at < height; at += PITCH) ctx.fillRect(0, at, width, thick);
    }
    return;
  }
  // `busy`: many small shapes of both, over each other, so that nowhere is a quiet patch.
  flat(255);
  const next = seeded(0x0be1);
  const shapes = Math.min(MOST_SHAPES, Math.ceil((width * height) / 70));
  for (let one = 0; one < shapes; one++) {
    ctx.fillStyle = next() < 0.5 ? grey(0) : grey(255);
    const [x, y, size] = [next() * width, next() * height, 4 + next() * 22];
    const kind = next();
    if (kind < 0.4) {
      ctx.fillRect(Math.round(x), Math.round(y), Math.round(size), Math.round(size * (0.4 + next())));
    } else if (kind < 0.75) {
      ctx.beginPath();
      ctx.arc(x, y, size / 2, 0, Math.PI * 2);
      ctx.fill();
    } else {
      ctx.beginPath();
      ctx.moveTo(x, y);
      ctx.lineTo(x + size, y + next() * size);
      ctx.lineTo(x + next() * size, y + size);
      ctx.closePath();
      ctx.fill();
    }
  }
}
