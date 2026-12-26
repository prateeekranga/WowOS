// The conversation between the core and the page of an overlay (`connectOverlay`), with a core that says what the test has it say.

import { beforeEach, describe, expect, it, vi } from 'vitest';
import { connectOverlay } from './overlay';
import type { SurfaceShow } from './types';

/** What the core was asked for, and what lets go of the answer to `surface_ready`. */
let asked: string[] = [];
let ready: () => void = () => undefined;
const hears = new Map<string, (payload: unknown) => unknown>();
vi.mock('./bridge', () => ({
  bridge: () => ({
    invoke: (command: string) => {
      asked.push(command);
      return command === 'surface_ready' ? new Promise<void>((resolve) => (ready = resolve)) : Promise.resolve();
    },
    listen: (event: string, handler: (payload: unknown) => unknown) => {
      hears.set(event, handler);
      return Promise.resolve(() => undefined);
    },
  }),
}));

const did: string[] = [];
vi.mock('./state.svelte', () => ({ holdState: () => did.push('hold'), freeState: () => did.push('free') }));

describe('the page of an overlay', () => {
  const say = (event: string) => hears.get(`surface://${event}`)!({} as SurfaceShow);
  const settled = () => new Promise((resolve) => setTimeout(resolve, 0));
  beforeEach(async () => {
    did.length = 0;
    asked = [];
    await connectOverlay({
      prepare: () => did.push('prepare'),
      reveal: () => did.push('reveal'),
      leave: () => did.push('leave'),
      hide: () => did.push('hide'),
    });
  });

  it('draws, comes in once its window is there, fades when it is put away, and is reset when its window has gone', async () => {
    const shown = say('show');
    await settled();
    // What was reported while the one before faded is there when this one is drawn.
    expect([asked, did]).toEqual([['surface_loaded', 'surface_ready'], ['free', 'prepare']]);
    ready();
    await shown;
    did.length = 0;
    say('leave');
    // Nothing that is reported changes it while it fades, and nothing is drawn with it before it has gone.
    expect(did).toEqual(['hold', 'leave']);
    say('hide');
    expect(did).toEqual(['hold', 'leave', 'hide', 'free']);
  });

  it('does not come in any more when it is put away before the core has answered', async () => {
    const shown = say('show');
    await settled();
    say('leave');
    ready();
    await shown;
    expect(did).toEqual(['free', 'prepare', 'hold', 'leave']);
  });

  it('comes in again when it is asked for while it fades', async () => {
    const first = say('show');
    await settled();
    ready();
    await first;
    say('leave');
    const second = say('show');
    await settled();
    ready();
    await second;
    expect(did).toEqual(['free', 'prepare', 'reveal', 'hold', 'leave', 'free', 'prepare', 'reveal']);
  });
});
