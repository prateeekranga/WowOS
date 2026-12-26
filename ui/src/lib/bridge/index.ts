import type { SurfaceName } from '../types';
import type { PaintAsk } from './paint';

export type { DesignAsk, NowAsk, PaintAsk } from './paint';

/**
 * The only way interface code reaches the core. Inside the app it is backed by Tauri; in a plain
 * browser it is backed by a mock core, so every surface can be developed and tested without Windows.
 */
export interface Bridge {
  /** True when no real core is present. */
  readonly mock: boolean;
  /** The surface this page is showing. */
  readonly surface: SurfaceName;
  /** Ask the core to do something. Rejects with a readable message on failure. */
  invoke<T = void>(command: string, args?: Record<string, unknown>): Promise<T>;
  /** Subscribe to an event addressed to this surface or to all of them. Resolves to an unsubscribe function. */
  listen<T>(event: string, handler: (payload: T) => void): Promise<() => void>;
  /** URL of an app or item icon at roughly `size` device pixels. */
  iconUrl(key: string, size: number): string;
  /** URL of a small picture for the Wallpaper page of Settings: a design as it would be drawn, or what a display shows. See `paint.ts`. */
  paintUrl(ask: PaintAsk, again?: number): string;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function insideApp(): boolean {
  return typeof window !== 'undefined' && window.__TAURI_INTERNALS__ !== undefined;
}

let current: Bridge | undefined;

export async function createBridge(surface: SurfaceName): Promise<Bridge> {
  if (insideApp()) {
    const { createTauriBridge } = await import('./tauri');
    current = createTauriBridge(surface);
  } else {
    const { createMockBridge } = await import('./mock');
    current = await createMockBridge(surface);
  }
  return current;
}

/** The bridge created at start-up. Throws if called before `createBridge`. */
export function bridge(): Bridge {
  if (!current) throw new Error('bridge used before it was created');
  return current;
}
