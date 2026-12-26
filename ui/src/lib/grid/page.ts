// Which page of the App Grid is where the person left it. The page cannot be kept: another display has other pages, and so has another size of
// icons. What is kept is the app that was first in view (`grid_at`), and the page that has it now is worked out again at the next opening.

import type { Tile } from './arrange';

/** The id of the app that is first in view on page `page`: the app at that place, or the first one of the folder that is there. Null for an empty page. */
export function firstInView(tiles: readonly Tile[], page: number, perPage: number): string | null {
  const tile = tiles[Math.max(0, page) * Math.max(1, perPage)];
  if (!tile) return null;
  return tile.kind === 'app' ? tile.key : (tile.apps[0]?.key ?? null);
}

/** The page that has the app `id`, at its own place or in a folder that stands there; the first page for an app that is not in the grid. */
export function pageOfApp(tiles: readonly Tile[], id: string, perPage: number): number {
  const at = tiles.findIndex((tile) => tile.key === id || (tile.kind === 'folder' && tile.apps.some((app) => app.key === id)));
  return at < 0 ? 0 : Math.floor(at / Math.max(1, perPage));
}
