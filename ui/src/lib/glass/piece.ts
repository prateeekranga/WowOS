// A thinner piece of glass on a sheet of liquid glass: a tile, a key, a field. It has a fill of its own and light along its rim, which is the shadow
// of `liquid.css` that the attribute `data-piece` brings. It bends nothing: what lies behind it is the sheet, which is blurred already, so that a lens
// changed no pixel by more than a person could see (0.01 to 0.12 of 255 on average), while the engine kept some 5 to 10 MB of graphics memory for the
// filter of each piece, long after the panel was closed.
//
//   <div class="tile" {@attach piece()}>  or, only while the glass is liquid:  {@attach liquid ? piece() : undefined}

import type { Attachment } from 'svelte/attachments';

/** The radius of the corners of an element in CSS pixels, from its style, for a box of this size. A percentage is of the shorter side. */
export function radiusOf(element: Element, width: number, height: number): number {
  const value = getComputedStyle(element).borderTopLeftRadius.split(' ')[0] ?? '';
  const n = Number.parseFloat(value);
  if (!Number.isFinite(n)) return 0;
  return Math.min(value.endsWith('%') ? (n / 100) * Math.min(width, height) : n, Math.min(width, height) / 2);
}

/** An attachment that makes an element a piece of glass, and leaves it as it was when it goes. */
export const piece = (): Attachment<HTMLElement> => (element) => {
  element.setAttribute('data-piece', '');
  return () => element.removeAttribute('data-piece');
};
