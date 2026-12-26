// The ready-made styles of the page Appearance: six cards that each set the same fixed list of settings together, so that a person gets a whole look
// in one click and the style before it leaves nothing behind. A style names only what it wants to be different; everything else on the list is the
// usual value of the table, which is what `As It Comes` is (the table is the only place that says what that is).
//
// Not on the list are the position of the dock, its apps, the keys, the network, the web address and what starts with Windows, which are the person's
// own and no style's to change. With the tick `Also change the wallpaper` a style also sets the five names of the wallpaper; a style that has no picture
// of its own (Large) leaves the wallpaper alone even then.
//
// Pure, so that a test can try every style against the table without a screen. The page that draws the cards and writes the change is
// `surfaces/settings/pages/Appearance.svelte`; it writes the list through `change_settings` with `undo: 'style'`, which keeps the first value that a
// run of styles found, so that one Undo goes back to what there was before the first of them.

import type { StringKey } from '../strings';
import type { Settings, WallpaperDesign, WallpaperPalette, WallpaperScheme } from '../types';
import type { Change } from './change.svelte';
import { entryOf, valueOf } from './table';

/** The styles, in the order of their cards. */
export const STYLE_NAMES = ['asItComes', 'clearDay', 'ink', 'paper', 'quiet', 'large'] as const;
export type StyleName = (typeof STYLE_NAMES)[number];

/** The name of each style on its card, and what a screen reader says of the card: texts of the Settings window (`strings/en/styles.ts`). */
export const NAME_OF: Readonly<Record<StyleName, StringKey>> = {
  asItComes: 'settings.style.asItComes',
  clearDay: 'settings.style.clearDay',
  ink: 'settings.style.ink',
  paper: 'settings.style.paper',
  quiet: 'settings.style.quiet',
  large: 'settings.style.large',
};
export const SAY_OF: Readonly<Record<StyleName, StringKey>> = {
  asItComes: 'settings.style.asItComes.say',
  clearDay: 'settings.style.clearDay.say',
  ink: 'settings.style.ink.say',
  paper: 'settings.style.paper.say',
  quiet: 'settings.style.quiet.say',
  large: 'settings.style.large.say',
};

/** The settings that every style sets, in the order the contract lists them. */
export const LISTED = [
  'appearance.material',
  'appearance.glass',
  'appearance.accent',
  'appearance.text',
  'bar.glass',
  'bar.look',
  'bar.height',
  'hub.look',
  'dock.glass',
  'dock.shelf',
  'dock.edgeGap',
  'dock.roundness',
  'dock.spacing',
  'dock.size',
  'dock.magnify',
  'dock.magnifyScale',
  'dock.magnifyReach',
  'dock.mark',
  'dock.showRunningDots',
  'dock.markColor',
  'dock.autoHide',
] as const;
export type Listed = (typeof LISTED)[number];

/** What the tick `Also change the wallpaper` adds: the source, the design, the colours, the scheme and the turn of the colours. */
export const WALLPAPER_LISTED = ['wallpaper.source', 'wallpaper.design', 'wallpaper.palette', 'wallpaper.scheme', 'wallpaper.hue'] as const;

/** The picture of a style: drawn by WowOS in this design and these colours, or (`windows`) left to Windows, which is what As It Comes means by it. */
export interface Picture {
  source: 'windows' | 'drawn';
  design: WallpaperDesign;
  palette: WallpaperPalette;
  scheme: WallpaperScheme;
}

interface Style {
  /** What the style wants other than the usual, by name. */
  own: Partial<Record<Listed, string | number | boolean>>;
  /** Its wallpaper, or none: the wallpaper is then left as it is, tick or no tick. */
  picture: Picture | null;
}

const drawn = (design: WallpaperDesign, palette: WallpaperPalette, scheme: WallpaperScheme): Picture => ({ source: 'drawn', design, palette, scheme });

/**
 * The six styles. Clear Day is clear glass, a rounded bar and the dock as the Capsule look has it (the Capsule stands at thin, which the dock's cards
 * say as well). Ink and Paper are the dense glass with the text turned to one side, in a quiet colour. Quiet goes out of the way and can be seen at once:
 * thinner glass, a graphite accent, a dock with no panel and a little smaller that hides while a window covers it and does not swell, and the Control
 * Hub as a list. Large is for those who want everything bigger.
 *
 * A design that the core does not offer is replaced by the first offered one when the style is put in force (`designFor`), so a style never asks for a
 * picture the core cannot draw. All of these are offered now.
 */
export const STYLES: Readonly<Record<StyleName, Style>> = {
  asItComes: { own: {}, picture: { source: 'windows', design: 'haze', palette: 'blue', scheme: 'theme' } },
  clearDay: {
    own: {
      'appearance.glass': 'clear',
      'bar.look': 'rounded',
      'dock.glass': 'thin',
      'dock.shelf': 'free',
      'dock.edgeGap': 10,
      'dock.roundness': 50,
      'dock.spacing': 1.5,
    },
    picture: drawn('shallows', 'blue', 'light'),
  },
  ink: {
    own: { 'appearance.glass': 'dense', 'appearance.text': 'light', 'appearance.accent': 'graphite', 'dock.size': 44, 'dock.magnify': false },
    picture: drawn('night', 'violet', 'dark'),
  },
  paper: {
    own: { 'appearance.glass': 'dense', 'appearance.text': 'dark', 'appearance.accent': 'amber' },
    picture: drawn('paper', 'rose', 'light'),
  },
  quiet: {
    own: {
      'appearance.glass': 'thin',
      'appearance.accent': 'graphite',
      'hub.look': 'list',
      'dock.shelf': 'none',
      'dock.size': 44,
      'dock.autoHide': 'covered',
      'dock.magnify': false,
    },
    picture: drawn('haze', 'green', 'theme'),
  },
  large: { own: { 'appearance.glass': 'dense', 'bar.height': 34, 'dock.size': 72 }, picture: null },
};

/** The usual value of a setting, which the table holds. */
function usual(name: string): unknown {
  return entryOf(name)?.default;
}

/** Every setting of the list with the value the style gives it: its own, or else the usual one. */
export function valuesOf(style: StyleName): Record<Listed, unknown> {
  const own: Style['own'] = STYLES[style].own;
  return Object.fromEntries(LISTED.map((name) => [name, own[name] ?? usual(name)])) as Record<Listed, unknown>;
}

/**
 * The design a style is drawn in: its own while the core offers it, else the first the core offers. `offered` is in the core's order and holds no `any`
 * (that is no picture of its own). With nothing offered, as before the core has answered, the design stays as the style says.
 */
export function designFor(wanted: WallpaperDesign, offered: readonly string[]): WallpaperDesign {
  if (offered.length === 0 || offered.includes(wanted)) return wanted;
  return offered[0] as WallpaperDesign;
}

/** The five wallpaper settings that go with a style, or null when the style has no picture and leaves the wallpaper alone. */
export function pictureOf(style: StyleName, offered: readonly string[]): Record<(typeof WALLPAPER_LISTED)[number], unknown> | null {
  const picture = STYLES[style].picture;
  if (picture === null) return null;
  return {
    'wallpaper.source': picture.source,
    'wallpaper.design': designFor(picture.design, offered),
    'wallpaper.palette': picture.palette,
    'wallpaper.scheme': picture.scheme,
    'wallpaper.hue': usual('wallpaper.hue'),
  };
}

/** What the page tells a style about the wallpaper: whether the tick is set, and which designs the core offers. */
export interface WithWallpaper {
  also: boolean;
  offered: readonly string[];
}

/** What one `change_settings` (with `undo: 'style'`) is given to put a style in force: the whole list, and the wallpaper names when the tick asks for them. */
export function changesFor(style: StyleName, wallpaper: WithWallpaper): Change[] {
  const values = valuesOf(style);
  const picture = wallpaper.also ? pictureOf(style, wallpaper.offered) : null;
  return [...Object.entries(values), ...(picture ? Object.entries(picture) : [])].map(([path, value]) => ({ path, value }));
}

/**
 * The style whose list is all as the person has it now, or null once one value has been moved off (a card is then chosen on none, and Undo is the way
 * back). The wallpaper is not compared: without the tick a style never touched it, and a person who has changed the picture since has not left the style.
 * A setting that the core does not send counts as the usual one.
 */
export function styleOf(settings: Settings): StyleName | null {
  const found = (name: Listed) => valueOf(settings, name) ?? usual(name);
  return STYLE_NAMES.find((style) => LISTED.every((name) => found(name) === valuesOf(style)[name])) ?? null;
}

/** Whether a word is the name of a style, for a card that hands the word back as text. */
export function isStyle(word: string): word is StyleName {
  return (STYLE_NAMES as readonly string[]).includes(word);
}
