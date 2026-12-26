import type { Anchor, Rect } from './types';

// Where a panel goes, given what opened it. The core does the same sum in physical pixels
// (`crates/wowos-shell/src/place.rs`); this copy serves the browser preview and the tests.

/** Space between the opener and the panel: below a title in the menu bar, and above or beside an icon in the dock. */
export const GAP_BELOW = 5;
export const GAP_ABOVE = 12;
/** Panels keep at least this far from the edge of the display. */
export const EDGE = 6;

/**
 * @param opener the opener's rectangle on the display
 * @param size the panel's content size
 * @param bounds the area the panel must stay inside
 * @returns the panel's content rectangle
 */
export function placePanel(
  opener: Rect,
  side: Anchor['side'],
  align: Anchor['align'],
  size: { width: number; height: number },
  bounds: Rect,
): Rect {
  // Which edges line up, those at the start being the left ones, or the upper ones of a panel beside its opener.
  const aligned = (start: number, length: number, own: number) =>
    align === 'start' ? start : align === 'end' ? start + length - own : start + length / 2 - own / 2;

  let x = aligned(opener.x, opener.width, size.width);
  let y = aligned(opener.y, opener.height, size.height);
  if (side === 'below') y = opener.y + opener.height + GAP_BELOW;
  else if (side === 'above') y = opener.y - GAP_ABOVE - size.height;
  else if (side === 'left') x = opener.x - GAP_ABOVE - size.width;
  else x = opener.x + opener.width + GAP_ABOVE;

  const maxX = bounds.x + bounds.width - EDGE - size.width;
  const maxY = bounds.y + bounds.height - EDGE - size.height;
  x = Math.max(bounds.x + EDGE, Math.min(maxX, x));
  y = Math.max(bounds.y + EDGE, Math.min(maxY, y));

  return { x: Math.round(x), y: Math.round(y), width: size.width, height: size.height };
}
