// The apps that the person has hidden from the App Grid, for the row of the page in Settings that brings them back. The core keeps them
// (`grid_hide`) and says which apps are hidden when it is asked for the grid (`app_grid`); Search still finds them. A page of Settings does not
// speak to the core itself, so what it needs is here.

import { bridge } from '../bridge';
import type { AppEntry, AppGridInfo } from '../types';

/**
 * Calls `show` with the hidden apps, in the order of their names: at once, and again whenever the apps change (an app is hidden or shown from the
 * grid, installed or removed). Returns what stops it. An answer that comes after that is dropped, and a core that does not answer leaves the list as
 * it was.
 */
export function watchHidden(show: (apps: AppEntry[]) => void): () => void {
  let stopped = false;
  const look = () =>
    bridge()
      .invoke<AppGridInfo>('app_grid')
      .then((found) => {
        if (!stopped) show(found.apps.filter((app) => app.hidden === true));
      })
      .catch((error: unknown) => console.warn('app_grid', error));
  void look();
  const listening = bridge()
    .listen('apps://changed', () => void look())
    .catch((error: unknown) => {
      console.warn('apps://changed', error);
      return () => {};
    });
  return () => {
    stopped = true;
    void listening.then((off) => off());
  };
}

/** Puts an app back into the grid, at the place that it had. */
export function showAgain(id: string): void {
  void bridge()
    .invoke('grid_hide', { id, hidden: false })
    .catch((error: unknown) => console.warn('grid_hide', error));
}
