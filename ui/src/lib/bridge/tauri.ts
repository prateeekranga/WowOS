import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import { ICONS_CHANGED, told, versionOf } from '../icon-version.svelte';
import { shell } from '../state.svelte';
import type { SurfaceName } from '../types';
import type { Bridge } from './index';
import { paintAddress } from './paint';

export function createTauriBridge(surface: SurfaceName): Bridge {
  const win = getCurrentWebviewWindow();
  // Registered here, before the page connects its state, so that no telling is missed while it
  // starts. Not awaited: nothing in the page waits for it. A page that was not there for a telling
  // does not get it later; it asks for its pictures afresh.
  win
    .listen<unknown>(ICONS_CHANGED, (e) => told(e.payload))
    .catch((error: unknown) => console.warn('icons: no listening for changed pictures', error));
  return {
    mock: false,
    surface,
    invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
      return invoke<T>(command, args);
    },
    async listen<T>(event: string, handler: (payload: T) => void): Promise<() => void> {
      // Receives events sent to this window and events sent to every window.
      return win.listen<T>(event, (e) => handler(e.payload));
    },
    iconUrl(key: string, size: number): string {
      // The address changes when the core tells the key, so the engine asks again instead of
      // giving back the picture it has for the old address. The core ignores `v`.
      const version = versionOf(key);
      // The look is in the address as well, and for the same reason: another look is another picture, and a page that is changed from one
      // to the other must not be given the old one that the engine kept. The core reads it from here. An address that says nothing is the
      // picture as Windows gives it, which is every address before there were looks. It is said for every key, also for those of files and
      // folders, which have one look only: the core knows which they are, and a list of them here that was wrong would show the wrong look.
      const look = shell.s?.settings.appearance.appIcons === 'shape' ? '&look=shape' : '';
      const address = `${convertFileSrc(key, 'icon')}?s=${Math.round(size)}${look}`;
      return version > 0 ? `${address}&v=${version}` : address;
    },
    paintUrl: paintAddress,
  };
}
