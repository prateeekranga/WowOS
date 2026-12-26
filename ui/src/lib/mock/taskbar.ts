// The taskbar as the stand-in core plays it, in the three starts of the program (`src-tauri/src/options.rs`), so that the row "Hide the Windows
// taskbar" can be tried in a browser as it is in the program: the trial of a start with `--beside` (`src-tauri/src/trial.rs`, `commands.rs`), Keep, Put It
// Back, a trial that runs out, and each reason for leaving the taskbar alone (`src-tauri/src/desk.rs`). The clock is the stand-in's, as the real one
// is the core's: nothing here counts for a page.
//
// A page is opened on a start with `?mode=beside|full|safe` (`full` if none is said), and on the reason that the next try is refused with
// `?refuse=` one of the words of `REFUSALS`, or `starting` for the core that has not begun to run the desk yet.

import type { AppInfo } from '../types';

export type StartMode = AppInfo['mode'];
/** Why the taskbar is left alone: the words of `AppInfo.taskbar` that are no state of it. */
export type Refusal = Exclude<AppInfo['taskbar'], 'hidden' | 'shown' | 'for-now'>;

export const REFUSALS: readonly Refusal[] = ['no-taskbar', 'not-at-bottom', 'no-record', 'no-guard', 'unwatched', 'auto-hide', 'ghost'];

/** How long the trial lasts (`trial::LENGTH`). */
export const TRIAL_MS = 20_000;
/** What a page is told when the trial cannot begin yet or has run out before Keep (`TRIAL_STARTING` and `TRIAL_OVER` in `commands.rs`). */
export const TRIAL_STARTING = 'taskbar-trial:starting';
export const TRIAL_OVER = 'taskbar-trial:over';

/** The mode a page is opened on: `full` unless the address says one of the three. */
export function modeAsked(word: string | null): StartMode {
  return word === 'beside' || word === 'safe' ? word : 'full';
}

/** What the next try is refused for, from the address: a reason, `starting`, or none. */
export function refusalAsked(word: string | null): Refusal | 'starting' | null {
  if (word === 'starting') return word;
  return REFUSALS.find((refusal) => refusal === word) ?? null;
}

/** Why a trial cannot be started in a mode (`no_trial_because` in `commands.rs`), or null when it can. */
export function noTrialBecause(mode: StartMode, kept: boolean): string | null {
  if (mode === 'safe') return 'the taskbar is left alone in safe mode';
  if (mode === 'full') return 'a plain start hides the taskbar by its own switch, without a trial';
  return kept ? 'the taskbar is hidden already' : null;
}

export interface Taskbar {
  /** Switch on in a start with `--beside`. Answers at once; what came of it is told by `changed`, as the core does. */
  start(): void;
  /** Keep: the setting is made while the trial still runs, and the trial ends after it. Refused when the time was up; a second one is nothing. */
  keep(): void;
  /** Put It Back. With no trial it is nothing. */
  end(): void;
  /** The seconds left, rounded up, or null while no trial runs. */
  left(): number | null;
  /** What `get_info` says of the taskbar. */
  taskbar(): AppInfo['taskbar'];
  /** Whether the taskbar is away now, by the trial or by the setting. */
  away(): boolean;
  /** Show Windows Taskbar in the logo menu: it is there for now, whatever the settings say, and a trial is over (`Desk::show_for_now`). */
  showForNow(): void;
  /** What the settings say holds again (`Desk::follow_settings`). */
  followSettings(): void;
}

export interface TaskbarParts {
  mode: () => StartMode;
  /** What the next try is refused for. */
  refusal: () => Refusal | 'starting' | null;
  /** The two settings, as they are now. */
  settings: () => { inPlace: boolean; hideTaskbar: boolean };
  /** Writes `general.inPlace` = yes (what Keep does, which no page may do by itself). */
  keepInPlace: () => void;
  /** `info://changed`. */
  changed: () => void;
  now?: () => number;
}

export function startTaskbar(parts: TaskbarParts): Taskbar {
  // Read each time, so that a clock that is put forward after this was made (a test, a page that tries the end of the 20 seconds) is the one used.
  const now = parts.now ?? (() => Date.now());
  /** The moment the 20 seconds end, while a trial runs. */
  let end: number | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** The settings want it away, and the person wants to see it for now. Kept by nothing: a page that is opened anew has it away again. */
  let forNow = false;
  /** The reason of the last refused try, kept until the next one, as the desk keeps it. */
  let refused: Refusal | null = null;

  const running = () => end !== null && now() < end;
  const over = () => {
    clearTimeout(timer);
    end = null;
    parts.changed();
  };
  /** The reason that stands in the way of the taskbar going now. `starting` is no reason for that: it only turns down the start of a trial. */
  const blocked = (): Refusal | null => {
    const refusal = parts.refusal();
    return refusal === 'starting' ? null : refusal;
  };
  /** What the person has asked for: a plain start by its setting, one beside the taskbar by its own or by the trial that runs. */
  const wanted = () => {
    const mode = parts.mode();
    const held = parts.settings();
    return mode === 'full' ? held.hideTaskbar : mode === 'beside' && (held.inPlace || running());
  };
  const away = () => wanted() && !forNow && blocked() === null;

  return {
    start() {
      const why = noTrialBecause(parts.mode(), parts.settings().inPlace);
      if (why) throw new Error(why);
      if (parts.refusal() === 'starting') throw new Error(TRIAL_STARTING);
      if (running()) return;
      refused = blocked();
      if (refused === null) {
        end = now() + TRIAL_MS;
        timer = setTimeout(over, TRIAL_MS);
      }
      // Refused, the trial is over before it began, and the reason stands until the next try.
      parts.changed();
    },
    keep() {
      if (!running()) {
        if (parts.settings().inPlace) return;
        throw new Error(TRIAL_OVER);
      }
      parts.keepInPlace();
      over();
    },
    end() {
      if (end !== null) over();
    },
    left: () => (end !== null && now() < end ? Math.ceil((end - now()) / 1000) : null),
    away,
    showForNow() {
      const trial = end !== null;
      if (wanted() && !running()) forNow = true;
      if (trial) over();
      else parts.changed();
    },
    followSettings() {
      if (!forNow) return;
      forNow = false;
      parts.changed();
    },
    taskbar() {
      if (parts.mode() === 'safe') return 'shown';
      if (away()) return 'hidden';
      if (forNow) return 'for-now';
      // The reason of a try that was turned down stands until the next one only where there is a trial: a plain start forgets it with each change (`State::sync`).
      return (wanted() ? blocked() : null) ?? (parts.mode() === 'beside' ? refused : null) ?? 'shown';
    },
  };
}
