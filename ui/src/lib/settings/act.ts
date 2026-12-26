// What the buttons of the Settings window ask of the core, other than changing a setting.

import { bridge } from '../bridge';

/** Runs one of the core's actions (`run_action`): `windows-settings`, `quit`, `open-logs`, `toggle-theme`. */
export function act(id: string): void {
  void bridge().invoke('run_action', { id });
}

/** Opens a page of the Windows Settings app (`ms-settings:colors`); the core lets only addresses of that kind through. */
export function openPage(uri: string): void {
  void bridge().invoke('open_uri', { uri });
}

/** Asks Windows' own window for a folder to keep in the dock. The answer comes when the person has chosen. */
export function addFolder(): void {
  void bridge().invoke('add_dock_folder');
}

/** Makes Search forget what it learned of what the person opens (`forget_used`). Learning goes on if it is on. */
export function forgetUsed(): void {
  void bridge().invoke('forget_used');
}
