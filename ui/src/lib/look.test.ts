import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Look } from './look.svelte';

/** What the core was asked for, and how it answers. */
let asked: Record<string, unknown>[] = [];
let answer: () => Promise<void> = () => Promise.resolve();
/** The core says that the preview has gone. */
let closed: (ask: unknown) => void = () => undefined;
vi.mock('./bridge', () => ({
  bridge: () => ({
    invoke: (command: string, args: Record<string, unknown>) => {
      asked.push({ command, ...args });
      return answer();
    },
    listen: (event: string, handler: (payload: unknown) => void) => {
      if (event === 'quick://closed') closed = handler;
      return Promise.resolve(() => undefined);
    },
  }),
}));

describe('a preview of a file in a list of the page', () => {
  let look: Look;
  beforeEach(async () => {
    [asked, answer] = [[], () => Promise.resolve()];
    look = new Look();
    await look.connect();
  });

  it('is asked for by the place of the file, goes on to others and is put away', () => {
    expect([look.open, look.said]).toEqual([false, '']);
    look.start('Letter.txt', 7, 0);
    look.follow(7, 2);
    look.follow(8, 2);
    expect([look.open, look.said]).toEqual([true, 'Preview of Letter.txt']);
    look.close();
    expect([look.open, look.said]).toEqual([false, '']);
    expect(asked).toEqual([
      { command: 'preview_file', set: 7, row: 0, ask: 1 },
      { command: 'preview_file', set: 7, row: 2, ask: 2 },
      { command: 'preview_file', set: 8, row: 2, ask: 3 },
      { command: 'preview_file', ask: 4 },
    ]);
  });

  it('is not asked for twice, and not put away when there is none', () => {
    look.close();
    look.start('Letter.txt', 7, 0);
    look.follow(7, 0);
    expect(asked).toHaveLength(1);
  });

  it('is over when the core says so, which can be for a click in it', () => {
    look.start('Letter.txt', 7, 0);
    look.follow(7, 1);
    closed(2);
    expect(look.open).toBe(false);
    // The next one opens as ever.
    look.start('Letter.txt', 7, 1);
    expect([look.open, asked.length]).toEqual([true, 3]);
  });

  it('is not over for what the core says of an earlier one', () => {
    look.start('Letter.txt', 7, 0);
    look.close();
    look.start('Table.xlsx', 7, 1);
    for (const old of [1, 2, null, undefined, '3', {}]) closed(old);
    expect(look.open).toBe(true);
    closed(3);
    expect(look.open).toBe(false);
  });

  it('is over when the core does not have the list any more, unless something else was asked for since', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    answer = () => Promise.reject(new Error('stale'));
    look.start('Letter.txt', 7, 0);
    await vi.waitFor(() => expect(look.open).toBe(false));
    look.start('Letter.txt', 7, 0);
    answer = () => Promise.resolve();
    look.follow(8, 0);
    await new Promise((resolve) => setTimeout(resolve, 5));
    expect(look.open).toBe(true);
  });
});
