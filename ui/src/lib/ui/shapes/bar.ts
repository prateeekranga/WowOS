// The menu bar's own marks, for the logo at its left end (`bar.logo`): drawn for this project on the 16 by 16 grid with `line`, as the others are. The first of
// the six is the arched window, which is `logo` in Glyph.svelte; these are the other five. Each is a sign of the sea or of a house by the sea, drawn to be
// read at 16 pixels, and none is a letter, a fruit or any maker's sign. The keyboard is for the list of symbols in Settings. (docs/ASSETS.md lists them.)

import { line, type Shapes } from './line';

export const barShapes = {
  // Bay: a sailing boat, which is what a bay is for.
  bay: `<path ${line} stroke-width="1.5" d="M8.4 2.7v8.1M8.4 2.7 13 10.8H8.4M7.2 5.6 3.6 10.8h3.6"/><path ${line} stroke-width="1.5" d="M2.4 12.6h11.2l-1.5 1.9H3.9z"/>`,
  // Lantern: a ship's lantern with its ring, its cap, two glass sides and a flame.
  lantern: `<path ${line} d="M6.5 3.5a1.5 1.5 0 0 1 3 0"/><path fill="currentColor" d="M4.7 6.6 6.2 4.2h3.6l1.5 2.4z"/><path ${line} d="M5.4 7.2v5M10.6 7.2v5M4.4 13.2h7.2"/><path fill="currentColor" d="M8 7.9c.8.9 1.3 1.6 1.3 2.4a1.3 1.3 0 0 1-2.6 0c0-.8.5-1.5 1.3-2.4z"/>`,
  // Tide: three waves.
  tide: `<path ${line} stroke-width="1.5" d="M1.8 5.4c1.3-1.7 2.6-1.7 3.9 0s2.6 1.7 3.9 0 2.6-1.7 3.9 0M1.8 9.4c1.3-1.7 2.6-1.7 3.9 0s2.6 1.7 3.9 0 2.6-1.7 3.9 0M1.8 13.4c1.3-1.7 2.6-1.7 3.9 0s2.6 1.7 3.9 0 2.6-1.7 3.9 0"/>`,
  // Compass: a ring and a needle that points up, the north half filled.
  compass: `<circle ${line} cx="8" cy="8" r="6.1"/><path fill="currentColor" d="M8 3.4 9.7 8H6.3z"/><path ${line} stroke-width="1.15" d="M8 12.6 6.3 8h3.4z"/>`,
  // Knot: a trefoil, each of its three strands broken where it goes under (the points were worked out from the curve of a trefoil, and rounded to a tenth).
  knot: `<path ${line} d="M7.3 11.6L6.7 10.9L6.2 10.3L5.8 9.5L5.5 8.7L5.3 7.9L5.2 7.1L5.1 6.4L5.2 5.6L5.4 4.9L5.6 4.3L5.9 3.7L6.3 3.3L6.7 2.9L7.2 2.7L7.7 2.6L8.2 2.6L8.7 2.7L9.2 2.9L9.6 3.2L10 3.7L10.4 4.2L10.6 4.8L10.8 5.5L10.9 6.3L10.9 6.4M10.6 8.4L10.3 9.2L10 9.9L9.5 10.6L9 11.3L8.4 11.9L7.8 12.4L7.1 12.8L6.4 13.1L5.8 13.3L5.1 13.4L4.5 13.4L3.9 13.3L3.4 13.1L2.9 12.8L2.6 12.5L2.3 12L2.1 11.6L2.1 11L2.2 10.5L2.4 9.9L2.7 9.4L3.1 8.8L3.6 8.3L4.2 7.9L4.3 7.9M6.2 7.1L7 6.9L7.8 6.9L8.7 6.9L9.5 7L10.3 7.2L11 7.5L11.7 7.9L12.3 8.3L12.9 8.8L13.3 9.3L13.6 9.9L13.8 10.4L13.9 11L13.9 11.5L13.7 12L13.5 12.4L13.1 12.8L12.7 13.1L12.2 13.3L11.6 13.4L11 13.5L10.3 13.4L9.6 13.2L8.9 12.9L8.9 12.8"/>`,
  // Keyboard: a board with three keys and a long one. Only the page of Settings draws it (the bar writes the language as its short tag).
  keyboard: `<rect ${line} x="1.6" y="3.9" width="12.8" height="8.2" rx="1.9"/><path ${line} stroke-width="1.6" d="M4.7 7h.01M8 7h.01M11.3 7h.01M5.4 9.5h5.2"/>`,
} as const satisfies Shapes;
