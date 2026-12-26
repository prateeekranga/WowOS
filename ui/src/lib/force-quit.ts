import type { Bridge } from './bridge';
import { t } from './strings';

/**
 * The words of the question the core asks before it ends a program. The core shows it in a window of its
 * own and cannot read the string table, so the page sends the words with the command (see `quit_app` in
 * the notes on names shared with the core).
 */
export interface ForceQuitWords {
  title: string;
  /** Names the app. */
  question: string;
  /** Still holds the literal `{others}`: the core puts there the names of other apps that would end with this one. */
  shared: string;
}

export function forceQuitWords(name: string): ForceQuitWords {
  return {
    title: t('forceQuit.title'),
    question: t('forceQuit.question', { name }),
    // No values on purpose: `{others}` is the core's to fill.
    shared: t('forceQuit.shared'),
  };
}

/**
 * Asks the core to end the app `id` (named `name` to the person) after it has asked them to confirm.
 * Resolves when the core has taken the request, not when the question is answered or the app has ended.
 * Used by the app menu in the bar and by the dock's menu.
 */
export function forceQuit(b: Pick<Bridge, 'invoke'>, id: string, name: string): Promise<void> {
  return b.invoke('quit_app', { id, force: true, words: forceQuitWords(name) });
}
