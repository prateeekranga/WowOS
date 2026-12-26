import type { GlassStrip, ShellState } from './types';

// Every display has a menu bar of its own, and all of them are this one page. The core tells each window which display it is
// for by a number in its address, its seat: 0 is the main display, which has none there, and the others count on from it in
// the order of `displays`.

/** The seat in an address (`?surface=bar&seat=1`). The main display's when there is none, or it is not a whole number. */
export function seatOf(search: string): number {
  const said = new URLSearchParams(search).get('seat') ?? '';
  return /^\d{1,3}$/.test(said) ? Number(said) : 0;
}

/** What a bar is drawn on until its first strip has come: the theme's own plain colour. */
const PLAIN: GlassStrip = { rev: 0, image: null, scheme: 'dark', material: 'liquid', step: 'standard', solid: null };

/**
 * What is behind the menu bar with this seat. The list may be shorter for a moment, while a display goes: such a bar is about to
 * be hidden, and takes the colours of the main display's until then.
 */
export function barGlass(glass: ShellState['glass'], seat: number): GlassStrip {
  return glass.bars[seat] ?? glass.bars[0] ?? PLAIN;
}
