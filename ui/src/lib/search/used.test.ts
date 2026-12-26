import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { boost, heaviest, LEARNED_ACTIONS, LEARNED_PLACES, learnable, learnedPoints, MOST_OFTEN, weightsOf, whatOf } from './used';

/** The core's own lists, read from its source: the page's must say the same, or it would send what is refused and believe what the core never kept. */
const core = readFileSync(new URL('../../../../src-tauri/src/used.rs', import.meta.url), 'utf8');
const listIn = (name: string): string[] => {
  const body = new RegExp(`const ${name}: \\[&str; \\d+\\] =\\s*\\[([^\\]]*)\\]`).exec(core)?.[1] ?? '';
  return [...body.matchAll(/"([^"]+)"/g)].map((m) => m[1]!);
};

describe('what may be learned', () => {
  it('is what the core would keep: its places and its actions, word for word', () => {
    expect(LEARNED_PLACES).toEqual(listIn('PLACES'));
    expect(LEARNED_ACTIONS).toEqual(listIn('ACTIONS'));
    expect(listIn('PLACES')).toHaveLength(3);
    expect(listIn('ACTIONS')).toHaveLength(8);
  });

  it('takes an app, a dock place, a page of Windows Settings and eight actions', () => {
    for (const what of ['app:notes', 'app:C:\\Program Files\\Paint\\paint.exe', 'item:files', 'item:downloads', 'item:bin', 'setting:ms-settings:display', 'setting:ms-settings:network-wifi']) {
      expect(learnable(what), what).toBe(true);
    }
    for (const id of LEARNED_ACTIONS) expect(learnable(`action:${id}`), id).toBe(true);
  });

  it('refuses a file, a window, a sum, the web, power, quitting, a folder of the dock, an address and anything odd', () => {
    for (const what of [
      '',
      'file:1:0',
      'window:7',
      'sum',
      'web',
      'address',
      'action:shut-down',
      'action:restart',
      'action:sleep',
      'action:sign-out',
      'action:lock',
      'action:quit',
      'action:empty-bin',
      'item:folder:1',
      'item:grid',
      'setting:https://example.com',
      'setting:ms-settings:',
      'setting:ms-settings:a b',
      'app:',
      'app',
      'own:dock',
      'app:x\u0001',
      `app:${'x'.repeat(300)}`,
    ]) {
      expect(learnable(what), what).toBe(false);
    }
  });

  it('is said for a row only when its key is the word of what it runs', () => {
    expect(whatOf({ key: 'app:notes', run: { do: 'app', id: 'notes' } })).toBe('app:notes');
    expect(whatOf({ key: 'item:bin', run: { do: 'item', id: 'bin' } })).toBe('item:bin');
    expect(whatOf({ key: 'setting:ms-settings:sound', run: { do: 'uri', uri: 'ms-settings:sound' } })).toBe('setting:ms-settings:sound');
    expect(whatOf({ key: 'action:toggle-theme', run: { do: 'action', id: 'toggle-theme' } })).toBe('action:toggle-theme');
    // The rows that stay out of it, and a row whose key says one thing and does another.
    expect(whatOf({ key: 'action:shut-down', run: { do: 'action', id: 'shut-down' } })).toBeNull();
    expect(whatOf({ key: 'action:quit', run: { do: 'action', id: 'quit' } })).toBeNull();
    expect(whatOf({ key: 'action:toggle-mute', run: { do: 'status', command: 'toggle-mute' } })).toBeNull();
    expect(whatOf({ key: 'own:dock', run: { do: 'action', id: 'settings:dock' } })).toBeNull();
    expect(whatOf({ key: 'window:7', run: { do: 'window', id: 7 } })).toBeNull();
    expect(whatOf({ key: 'file:1:0', run: { do: 'file', set: 1, row: 0 } })).toBeNull();
    expect(whatOf({ key: 'web', run: { do: 'uri', uri: 'https://www.bing.com/search?q=x' } })).toBeNull();
    expect(whatOf({ key: 'app:notes', run: { do: 'action', id: 'shut-down' } })).toBeNull();
    expect(whatOf({ key: 'app-quit:notes', run: { do: 'app-command', command: 'quit', id: 'notes' } })).toBeNull();
  });
});

describe('weightsOf', () => {
  it('keeps what may be learned with its weight, and leaves out the rest', () => {
    const weights = weightsOf([
      { what: 'app:notes', weight: 4 },
      { what: 'action:shut-down', weight: 90 },
      { what: 'file:1:0', weight: 9 },
      { what: 'app:paint', weight: 0 },
      { what: 'app:calc', weight: Number.NaN },
      { what: 'app:sticky', weight: -2 },
      { what: 'item:files', weight: 1.5 },
    ]);
    expect([...weights]).toEqual([
      ['app:notes', 4],
      ['item:files', 1.5],
    ]);
    expect(weightsOf(undefined).size).toBe(0);
    expect(weightsOf([]).size).toBe(0);
  });
});

describe('what habit is worth', () => {
  it('is nothing for nothing, rises with every use, and never reaches the most', () => {
    expect(boost(0)).toBe(0);
    expect(boost(-1)).toBe(0);
    expect(boost(1)).toBeCloseTo(3.5, 5);
    expect(boost(3)).toBeCloseTo(7, 5);
    let last = 0;
    for (const weight of [1, 2, 5, 10, 50, 1000, 1e9]) {
      expect(boost(weight)).toBeGreaterThan(last);
      expect(boost(weight)).toBeLessThan(14);
      last = boost(weight);
    }
  });

  it('is added in full to a name that begins with the text, and only up to just below a beginning for one that does not', () => {
    // 89.6 is "pai" for "Paint": it begins with the text.
    expect(learnedPoints(89.6, 3)).toBeCloseTo(96.6, 5);
    expect(learnedPoints(89.6, undefined)).toBe(89.6);
    // 74 (the start of a later word) with the most habit can give: below the least that a beginning scores (80).
    expect(learnedPoints(74, 1e9)).toBeLessThan(80);
    expect(learnedPoints(60, 1e9)).toBeLessThan(80);
    expect(learnedPoints(60, 1e9)).toBeGreaterThan(60);
    // A match that already is as high as the cap is not lowered by habit.
    expect(learnedPoints(79.5, 1e9)).toBe(79.5);
    expect(learnedPoints(0, 5)).toBe(0);
  });
});

describe('heaviest', () => {
  const rows = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h'].map((key) => ({ key }));

  it('puts the heaviest first, keeps the order of the others when weights are equal, and takes no row of weight nothing', () => {
    const weights = new Map([
      ['c', 5],
      ['a', 2],
      ['b', 2],
    ]);
    expect(heaviest(rows, weights).map((row) => row.key)).toEqual(['c', 'a', 'b']);
  });

  it('shows no more than six', () => {
    const weights = new Map(rows.map((row, i) => [row.key, 10 - i] as const));
    expect(heaviest(rows, weights)).toHaveLength(MOST_OFTEN);
    expect(MOST_OFTEN).toBe(6);
    expect(heaviest(rows, weights, 2).map((row) => row.key)).toEqual(['a', 'b']);
  });
});
