import { readFileSync } from 'node:fs';
import { beforeEach, describe, expect, it, vi } from 'vitest';

type Listener = (event: { payload: unknown }) => void;

// The window stand-in: remembers who listens to what, and can fail the way a closed window does.
const heard = new Map<string, Listener>();
const listenCalls: string[] = [];
let listenFails: Error | null = null;

vi.mock('@tauri-apps/api/core', () => ({
  convertFileSrc: (key: string, scheme: string) => `http://${scheme}.localhost/${encodeURIComponent(key)}`,
  invoke: vi.fn(async () => undefined),
}));

vi.mock('@tauri-apps/api/webviewWindow', () => ({
  getCurrentWebviewWindow: () => ({
    listen: async (event: string, handler: Listener) => {
      listenCalls.push(event);
      if (listenFails) throw listenFails;
      heard.set(event, handler);
      return () => heard.delete(event);
    },
  }),
}));

const { createTauriBridge } = await import('./tauri');
const { bump, versionOf } = await import('../icon-version.svelte');
const { shell } = await import('../state.svelte');
const { initialState } = await import('../mock/data');

function send(payload: unknown): void {
  const handler = heard.get('icons://changed');
  if (!handler) throw new Error('nobody listens to icons://changed');
  handler({ payload });
}

beforeEach(() => {
  shell.s = null;
  heard.clear();
  listenCalls.length = 0;
  listenFails = null;
});

describe('the address of an icon', () => {
  it('has the size and no version for a key the core never told', () => {
    const bridge = createTauriBridge('dock');
    expect(bridge.iconUrl('plain-app', 47.6)).toBe('http://icon.localhost/plain-app?s=48');
  });

  it('gets &v=<n> once the key was told, and the number goes up with each telling', () => {
    const bridge = createTauriBridge('grid');
    const before = bridge.iconUrl('told-app', 64);
    bump(['told-app']);
    expect(bridge.iconUrl('told-app', 64)).toBe(`${before}&v=1`);
    bump(['told-app']);
    expect(bridge.iconUrl('told-app', 64)).toBe(`${before}&v=2`);
  });

  it('changes only for the key that was told', () => {
    const bridge = createTauriBridge('search');
    const other = bridge.iconUrl('other-app', 32);
    bump(['some-told-app']);
    expect(bridge.iconUrl('other-app', 32)).toBe(other);
    expect(other).not.toContain('&v=');
  });

  it('keeps a type key whole in the address', () => {
    const bridge = createTauriBridge('search');
    expect(bridge.iconUrl('ext:txt', 32)).toBe('http://icon.localhost/ext%3Atxt?s=32');
    bump(['ext:txt']);
    expect(bridge.iconUrl('ext:txt', 32)).toBe('http://icon.localhost/ext%3Atxt?s=32&v=1');
  });
});

describe('the look in the address of an icon', () => {
  const stateWith = (appIcons: 'shape' | 'plain') => {
    const s = initialState();
    s.settings.appearance.appIcons = appIcons;
    return s;
  };

  it('is &look=shape when the person has the apps on tiles, and nothing at all otherwise: that is the address of every picture before looks', () => {
    const bridge = createTauriBridge('dock');
    shell.s = stateWith('shape');
    expect(bridge.iconUrl('look-app', 64)).toBe('http://icon.localhost/look-app?s=64&look=shape');
    shell.s = stateWith('plain');
    expect(bridge.iconUrl('look-app', 64)).toBe('http://icon.localhost/look-app?s=64');
  });

  it('changes when the setting does, in the same bridge and with no new one made, so that a page that is open asks for the other picture', () => {
    const bridge = createTauriBridge('grid');
    shell.s = stateWith('plain');
    const before = bridge.iconUrl('switch-app', 32);
    shell.s.settings.appearance.appIcons = 'shape';
    expect(bridge.iconUrl('switch-app', 32)).not.toBe(before);
    shell.s.settings.appearance.appIcons = 'plain';
    expect(bridge.iconUrl('switch-app', 32)).toBe(before);
  });

  it('comes before the number of the telling, which goes last as it always did', () => {
    const bridge = createTauriBridge('search');
    shell.s = stateWith('shape');
    bump(['both-app']);
    expect(bridge.iconUrl('both-app', 16)).toBe('http://icon.localhost/both-app?s=16&look=shape&v=1');
  });
});

describe('listening for icons://changed', () => {
  it('is registered once, when the bridge is made, and not for anything else', () => {
    createTauriBridge('dock');
    expect(listenCalls).toEqual(['icons://changed']);
  });

  it('bumps the keys that were told', () => {
    createTauriBridge('dock');
    send({ keys: ['heard-a', 'heard-b'] });
    expect(versionOf('heard-a')).toBe(1);
    expect(versionOf('heard-b')).toBe(1);
    send({ keys: ['heard-a'] });
    expect(versionOf('heard-a')).toBe(2);
    expect(versionOf('heard-b')).toBe(1);
  });

  it('ignores a payload that is not { keys: string[] }', () => {
    createTauriBridge('dock');
    for (const payload of [undefined, null, 'heard-x', { keys: 'heard-x' }, { keys: ['heard-x', 3] }, ['heard-x']]) {
      send(payload);
    }
    expect(versionOf('heard-x')).toBe(0);
  });

  it('logs when the listening cannot be set up, and the bridge still works', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    listenFails = new Error('window is gone');
    const bridge = createTauriBridge('bar');
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(warn).toHaveBeenCalledTimes(1);
    expect(bridge.iconUrl('still-works', 16)).toBe('http://icon.localhost/still-works?s=16');
    warn.mockRestore();
  });
});

describe('the address of a small picture', () => {
  const bridge = () => createTauriBridge('settings');
  const design = { design: 'haze', palette: 'blue', dark: true, seed: 42, width: 320, height: 200, hue: -30 };

  it('is written by hand as the core reads it: plain slashes, the sizes and the hue in the query', () => {
    expect(bridge().paintUrl(design)).toBe('http://paint.localhost/haze/blue/dark/42?w=320&h=200&hue=-30');
    expect(bridge().paintUrl({ ...design, dark: false, hue: undefined })).toBe('http://paint.localhost/haze/blue/light/42?w=320&h=200&hue=0');
    expect(bridge().paintUrl({ now: 1, width: 300, height: 200 })).toBe('http://paint.localhost/now/1?w=300&h=200');
  });

  it('never goes through convertFileSrc, which writes every slash as %2F and would leave every picture missing in the program', () => {
    const source = readFileSync(new URL('./tauri.ts', import.meta.url), 'utf8');
    expect(source).not.toMatch(/convertFileSrc\([^)]*paint/);
    expect(source).toMatch(/paintUrl:\s*paintAddress/);
    expect(bridge().paintUrl(design)).not.toContain('%2F');
  });

  it('asks again with &v=<number>, which the core ignores, and only when told to', () => {
    expect(bridge().paintUrl(design)).not.toContain('&v=');
    expect(bridge().paintUrl(design, 3)).toBe('http://paint.localhost/haze/blue/dark/42?w=320&h=200&hue=-30&v=3');
    expect(bridge().paintUrl({ now: 0, width: 160, height: 100 }, 0)).toBe('http://paint.localhost/now/0?w=160&h=100&v=0');
  });

  it('keeps the numbers where the core would bring them: at most 640 a side, a seed of 1 to 1,000,000, a hue of -180 to 180', () => {
    expect(bridge().paintUrl({ ...design, width: 9999, height: 0, hue: 900, seed: 0 })).toBe('http://paint.localhost/haze/blue/dark/1?w=640&h=1&hue=180');
    expect(bridge().paintUrl({ ...design, width: 2.4, height: 1.6, hue: -900, seed: 99_999_999_999 })).toBe('http://paint.localhost/haze/blue/dark/1000000?w=2&h=2&hue=-180');
    expect(bridge().paintUrl({ now: 0, width: Number.NaN, height: 700 })).toBe('http://paint.localhost/now/0?w=1&h=640');
  });

  it('does not carry what only the stand-in uses', () => {
    expect(bridge().paintUrl({ now: 0, width: 160, height: 100, likeness: design })).toBe('http://paint.localhost/now/0?w=160&h=100');
  });

  // The Rust test that reads the addresses (`the_address_of_a_design_is_read_with_its_words_its_seed_its_size_and_its_hue` in `wallpapers.rs`) holds
  // what the core reads. The same examples go through the builder here, and what comes out is read by a copy of `ask_of` and must be what the Rust
  // test says it reads: so the two cannot drift apart without one of the tests saying so.
  const rust = readFileSync(new URL('../../../../src-tauri/src/wallpapers.rs', import.meta.url), 'utf8');

  /** `ask_of` of `wallpapers.rs`, in the part that matters for an address of a design: the path without its first slash and the query. */
  function read(path: string, query: string): Record<string, unknown> | null {
    const number = (key: string) => {
      for (const pair of query.split('&')) {
        const value = pair.startsWith(`${key}=`) ? Number(pair.slice(key.length + 1)) : Number.NaN;
        if (Number.isInteger(value)) return value;
      }
      return undefined;
    };
    const side = (key: string) => {
      const n = number(key);
      return n === undefined ? undefined : Math.min(640, Math.max(1, n));
    };
    const parts = path.replace(/^\/+/, '').split('/');
    const [design, palette, scheme, seed] = parts;
    if (parts.length !== 4 || !/^[a-z]{1,16}$/.test(design!) || !/^[a-z]{1,16}$/.test(palette!) || !['dark', 'light'].includes(scheme!) || !/^-?\d+$/.test(seed!)) return null;
    const width = side('w');
    const height = side('h');
    if (width === undefined || height === undefined) return null;
    return {
      design,
      palette,
      dark: scheme === 'dark',
      seed: Math.min(1_000_000, Math.max(1, Number(seed))),
      width,
      height,
      hue: Math.min(180, Math.max(-180, number('hue') ?? 0)),
    };
  }

  const examples = [
    ...rust.matchAll(/ask_of\("([^"]*)", Some\("([^"]*)"\)\),\s*Some\(design\("(\w+)", "(\w+)", (true|false), ([\d_]+), (\d+), (\d+), (-?\d+)\)\)/g),
  ].map((m) => ({
    path: m[1]!,
    query: m[2]!,
    // The Rust test writes a long number with underscores.
    ask: { design: m[3]!, palette: m[4]!, dark: m[5] === 'true', seed: Number(m[6]!.replaceAll('_', '')), width: Number(m[7]), height: Number(m[8]), hue: Number(m[9]) },
  }));

  it('finds the examples of the Rust test, so that it checks something', () => {
    expect(examples.length).toBeGreaterThanOrEqual(4);
    expect(rust).toContain('fn the_address_of_a_design_is_read_with_its_words_its_seed_its_size_and_its_hue');
  });

  it('is read by the core as the pictures it was built for, for every example of the Rust test', () => {
    for (const { ask, query, path } of examples) {
      const built = new URL(bridge().paintUrl(ask));
      expect(built.origin, path).toBe('http://paint.localhost');
      expect(read(built.pathname, built.search.slice(1)), `${path}?${query} built as ${built.href}`).toEqual(ask);
    }
  });

  it('is exactly the address of the first example, query and all', () => {
    const first = examples[0]!;
    expect(bridge().paintUrl(first.ask)).toBe(`http://paint.localhost${first.path}?${first.query}`);
  });
});
