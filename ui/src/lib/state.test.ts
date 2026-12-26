// The page's copy of the core's state (`state.svelte.ts`): what is reported is taken in as it comes, and held back while a surface fades.

import { beforeEach, describe, expect, it } from 'vitest';
import type { Bridge } from './bridge';
import { connectState, freeState, holdState, shell } from './state.svelte';
import type { ShellState, StatePatch } from './types';

const said = (volume: number, awake: boolean) => ({ status: { volume, awake } }) as unknown as StatePatch;
const START = { ...said(10, false), front: { name: 'Notes' } } as unknown as ShellState;

describe('what the core reports', () => {
  let report: (patch: StatePatch) => void;
  let answer: (state: ShellState) => void;
  const shows = () => [(shell.s!.status as unknown as { volume: number }).volume, shell.s!.front.name];

  beforeEach(async () => {
    freeState();
    shell.s = null;
    const bridge = {
      listen: (_event: string, handler: (patch: StatePatch) => void) => {
        report = handler;
        return Promise.resolve(() => undefined);
      },
      invoke: () => new Promise((resolve) => (answer = resolve as typeof answer)),
    } as unknown as Bridge;
    const connected = connectState(bridge);
    // Said before the first answer has come: it is newer than that.
    await Promise.resolve();
    report(said(20, false));
    answer(structuredClone(START));
    await connected;
  });

  it('is taken in as it comes, also what came before the first answer', () => {
    expect(shows()).toEqual([20, 'Notes']);
    report(said(30, false));
    expect(shows()).toEqual([30, 'Notes']);
  });

  it('is only kept while it is held, and the newest of each part is taken in afterwards', () => {
    holdState();
    report(said(40, false));
    report({ front: { name: 'Mail' } } as unknown as StatePatch);
    // A second time changes nothing: what is kept stays kept.
    holdState();
    report(said(50, true));
    expect(shows()).toEqual([20, 'Notes']);
    freeState();
    expect(shows()).toEqual([50, 'Mail']);
    report(said(60, true));
    expect(shows()).toEqual([60, 'Mail']);
    // Nothing old comes back.
    freeState();
    expect(shows()).toEqual([60, 'Mail']);
  });
});
