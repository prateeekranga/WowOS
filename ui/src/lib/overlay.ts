import { tick } from 'svelte';
import { bridge } from './bridge';
import { freeState, holdState } from './state.svelte';
import type { SurfaceShow } from './types';

// Search, the App Grid and the view of all windows each live in a window that stays hidden until asked
// for. The core says "show" with what the surface needs; the page draws itself and answers "ready"; the
// core then makes the window visible, and only after that does the page play its entrance.

export interface OverlayHandlers {
  /** Draw the content for this showing, still invisible. */
  prepare(info: SurfaceShow): void;
  /** It has been drawn. The answer to the core waits for what this returns, for a page that has more to say to it first. */
  drawn?(): Promise<unknown>;
  /** The window is on screen: play the entrance and take the keyboard. */
  reveal(): void;
  /** It has been put away, and its window stays for a moment: fade. The state is held meanwhile. Not said when there are to be fewer animations. */
  leave?(): void;
  /** The window has been hidden. */
  hide(): void;
}

/** Connects an overlay page to the core. Resolves to a function that disconnects it. */
export async function connectOverlay(handlers: OverlayHandlers): Promise<() => void> {
  const b = bridge();
  // Each showing gets a number, so that a late answer to an old one is ignored.
  let turn = 0;
  const stops = await Promise.all([
    b.listen<SurfaceShow>('surface://show', async (info) => {
      const mine = ++turn;
      freeState();
      handlers.prepare(info);
      await tick();
      await handlers.drawn?.();
      if (mine !== turn) return;
      await b.invoke('surface_ready');
      if (mine === turn) handlers.reveal();
    }),
    b.listen('surface://leave', () => {
      turn++;
      holdState();
      handlers.leave?.();
    }),
    b.listen('surface://hide', () => {
      turn++;
      handlers.hide();
      freeState();
    }),
  ]);
  await b.invoke('surface_loaded');
  return () => stops.forEach((stop) => stop());
}

/** Dismisses the surface this page is showing. */
export function dismiss(): void {
  void bridge().invoke('close_surface', { name: bridge().surface });
}
