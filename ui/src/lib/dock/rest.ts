import type { Rect } from '../types';
import type { Slot } from './layout';
import type { DockGeometry } from './metrics';
import { rectOf, type Frame } from './side';

// When the dock asks for the windows of an app to be shown above its icon: once the pointer has rested on it for a moment. The core
// shows them and puts them away again (`src-tauri/src/previews.rs`), and says so on `dock://previews`.

/** How long the pointer rests on an icon before the windows of its app are shown, milliseconds. */
export const REST_MS = 400;
/**
 * The same while those of another app are on show. It has to be shorter than the core leaves them when the pointer has gone to
 * another icon (`LEAVE_ON_DOCK`), so that one follows the other with nothing in between.
 */
export const NEXT_MS = 120;
/** How far up the pointer has to go to count as on its way to the windows that are on show, CSS pixels. */
const RISE = 2;

export class Rest {
  /** The app under the pointer. */
  #on = '';
  /** The app whose windows are on show. */
  #shown = '';
  /** Nothing is shown for this one until the pointer has been elsewhere: the person has clicked it, or something else has come up. */
  #quiet = '';
  /** How far up from the edge of the display the pointer is, and was when the wait began. */
  #up = 0;
  #from = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;
  readonly #ask: (id: string) => void;

  /** `ask` is called with the id of an app when its windows should be shown. */
  constructor(ask: (id: string) => void) {
    this.#ask = ask;
  }

  /** The pointer is on the icon of this app, which has windows to show; empty when it is on nothing of the kind. */
  pointer(id: string): void {
    if (id === this.#on) return;
    this.#on = id;
    if (id !== this.#quiet) this.#quiet = '';
    this.stop();
    if (id !== '' && id !== this.#shown && id !== this.#quiet) this.#wait();
  }

  /**
   * The pointer is this far up from the edge the dock is on. On its way up to a window that is on show it may cross the icons of
   * other apps, whose windows must not come up in place of that one: while it rises, the wait begins again.
   */
  moved(up: number): void {
    this.#up = up;
    if (this.#timer !== undefined && this.#shown !== '' && up >= this.#from + RISE) this.#wait();
  }

  #wait(): void {
    this.stop();
    const id = this.#on;
    this.#from = this.#up;
    this.#timer = setTimeout(
      () => {
        this.#timer = undefined;
        this.#ask(id);
      },
      this.#shown === '' ? REST_MS : NEXT_MS,
    );
  }

  /** The icon of this app was clicked, which is what the person wanted of it. */
  clicked(id: string): void {
    this.#quiet = id;
    this.stop();
  }

  /** The core shows the windows of this app now; empty when it has put them away. */
  shows(id: string): void {
    // They went while the pointer was still on the icon: something else has taken their place.
    if (id === '' && this.#shown !== '' && this.#shown === this.#on) this.#quiet = this.#on;
    this.#shown = id;
  }

  stop(): void {
    clearTimeout(this.#timer);
    this.#timer = undefined;
  }
}

/** The id in what the core sends on `dock://previews`; empty for none, and for anything that is not `{ id }`. */
export function shownIn(payload: unknown): string {
  const id = typeof payload === 'object' && payload !== null ? (payload as { id?: unknown }).id : null;
  return typeof id === 'string' ? id : '';
}

/**
 * The part of the dock's window that belongs to an icon, reaching up as far as the icon gets. It is as long as the icon's place at
 * rest, `slot`, with the half gaps beside it: that is exactly where the pointer is on this icon and on no other, also while the icons
 * are magnified, because they grow around the pointer.
 */
export function placeOfIcon(slot: Slot, geo: DockGeometry, frame: Frame): Rect {
  return rectOf(frame, {
    start: slot.start - geo.gap / 2,
    length: slot.length + geo.gap,
    bottom: geo.edge + geo.padBottom,
    depth: geo.tile * geo.maxScale,
  });
}
