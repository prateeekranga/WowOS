import { anyOf, mockDesigns } from '../mock/wallpaper';
import { isNow, type PaintAsk } from './paint';

// The stand-in's small pictures: real ones of the painter, cut down to a few kilobytes, which a server can have beside the pages as
// `walls/card-<design>-<palette>-<light|dark>-<n>.jpg`. They are neither in the repository nor part of the program's own pages (nothing here imports
// them, and the built files carry no picture); a stand-in opened anywhere that has no such folder shows the gradient of the colours instead.
//
// The painter was run for two seeds of each design, so a seed picks one of the two: Another One shows a different picture, though not a new one each time.
// The hue is not in them: a page that asks for one in the stand-in turns the colours itself (`WallPicture`, `turn`), which the real picture has no need of.
//
// What a display shows now (`/now/<n>`) is answered by the real core only while that display shows WowOS's picture. The stand-in knows nothing of the
// displays: the page asks only for a display that is WowOS's (a test holds it to that), and an ask that has no likeness has no picture here.

const SEEDS: Readonly<Record<string, readonly [number, number]>> = {
  haze: [3, 6],
  ridges: [1, 3],
  silk: [2, 4],
  paper: [2, 5],
  ribbons: [1, 2],
  night: [1, 2],
  shallows: [1, 4],
  sands: [1, 3],
};

/**
 * The address of the small picture for an ask, or an empty one where the stand-in has none (a design or set it does not have). What a display shows
 * while the design is `any` is the picture of the design that the stand-in takes for the seed (`anyOf`). A design that lacks the set asked for is
 * drawn in its first, as the painter does.
 */
export function mockPaintUrl(ask: PaintAsk): string {
  const like = isNow(ask) ? ask.likeness : ask;
  const design = like?.design === 'any' ? anyOf(like.seed) : like?.design;
  const seeds = design !== undefined && Object.hasOwn(SEEDS, design) ? SEEDS[design] : undefined;
  if (!like || !seeds) return '';
  const which = Number.isFinite(like.seed) ? Math.abs(Math.trunc(like.seed)) % 2 : 0;
  const sets = mockDesigns(true).find((one) => one.id === design)?.palettes ?? [];
  const palette = sets.some((set) => set.id === like.palette) ? like.palette : (sets[0]?.id ?? like.palette);
  return `walls/card-${design}-${palette}-${like.dark ? 'dark' : 'light'}-${seeds[which]}.jpg`;
}
