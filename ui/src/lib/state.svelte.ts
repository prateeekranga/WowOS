import type { Bridge } from './bridge';
import type { ShellState, StatePatch } from './types';

/**
 * The surface's copy of the core's state. `shell.s` is null until the first snapshot arrives;
 * after that it is patched in place as the core reports changes.
 */
export const shell = $state<{ s: ShellState | null }>({ s: null });

/** What the core has reported since `holdState`, the newest of each part. Null while every report is taken in as it comes. */
let held: StatePatch | null = null;

/**
 * From now on what the core reports is only kept. For a surface that has been closed and fades (`goodbye.rs`): it goes as it was left. The core lets go of
 * the Control Hub's readings at once, and they would turn to dashes under the eye; so would "Mute" in Search to "Unmute", when that is what was chosen.
 */
export function holdState(): void {
  held ??= {};
}

/** Takes in what was kept, and from now on every report as it comes. */
export function freeState(): void {
  const kept = held;
  held = null;
  if (kept && shell.s) Object.assign(shell.s, kept);
}

export async function connectState(bridge: Bridge): Promise<void> {
  // Subscribe first so that no change is lost between the snapshot and the subscription.
  const early: StatePatch[] = [];
  await bridge.listen<StatePatch>('shell://state', (patch) => {
    if (shell.s) Object.assign(held ?? shell.s, patch);
    else early.push(patch);
  });
  const snapshot = await bridge.invoke<ShellState>('get_state');
  shell.s = snapshot;
  for (const patch of early) Object.assign(shell.s, patch);
}
