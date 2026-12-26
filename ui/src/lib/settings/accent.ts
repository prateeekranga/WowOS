// One accent colour for everything, made safe for each kind of glass. The colour in force (`state.appearance.accent`: one of WowOS's eight, Windows'
// own, or one taken from the wallpaper) can be any colour at all, and a menu row, a switch or a slider drawn in it has to stand out from the panel it
// lies on, and its text has to be readable. So there is one colour for dark glass and one for light glass: the chosen one mixed with white (dark glass)
// or with black (light glass) in small steps until it has 3:1 on the solid panel of that scheme, which is the contrast a mark or a control edge needs
// (WCAG 1.4.11), and the text on it is white or black, whichever reads at 4.5:1 (`readableOn`). A colour that is fine already is not touched: WowOS's
// own blue comes out as it is on both.
//
// `lib/taste.svelte.ts` puts the four results on the root element of every page, and `app.css` maps them by scheme. Nothing else reads this file.

import { contrast, luminanceOf, parseColour, readableOn, type Rgb } from '../contrast';

export type Scheme = 'dark' | 'light';

/** WowOS's own blue: the accent before anything is chosen, and what is used for a colour that cannot be read. `app.css` has it as its fallback. */
export const START_ACCENT = '#2a6fe0';

/** The solid panel of each scheme, which a mark has to stand out from. They are `--panel-solid` of `app.css` (a test holds them equal). */
export const PANEL_SOLID: Readonly<Record<Scheme, Rgb>> = {
  dark: { r: 38, g: 41, b: 49 },
  light: { r: 244, g: 245, b: 249 },
};

/** The contrast a mark or the edge of a control needs against what it lies on, and the contrast text needs against its ground. */
export const MARK_CONTRAST = 3;
export const TEXT_CONTRAST = 4.5;

/** How many steps lie between a colour and white or black: each is small, so that the colour changes only as much as it has to and keeps its hue. */
const STEPS = 50;

/** An accent as one scheme draws it: the colour as `#rrggbb`, and the colour of the text that stands on it. */
export interface Accent {
  colour: string;
  text: '#fff' | '#000';
}

/** The accent for dark glass and for light glass. */
export type Accents = Readonly<Record<Scheme, Accent>>;

const hex = (c: Rgb): string => `#${[c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;

/** The colour as red, green and blue, whatever notation it is in (`#rrggbb`, `#rgb`, `rgb(...)`); null for anything else. Any transparency is dropped. */
function rgbOf(colour: string): Rgb | null {
  const c = parseColour(colour);
  return c === null ? null : { r: Math.round(c.r), g: Math.round(c.g), b: Math.round(c.b) };
}

const mixed = (from: Rgb, to: number, amount: number): Rgb => ({
  r: Math.round(from.r + (to - from.r) * amount),
  g: Math.round(from.g + (to - from.g) * amount),
  b: Math.round(from.b + (to - from.b) * amount),
});

/**
 * The accent for one scheme of glass: `colour` itself when it stands out from the solid panel by 3:1, else the nearest step towards white (dark
 * glass) or black (light glass) that does. A colour that cannot be read is WowOS's blue (and treated the same way).
 */
export function accentFor(colour: string, scheme: Scheme): Accent {
  const start = rgbOf(colour) ?? rgbOf(START_ACCENT)!;
  const ground = luminanceOf(PANEL_SOLID[scheme]);
  const towards = scheme === 'dark' ? 255 : 0;
  let found = start;
  // The last step is white or black, which stand out from either panel by far more than 3:1, so the walk always finds a colour.
  for (let step = 1; step <= STEPS && contrast(luminanceOf(found), ground) < MARK_CONTRAST; step++) found = mixed(start, towards, step / STEPS);
  return { colour: hex(found), text: readableOn(hex(found)) };
}

/** The accent for both schemes. */
export function accentsFor(colour: string): Accents {
  return { dark: accentFor(colour, 'dark'), light: accentFor(colour, 'light') };
}
