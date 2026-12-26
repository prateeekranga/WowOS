import { SvelteMap } from 'svelte/reactivity';
import type { IconsChanged } from './types';

/**
 * How many times the core has said "ask for this icon again", per icon key. A key nobody has been
 * told about is not in the map. It is a `SvelteMap` so that a picture is drawn again only when its
 * own key was told, and not every picture on the page.
 */
const versions = new SvelteMap<string, number>();

/** The name of the event the core sends when pictures it had to leave out are ready. */
export const ICONS_CHANGED = 'icons://changed';

/** 0 when the core never told this key, else the number of times it did. */
export function versionOf(key: string): number {
  return versions.get(key) ?? 0;
}

/** The core told these keys: their pictures are asked for again at a new address. */
export function bump(keys: string[]): void {
  for (const key of keys) versions.set(key, (versions.get(key) ?? 0) + 1);
}

/**
 * The keys in what the core sent on `icons://changed`, or null when it is not `{ keys: string[] }`.
 * Whatever else arrives is not used: a page does not trust what it is handed.
 */
export function keysTold(payload: unknown): IconsChanged['keys'] | null {
  if (typeof payload !== 'object' || payload === null) return null;
  const keys = (payload as { keys?: unknown }).keys;
  if (!Array.isArray(keys)) return null;
  const named: string[] = [];
  for (const key of keys) {
    if (typeof key !== 'string') return null;
    named.push(key);
  }
  return named;
}

/** What to do with a payload of `icons://changed`: ask again for its keys, or nothing at all. */
export function told(payload: unknown): void {
  const keys = keysTold(payload);
  if (keys) bump(keys);
}
