// How the person's choices for the App Grid (`appGrid.*`) and the dock come together into where everything lies. The grid itself works it out
// with this, and so does the small drawing at the top of its page in Settings, so that what is drawn there is what the grid will do.

import type { Settings } from '../types';
import { takenBy, type DockStrip } from './dock';
import { layOut, type GridLayout, type GridWishes, type Taken } from './layout';

export type GridChoices = Settings['appGrid'];

export interface GridPlan {
  wishes: GridWishes;
  /** The dock, for as long as it stays in view: without it the grid has its room, and an app goes into the dock from its menu. */
  dock: DockStrip | null;
  /** What the dock takes of the page. */
  taken: Taken;
  lay: GridLayout;
}

/** The wishes among the choices: what the shape of the cells depends on. A choice that is not there yet is the usual one. */
export function wishesOf(chosen: GridChoices | undefined): GridWishes {
  return { size: chosen?.size ?? 'usual', columns: chosen?.columns ?? 0, rows: chosen?.rows ?? 0, names: chosen?.names ?? true };
}

/** The plan of a page of `width` by `height` CSS pixels, with the dock where `dock` says it is (null for a dock on another display). */
export function planOf(width: number, height: number, dock: DockStrip | null, chosen: GridChoices | undefined): GridPlan {
  const keeps = chosen?.dock !== false;
  const taken = takenBy(dock, width, height, keeps);
  const wishes = wishesOf(chosen);
  return { wishes, dock: keeps ? dock : null, taken, lay: layOut(width, height, taken, chosen?.frame ?? 'screen', wishes) };
}
