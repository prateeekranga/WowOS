// How the person likes the program to look and move, as far as every page needs to know it: whether to keep still, and the accent colour. What
// else is chosen (the kind and strength of glass, the text colour) reaches a surface with its pane, in the message that opens it. All of it is
// started from `main.ts`, once the state is there.

import { prefersReducedMotion } from 'svelte/motion';
import { accentsFor } from './settings/accent';
import { shell } from './state.svelte';

/**
 * Whether animations are off: Windows says so (the browser's own media query follows its setting), or the person asked for fewer in WowOS
 * (`state.appearance.reduceMotion`, which the core makes of both). Read it where a script starts a movement; the stylesheets ask for
 * `html[data-still]` instead (`startTaste` puts that on the page). Reactive: a movement that is under way is not cut short, but the next
 * one is not started.
 *
 * This is the only place that reads `prefersReducedMotion`: a test fails when another file does.
 */
export function still(): boolean {
  return prefersReducedMotion.current || (shell.s?.appearance.reduceMotion ?? false);
}

/** What `startTaste` does each time the answer may have changed: `data-still` is on the root exactly while `still()` is true. */
export function markStill(root: Pick<Element, 'toggleAttribute'>): void {
  root.toggleAttribute('data-still', still());
}

/** The four tokens that carry the accent: one colour and the colour of the text on it, for dark glass and for light glass. `app.css` maps them by scheme. */
export const ACCENT_TOKENS = {
  dark: ['--accent-dark', '--accent-fg-dark'],
  light: ['--accent-light', '--accent-fg-light'],
} as const;

/** What was last written to each root, so that the same colour is not written again (a write is a style change for the whole page, also when equal). */
const written = new WeakMap<object, string>();

/**
 * Puts the accent in force (`state.appearance.accent`) on the root element, made safe for each scheme of glass (`settings/accent.ts`). Before the
 * state has come nothing is written, and `app.css` draws its own blue, which is the same colour as the one a person who chose nothing gets.
 */
export function markAccent(root: Pick<HTMLElement, 'style'>): void {
  const colour = shell.s?.appearance.accent;
  if (colour === undefined || written.get(root) === colour) return;
  written.set(root, colour);
  const accents = accentsFor(colour);
  for (const scheme of ['dark', 'light'] as const) {
    const [fill, text] = ACCENT_TOKENS[scheme];
    root.style.setProperty(fill, accents[scheme].colour);
    root.style.setProperty(text, accents[scheme].text);
  }
}

type Root = Pick<HTMLElement, 'toggleAttribute' | 'style'>;

/**
 * Keeps `html[data-still]` as `still()` says, so that a stylesheet can end its animations for the person's choice as it does for the media
 * query, and the accent tokens as the accent in force says, so that a menu, a switch or a slider has the chosen colour from its first frame and
 * changes with the choice and no restart. Called once by `main.ts`, when the state is there and before the surface is mounted: both are written
 * at once, and not in the microtask after, so that nothing is drawn in the colours of before. Returns the function that stops it.
 */
export function startTaste(root: Root = document.documentElement): () => void {
  markStill(root);
  markAccent(root);
  return $effect.root(() => {
    $effect(() => markStill(root));
    $effect(() => markAccent(root));
  });
}
