// The filter that holds the wallpaper under one piece of glass of a small desktop (`surfaces/settings/art/Mini.svelte`): blurred as the kind of glass
// blurs, made a little richer for liquid glass, and held to the limit of its strength so that text keeps its contrast (`lib/glass/limit.ts`). It
// depends on the glass and on the wallpaper behind, and on nothing else: not on where the piece lies, not on which card it is in. So two pieces of
// the same glass have the same filter, and a page of many cards defines each once (`MiniFilters.svelte`) and not once for every piece of every card.
// Pure, so that a test can count them.

import { holdFor, limitOf } from '../glass/limit';
import type { Surface } from '../glass/steps';
import type { GlassStep, Material, Pane, Scheme } from '../types';
import type { MiniProps } from './mini-of';

export type Piece = 'bar' | 'menu' | 'shelf';
export type Wall = 'night' | 'day';

/** The three pieces of a small desktop and the surface of glass each is. */
export const SURFACES: Readonly<Record<Piece, Surface>> = { bar: 'bar', menu: 'panel', shelf: 'shelf' };

/** One filter: what it does, and the id that every piece with the same filter refers to. */
export interface MiniFilter {
  id: string;
  /** Liquid glass is blurred hardly at all and made richer in colour; frosted glass is blurred hard. */
  liquid: boolean;
  /** How far the picture is blurred, in the units of the drawing (the core blurs frosted glass hard and liquid glass hardly at all). */
  blur: number;
  /** The matrix of colours that holds the picture to the limit of its step, or null where the step has none. */
  matrix: string | null;
}

/**
 * The brightest part of the wallpaper behind each piece (for dark glass) or its darkest part (for light glass), as a grey from 0 to 1 as it is
 * written: what the limit has to hold. The limit of the core works on each pixel; here the picture under a piece is dimmed or lifted as a whole, by
 * what brings that one part to the limit, so that the hue stays and the brightest thing behind the glass is as bright as it would be.
 */
const extreme = {
  night: { dark: { bar: 0.74, menu: 0.92, shelf: 0.7 }, light: { bar: 0.08, menu: 0.13, shelf: 0.08 } },
  day: { dark: { bar: 0.93, menu: 0.95, shelf: 0.88 }, light: { bar: 0.55, menu: 0.45, shelf: 0.3 } },
} as const;

/** The matrix of colours that holds the picture under a piece to the limit of its step, or null where the step has none. */
export function limitMatrix(pane: Pane, piece: Piece, wall: Wall): string | null {
  const hold = holdFor(pane, SURFACES[piece]);
  const limit = hold ? limitOf(hold) : null;
  if (limit === null) return null;
  return heldMatrix(pane.scheme, limit, extreme[wall][pane.scheme][piece]);
}

/**
 * The matrix that brings a picture whose brightest part (dark glass) or darkest part (light glass) is the grey `at` to this limit. Light glass: what is
 * too dark is mixed with white. Dark glass: what is too bright is scaled down, and gets a little more colour, the more the further it goes down, as
 * the core gives it (`deep` in `glass_steps.rs`): a pale colour that is only dimmed looks like grey. White and grey stay without colour.
 * The colour is added after the scaling, so a very strong one may be a few steps brighter than the limit: nothing in the drawings has to be read.
 */
export function heldMatrix(scheme: Scheme, limit: number, at: number): string {
  if (scheme === 'light') {
    const lift = Math.max(0, (limit - at) / (1 - at));
    const scale = 1 - lift;
    return `${scale} 0 0 0 ${lift}  0 ${scale} 0 0 ${lift}  0 0 ${scale} 0 ${lift}  0 0 0 1 0`;
  }
  const scale = Math.min(1, limit / at);
  const more = 0.4 * Math.min(Math.max(0, at / Math.max(limit, 1e-6) - 1), 2);
  const grey = [0.2126, 0.7152, 0.0722];
  const row = (own: number) => grey.map((weight, c) => +(scale * ((c === own ? 1 + more : 0) - weight * more)).toFixed(4)).join(' ');
  return `${row(0)} 0 0  ${row(1)} 0 0  ${row(2)} 0 0  0 0 0 1 0`;
}

/** A short, steady name for a text: the same text always gives the same one (FNV-1a, in base 36). */
function nameOf(text: string): string {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 0x01000193) >>> 0;
  return hash.toString(36);
}

/** The filter of one piece, or null for solid glass, which draws no picture under it. */
export function filterOf(pane: Pane, piece: Piece, wall: Wall): MiniFilter | null {
  if (pane.step === 'solid') return null;
  const liquid = pane.material === 'liquid';
  const matrix = limitMatrix(pane, piece, wall);
  return { id: `mini-${liquid ? 'l' : 'f'}-${nameOf(matrix ?? 'none')}`, liquid, blur: liquid ? 0.2 : 2.4, matrix };
}

/** The pane of a piece of the small desktop that has these props. */
export function paneOfPiece(props: Pick<MiniProps, 'material' | 'step' | 'schemes' | 'steps'>, piece: Piece): Pane {
  const step: GlassStep = props.steps?.[piece] ?? props.step;
  return { scheme: props.schemes[piece] as Scheme, material: props.material as Material, step };
}

/** The wallpaper that a small desktop of this theme has behind it. */
export const wallOf = (theme: Scheme): Wall => (theme === 'dark' ? 'night' : 'day');

/** The filters that the small desktops of these props need, each once. */
export function sharedFilters(list: readonly Pick<MiniProps, 'material' | 'step' | 'schemes' | 'steps' | 'theme'>[]): MiniFilter[] {
  const found = new Map<string, MiniFilter>();
  for (const props of list) {
    for (const piece of ['bar', 'menu', 'shelf'] as const) {
      const one = filterOf(paneOfPiece(props, piece), piece, wallOf(props.theme));
      if (one) found.set(one.id, one);
    }
  }
  return [...found.values()];
}
