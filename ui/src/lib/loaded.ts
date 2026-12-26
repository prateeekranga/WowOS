import type { SurfaceName } from './types';

/**
 * The pages the core waits for before it takes the Windows taskbar: the bar and the dock. The core
 * keeps the taskbar where it is, and shows nothing, until both have said they are alive, so that a
 * person is never left with neither the taskbar nor a bar. The other surfaces do not take part:
 * the panel, the previews, Quick Preview, the App Switcher, Search, the App Grid, the view of all
 * windows and Settings are opened on demand, and the stage is only a preview in a plain browser.
 */
const WAITED_FOR: ReadonlySet<SurfaceName> = new Set<SurfaceName>(['bar', 'dock']);

/** Whether the core waits for this surface's page to say it is up. */
export function reportsLoaded(name: SurfaceName): boolean {
  return WAITED_FOR.has(name);
}

/**
 * Tells the core that this page is up, if the core waits for it: its state has arrived and the
 * surface is mounted, and `settle` lets what mounting asked for (listeners, first draw) run. It is
 * not a promise that a frame has been drawn: the window stays hidden until the core shows it.
 *
 * Never rejects. A failure goes to `failed` and no further: the caller's own handler replaces the
 * page with the error text, which would wipe the bar, and the core's own limit deals with a page
 * that never gets to say so. Says whether the call was made.
 */
export async function reportLoaded(
  name: SurfaceName,
  invoke: (command: string) => Promise<unknown>,
  settle: () => Promise<void>,
  failed: (error: unknown) => void,
): Promise<boolean> {
  if (!reportsLoaded(name)) return false;
  try {
    await settle();
    await invoke('surface_loaded');
  } catch (error) {
    failed(error);
  }
  return true;
}
