// What a refused setting says. The core answers with plain text, or with a short code when the reason
// is one the person can do something about; the words for a code live in the string table, not in Rust.

import { t } from './strings';
import type { en } from './strings/en';

/**
 * The codes the core sends for `general.startAtLogin` (`autostart.rs`) and for what else can be refused since 0.3.0, and the sentence for each.
 * The sentences are in the table that every window has, and not in Settings' own, because any window that writes a setting may have to say
 * why it was refused.
 *
 * Only the codes that can reach a window as words are here. The others that the core has (`stale`, `off` and `gone` of `peek_file`, `not learned` of
 * `note_used`, `not an app` and `too many` of `grid_hide`) are answers to Search and the App Grid, which catch them and show nothing: they have no
 * text because nothing would ever show it.
 */
export const settingCodes: Readonly<Record<string, keyof typeof en>> = {
  'start-at-login:safe': 'settings.startAtLogin.safe',
  'start-at-login:build-output': 'settings.startAtLogin.buildOutput',
  'start-at-login:registry': 'settings.startAtLogin.registry',
  // The two refusals of the taskbar's trial (`commands.rs`) that a person can do something about.
  'taskbar-trial:starting': 'settings.taskbar.starting',
  'taskbar-trial:over': 'settings.taskbar.over',
  // `set_setting` of `search.webAddress` and of `wallpaper.source` as `folder`.
  'web-address': 'settings.webAddress.refused',
  'wallpaper:no-folder': 'settings.wallpaper.noFolder',
  // `load_settings_file`, and the dialogs of `save_settings_file` and `choose_pictures` (`busy`, `failed`).
  'file:not-ours': 'settings.file.notOurs',
  'file:newer': 'settings.file.newer',
  'file:too-large': 'settings.file.tooLarge',
  busy: 'settings.file.busy',
  failed: 'settings.file.failed',
};

/**
 * The words to show for a rejected `set_setting`, `change_settings`, `reset_settings` or `undo_settings`. A code becomes its sentence; any other
 * text is shown as it is. A batch is refused with the sentence of the first change that cannot be made, so what a single change says, a batch
 * says.
 */
export function settingProblem(error: unknown): string {
  const text = (error instanceof Error ? error.message : String(error)).trim();
  const key = Object.hasOwn(settingCodes, text) ? settingCodes[text] : undefined;
  return key ? t(key) : text;
}
