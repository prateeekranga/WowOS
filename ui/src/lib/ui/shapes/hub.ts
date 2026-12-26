// The symbols of the Control Hub's own looks and quick switches, drawn for this project on the 16 by 16 grid with `line`, as the others are.
// Each name is here once, or in Glyph.svelte, and nowhere else.

import { line, type Shapes } from './line';

export const hubShapes = {
  // Lock: a body with a shackle and a keyhole.
  lock: `<rect ${line} x="3.4" y="7" width="9.2" height="6.9" rx="1.9"/><path ${line} d="M5.3 7V5.1a2.7 2.7 0 0 1 5.4 0V7"/><circle cx="8" cy="10.4" r="1.05" fill="currentColor"/>`,
  // Show Desktop: a screen with its stand lowered.
  desktop: `<rect ${line} x="1.7" y="2.6" width="12.6" height="10.8" rx="1.8"/><path ${line} stroke-width="1.6" d="M5.3 10.8h5.4"/>`,
  // Warm light (Night Light): a sun on the horizon.
  warm: `<path ${line} d="M4.7 9.8a3.3 3.3 0 0 1 6.6 0M1.8 9.8h12.4M5 12.8h6M8 2.6v1.5M3.1 4.9l1.1 1.1M12.9 4.9l-1.1 1.1"/>`,
  // Do Not Disturb: a bell, crossed out.
  quiet: `<path ${line} d="M5 4.9A3.9 3.9 0 0 1 12 7.2v2.1M4.1 7.6v3.1l-1 1.4h8.6M6.8 14.1a1.4 1.4 0 0 0 2.4 0M2.3 2.3l11.4 11.4"/>`,
  // Mobile Hotspot: a point with a wave to each side.
  hotspot: `<circle cx="8" cy="8" r="1.5" fill="currentColor"/><path ${line} d="M5.3 10.7a3.9 3.9 0 0 1 0-5.4M10.7 5.3a3.9 3.9 0 0 1 0 5.4M3.2 12.8a6.8 6.8 0 0 1 0-9.6M12.8 3.2a6.8 6.8 0 0 1 0 9.6"/>`,
  // An arrow out of a box's corner: what only opens a page of Windows Settings has it.
  out: `<path ${line} stroke-width="1.6" d="M6 4h6v6M11.7 4.3 4.3 11.7"/>`,
  // Processor.
  chip: `<rect ${line} x="4.1" y="4.1" width="7.8" height="7.8" rx="1.5"/><path ${line} d="M6.4 4V2.2M9.6 4V2.2M6.4 13.8V12M9.6 13.8V12M4 6.4H2.2M4 9.6H2.2M13.8 6.4H12M13.8 9.6H12"/>`,
  // Memory: a module with its contacts.
  memory: `<rect ${line} x="1.8" y="4.6" width="12.4" height="6" rx="1.3"/><path ${line} d="M4.6 7v1.2M8 7v1.2M11.4 7v1.2M3.9 10.8v1.7M6.6 10.8v1.7M9.4 10.8v1.7M12.1 10.8v1.7"/>`,
  // Now playing: a music note.
  note: `<path ${line} d="M6 11.6V3.4l6-1.3v8"/><circle cx="4.5" cy="11.6" r="1.7" fill="currentColor"/><circle cx="10.5" cy="10.2" r="1.7" fill="currentColor"/>`,
  // A battery on the grid of 16, partly full. The one that shows a charge is `StatusGlyphs` (26 wide, as the menu bar has it).
  battery: `<rect ${line} x="1.5" y="4.4" width="11.6" height="7.2" rx="2.2"/><path ${line} stroke-width="1.6" d="M14.9 7v2"/><rect x="3.6" y="6.4" width="5.2" height="3.2" rx="0.9" fill="currentColor"/>`,
} as const satisfies Shapes;
