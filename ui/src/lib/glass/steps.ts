// How strong each piece of glass is: the colour and strength of the tint that a surface lays over its picture, and the grey that the finished glass
// is held at. Both come from `crates/wowos-shell/src/glass_steps.json`, which the core reads too, so that the page and the core cannot drift apart.

import table from '../../../../crates/wowos-shell/src/glass_steps.json';
import type { GlassStep, Material, Pane, Scheme } from '../types';

/** The three kinds of surface that have glass of their own: the menu bar, the dock's shelf, and everything that opens (panels, menus, previews, Search). */
export type Surface = 'bar' | 'shelf' | 'panel';
export type Rgb = readonly [number, number, number];

/** A tint: the colour that is laid over the picture, and how much of the result it is (0 to 1). */
export interface Tint {
  rgb: Rgb;
  alpha: number;
}

type Strength = readonly [alpha: number, hold: number | null];
interface Table {
  tints: Record<Scheme, Record<Surface, Rgb>>;
  steps: Record<Material, Record<Scheme, Record<Surface, Partial<Record<GlassStep, Strength>>>>>;
}
// The file is the contract and its shape is checked by the tests; a hand-made type says what is read, and a lookup that finds nothing is answered with null.
const data = table as unknown as Table;

function strengthOf(pane: Pane, surface: Surface): Strength | null {
  // `solid` is no step of the table: it has no tint and no picture.
  if (pane.step === 'solid') return null;
  return data.steps[pane.material]?.[pane.scheme]?.[surface]?.[pane.step] ?? null;
}

/** The tint of a surface's glass, or null for solid glass and for a pane that the table does not know: the surface then draws its solid colour. */
export function tintOf(pane: Pane, surface: Surface): Tint | null {
  const strength = strengthOf(pane, surface);
  const rgb = data.tints[pane.scheme]?.[surface];
  return strength && rgb ? { rgb, alpha: strength[0] } : null;
}

/**
 * The grey that the finished glass is held at (dark glass: at most, light glass: at least), or null when it is not held.
 * The picture is held to it before it is drawn (`limit.ts`), so that text keeps its contrast whatever the wallpaper is.
 */
export function holdOf(pane: Pane, surface: Surface): number | null {
  return strengthOf(pane, surface)?.[1] ?? null;
}

/** The CSS colour of a tint, written the way `app.css` writes its own. */
export function tintCss({ rgb, alpha }: Tint): string {
  return `rgb(${rgb[0]} ${rgb[1]} ${rgb[2]} / ${alpha})`;
}

/**
 * The values of `--bar-tint`, `--glass-tint` (the shelf) and `--panel-tint` for a pane, to be set on the root element of a surface.
 * Solid glass gives none: `app.css` has the colours that count until a pane is known, and the solid ones are drawn from other tokens.
 */
export function paneStyle(pane: Pane): Record<string, string> {
  const style: Record<string, string> = {};
  for (const [name, surface] of [
    ['--bar-tint', 'bar'],
    ['--glass-tint', 'shelf'],
    ['--panel-tint', 'panel'],
  ] as const) {
    const tint = tintOf(pane, surface);
    if (tint) style[name] = tintCss(tint);
  }
  return style;
}

/** The pane out of a message that carries it flat, with the fields of the message beside it (`panel://show`, `previews://show`, `quick://show`, `surface://show`). */
export const paneOf = ({ scheme, material, step }: Pane): Pane => ({ scheme, material, step });

/**
 * Whether a surface with this pane and this picture draws liquid glass: the sheet of `Liquid.svelte`, with no background and no shadow of its own. Frosted
 * glass and solid glass are drawn as they always were, and a surface that was given no picture is drawn solid.
 */
export const drawsLiquid = (pane: Pane, image: string | null): boolean => pane.material === 'liquid' && pane.step !== 'solid' && image !== null;

/** The same as one string for a `style` attribute. */
export function paneStyleText(pane: Pane): string {
  return Object.entries(paneStyle(pane))
    .map(([name, value]) => `${name}:${value}`)
    .join(';');
}
