// What the window does on a page when a word from outside, or a result of the find field, has led to a row: brings the row into view, lights it
// for two seconds, and puts the keyboard on its control. Where the row is not (or not there now) the heading is what is lit and has the keyboard,
// so that a screen reader says where the person is. Which of the two is decided by `go.ts`.
//
// The mark is the attribute `data-lit` on the element; what it looks like is the style of the part that draws the row (`Row.svelte`) and of the
// frame (the heading). With fewer animations the row is shown and taken away at once and the page does not glide to it.

import type { Light } from './go';

/** How long a row stays lit. */
export const LIGHT_MS = 2000;

/** What can take the keyboard in a row: its first control that a person could also reach with Tab (a radio group has one such stop). */
export const CONTROL = 'button:not(:disabled):not([tabindex="-1"]), input:not(:disabled):not([tabindex="-1"]), select:not(:disabled), [role="slider"]:not([tabindex="-1"]), [tabindex="0"]';

/** The row that is lit now, and the timer that takes the mark away. There is only ever one. */
let lit: { element: Element; timer: ReturnType<typeof setTimeout> } | undefined;

/** Takes the mark away from the element that has it. */
export function unlight(): void {
  if (!lit) return;
  clearTimeout(lit.timer);
  lit.element.removeAttribute('data-lit');
  lit = undefined;
}

/** Lights an element for `LIGHT_MS`; lighting another takes the mark from the one before. */
export function light(element: Element): void {
  unlight();
  element.setAttribute('data-lit', '');
  lit = { element, timer: setTimeout(unlight, LIGHT_MS) };
}

/** The row of the page that carries this name, or undefined. */
export function rowOf(root: ParentNode, name: string): HTMLElement | undefined {
  return [...root.querySelectorAll<HTMLElement>('[data-at]')].find((row) => row.dataset.at === name);
}

/** The control of a row that takes the keyboard: the row itself where it is one (a list of corners), else the first inside it. */
export function controlOf(row: HTMLElement): HTMLElement | null {
  return row.matches(CONTROL) ? row : row.querySelector<HTMLElement>(CONTROL);
}

/**
 * Shows what `light` says on the page under `root`, with `heading` as the fallback. `calm` is true while the person wants fewer animations.
 * Nothing for `null`: a page that was only opened is not given the keyboard.
 */
export function reveal(root: ParentNode, heading: HTMLElement | undefined, what: Light, calm: boolean): void {
  if (what === null) return;
  const row = what === 'heading' ? undefined : rowOf(root, what.row);
  const shown = row ?? heading;
  if (!shown) return;
  if (row) row.scrollIntoView({ block: 'center', behavior: calm ? 'auto' : 'smooth' });
  light(shown);
  // The page is already where it should be; the focus must not make it jump to the control's edge.
  (row ? (controlOf(row) ?? heading) : heading)?.focus({ preventScroll: true });
}
