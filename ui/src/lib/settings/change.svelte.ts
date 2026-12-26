// The one place where the Settings window writes. Every row, and the buttons that reset and undo, go through here, so that a refusal reaches
// the problem line the same way whichever control made it, and so that what the core says about taking a change back (`get_info`) is learned
// in one place. The words for a refusal come from `lib/setting-error.ts`.

import { bridge } from '../bridge';
import { settingProblem } from '../setting-error';
import type { AppInfo } from '../types';

/** One setting to change: its name as `set_setting` takes it, and the value. */
export interface Change {
  path: string;
  value: unknown;
}

/**
 * What the window shows of its writes: the sentence for the last refusal (empty while there is none), and what `get_info` says now (null until
 * it has answered). `info` is asked again whenever the core says `info://changed`, which it does after a change that can alter it (the taskbar,
 * a shortcut, the list that Undo would put back). `learnedAt` is when that answer came (milliseconds): what is counted down from it, the seconds of
 * the taskbar's trial, is counted from there, also by a row that is drawn later. `starting`: a start of that trial was sent, and the core has not yet
 * told what came of it.
 */
export const session = $state<{ problem: string; info: AppInfo | null; learnedAt: number; starting: boolean }>({
  problem: '',
  info: null,
  learnedAt: 0,
  starting: false,
});

/** Sends one command, clears the last problem first, and shows why if it is refused. True when the core made the change. Never rejects. */
async function write(command: string, args: Record<string, unknown>): Promise<boolean> {
  session.problem = '';
  try {
    await bridge().invoke(command, args);
    return true;
  } catch (error) {
    session.problem = settingProblem(error);
    return false;
  }
}

/** Changes one setting. The new value comes back from the core like any other change. */
export function set(name: string, value: unknown): Promise<boolean> {
  return write('set_setting', { path: name, value });
}

/**
 * Changes several settings at once, all or none (1 to 64): the first the core refuses is the answer, and nothing is changed. With `undo: 'style'` the
 * batch is a ready-made style: the core keeps it in the journal, and styles tried one after the other keep the first earlier value of each setting,
 * so that one Undo goes back to what there was before the first of them. Without it nothing is kept (the dock's looks).
 */
export function change(changes: readonly Change[], undo?: 'style'): Promise<boolean> {
  return write('change_settings', undo === undefined ? { changes } : { changes, undo });
}

/** Puts the usual values back in the named settings. The core refuses the whole of it for a name that is not to be reset, and can undo it. */
export function reset(names: readonly string[]): Promise<boolean> {
  return write('reset_settings', { paths: names });
}

/** Takes back what the last reset, style or loaded file changed, for each setting that still has the value the reset gave it. Nothing to take back is no error. */
export function undo(): Promise<boolean> {
  return write('undo_settings', {});
}

/**
 * The trial of the taskbar's absence, after a start with `--beside`. Start hides the taskbar for 20 seconds; the core counts, and it comes back by itself
 * unless Keep says otherwise. Put It Back brings it back now. The page is told what came of each by `info://changed` (`AppInfo.trialLeft`).
 * A refusal reaches the problem line like any other.
 */
export const startTrial = (): Promise<boolean> => write('start_taskbar_trial', {});
export const endTrial = (): Promise<boolean> => write('end_taskbar_trial', {});

/** Asks `get_info` again now, which is what a part does when it has waited for an `info://changed` that did not come (see `learnInfo`). */
let askAgain = (): void => undefined;
export const askInfoAgain = (): void => askAgain();

/**
 * Keep. A Keep that comes too late is refused because the core has ended the trial or is about to (its timer is the desk's, not ours), so the
 * question must not stay up on the word of a page that may be a moment behind: ask what became of it, and do not wait for the event.
 */
export async function keepTrial(): Promise<boolean> {
  const kept = await write('keep_taskbar_trial', {});
  if (!kept) askInfoAgain();
  return kept;
}

/** Learns `get_info` now and whenever the core says it changed. Called once by the window; returns the function that stops it. */
export function learnInfo(): () => void {
  const b = bridge();
  const learn = () =>
    void b
      .invoke<AppInfo>('get_info')
      .then((found) => {
        session.learnedAt = Date.now();
        session.info = found;
      })
      .catch(() => undefined);
  askAgain = learn;
  learn();
  const stop = b.listen('info://changed', learn);
  return () => {
    askAgain = () => undefined;
    void stop.then((off) => off());
  };
}
