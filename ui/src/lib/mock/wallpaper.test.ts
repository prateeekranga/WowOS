import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Settings, WallpaperInfo } from '../types';
import { defaultSettings, initialState } from './data';
import {
  BACK_MS,
  BUSY,
  DRAW_MS,
  MOST_MADE,
  NOTHING_SAVED,
  NO_RECORD,
  SAFE,
  SAVE_SIZES,
  SAVE_STEPS,
  SAVE_STEP_MS,
  SIZE_REFUSED,
  madeOf,
  anyOf,
  chosenSet,
  copyPixels,
  mockDesigns,
  mockShowsAll,
  mockWallpaper,
  todayNumber,
  nextSeed,
  savedNameOf,
  sizeOf,
  startOfWallpaper,
  startWallpapers,
  wallpaperAccentOf,
  type MockWallpapers,
  type WallpaperHow,
} from './wallpaper';

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const displays = initialState().displays;
type Wallpaper = Settings['wallpaper'];
const drawn = (change: Partial<Wallpaper> = {}): Wallpaper => ({ ...defaultSettings().wallpaper, source: 'drawn', ...change });
const windows = (): Wallpaper => defaultSettings().wallpaper;

describe('the designs that the stand-in offers', () => {
  it('are those of the painter, each with the sets of colours that were painted for it and no others, in the painter order', () => {
    const designs = mockDesigns();
    expect(designs.map(({ id }) => id)).toEqual(['haze', 'ridges', 'silk', 'paper', 'ribbons', 'night', 'shallows', 'sands']);
    expect(designs.map(({ palettes }) => palettes.map(({ id }) => id))).toEqual([
      ['blue', 'rose', 'green', 'violet'],
      ['blue', 'rose', 'green'],
      ['blue', 'rose', 'graphite'],
      ['rose', 'green', 'blue'],
      ['blue', 'green'],
      ['blue', 'violet'],
      ['blue', 'green'],
      ['sand', 'rose'],
    ]);
    for (const { palettes } of designs) {
      for (const { light, dark } of palettes) {
        expect([light.length, dark.length]).toEqual([5, 5]);
        for (const colour of [...light, ...dark]) expect(colour).toMatch(/^#[0-9a-f]{6}$/);
      }
    }
  });

  it('are the painter, to the colour, all eight of them: the list is read out of `palettes.rs` and held to it', () => {
    const file = readFileSync(fileURLToPath(new URL('../../../../crates/wowos-paint/src/palettes.rs', import.meta.url)), 'utf8');
    const disc = new Map([...file.matchAll(/Design::(\w+) => \[([\d, ]+)\]/g)].map(([, design, places]) => [design!.toLowerCase(), places!.split(',').map(Number)]));
    const constOf = new Map([...file.matchAll(/Design::(\w+) => ([A-Z]+),/g)].map(([, design, name]) => [design!.toLowerCase(), name!]));
    const colours = (list: string) => list.split(',').map((hex) => hex.trim()).filter(Boolean).map((hex) => `#${hex.slice(2).toLowerCase()}`);
    const expected = [...constOf].map(([design, name]) => {
      const body = file.match(new RegExp(`const ${name}: &\\[Set\\] = &\\[([\\s\\S]*?)\\n\\];`))![1]!;
      const sets = [...body.matchAll(/palette: Palette::(\w+),\s*light: &\[([^\]]*)\],\s*dark: &\[([^\]]*)\]/g)];
      const pick = (list: string) => disc.get(design)!.map((place) => colours(list)[place]!);
      return { id: design, palettes: sets.map(([, palette, light, dark]) => ({ id: palette!.toLowerCase(), light: pick(light!), dark: pick(dark!) })) };
    });
    // The painter shows its designs in the order of `Design::ALL`, and the sets of each in the order of its list.
    const order = readFileSync(fileURLToPath(new URL('../../../../crates/wowos-paint/src/order.rs', import.meta.url)), 'utf8')
      .match(/pub const ALL: \[Design; \d+\] = \[([^\]]*)\]/)![1]!
      .split(',')
      .map((one) => one.trim().replace('Design::', '').toLowerCase())
      .filter(Boolean);
    expect(order).toEqual(['haze', 'ridges', 'silk', 'paper', 'ribbons', 'night', 'shallows', 'sands']);
    expect(expected.map(({ id }) => id).sort()).toEqual([...order].sort());
    expect(expected.every(({ palettes }) => palettes.length >= 2)).toBe(true);
    expect(mockDesigns(true)).toEqual(order.map((id) => expected.find((design) => design.id === id)));
    // What is offered is what `palettes.rs` does not list as waiting for the person's word: all of them, as nothing waits now.
    const waiting = [...file.match(/const WAITING: \[Design; \d+\] = \[([^\]]*)\]/)![1]!.matchAll(/Design::(\w+)/g)].map(([, design]) => design!.toLowerCase());
    expect(waiting).toEqual([]);
    expect(mockDesigns().map(({ id }) => id)).toEqual(order.filter((id) => !waiting.includes(id)));
  });

  it('are all eight, with `?designs=all` and without, and fresh each time', () => {
    expect(mockShowsAll()).toBe(false);
    expect(mockDesigns().map(({ id }) => id)).toEqual(['haze', 'ridges', 'silk', 'paper', 'ribbons', 'night', 'shallows', 'sands']);
    vi.stubGlobal('location', { search: '?designs=all' });
    expect(mockShowsAll()).toBe(true);
    expect(mockDesigns().map(({ id }) => id)).toEqual(['haze', 'ridges', 'silk', 'paper', 'ribbons', 'night', 'shallows', 'sands']);
    for (const odd of ['?designs=All', '?designs=', '?design=all', '']) {
      vi.stubGlobal('location', { search: odd });
      expect(mockShowsAll(), odd).toBe(false);
    }
  });

  it('give the later designs their own sets: sand for sands, and no set that the painter does not have', () => {
    const sets = Object.fromEntries(mockDesigns(true).map(({ id, palettes }) => [id, palettes.map(({ id: palette }) => palette)]));
    expect(sets).toMatchObject({ ribbons: ['blue', 'green'], night: ['blue', 'violet'], shallows: ['blue', 'green'], sands: ['sand', 'rose'] });
  });

  it('differ from each other, light from dark, and a set from the next', () => {
    const [haze, ridges] = mockDesigns();
    expect(haze!.palettes[0]).not.toEqual(ridges!.palettes[0]);
    expect(haze!.palettes[0]!.light).not.toEqual(haze!.palettes[0]!.dark);
    expect(haze!.palettes[0]).not.toEqual(haze!.palettes[1]);
  });

  it('are fresh each time, so that a page cannot change what the next one is given', () => {
    mockDesigns()[0]!.palettes[0]!.light[0] = '#000000';
    expect(mockDesigns()[0]!.palettes[0]!.light[0]).toBe('#c9e0f7');
  });
});

describe('the set of colours that the picture on the stage has', () => {
  const wallpaper = (change: Partial<Wallpaper> = {}): Wallpaper => ({ ...drawn(), ...change });

  it('is none while the wallpaper is Windows own', () => {
    expect(chosenSet(windows(), 'dark')).toBeNull();
    expect(chosenSet({ ...windows(), design: 'ridges', palette: 'rose' }, 'light')).toBeNull();
  });

  it('is the five colours of the set for light or for dark, as the scheme says, and the scheme of the theme where it says theme', () => {
    const rose = mockDesigns()[1]!.palettes[1]!;
    expect(chosenSet(wallpaper({ design: 'ridges', palette: 'rose', scheme: 'light' }), 'dark')).toEqual({ design: 'ridges', palette: 'rose', scheme: 'light', colours: rose.light, seed: 1 });
    expect(chosenSet(wallpaper({ design: 'ridges', palette: 'rose', scheme: 'dark' }), 'light')!.colours).toEqual(rose.dark);
    expect(chosenSet(wallpaper({ design: 'ridges', palette: 'rose', scheme: 'theme' }), 'dark')!.colours).toEqual(rose.dark);
    expect(chosenSet(wallpaper({ design: 'ridges', palette: 'rose', scheme: 'theme' }), 'light')!.colours).toEqual(rose.light);
  });

  it('is the first set of a design that lacks the palette that was chosen, and nothing is written back', () => {
    const wanted = wallpaper({ design: 'silk', palette: 'violet', scheme: 'light', seed: 9 });
    const before = structuredClone(wanted);
    const chosen = chosenSet(wanted, 'dark')!;
    expect(chosen).toMatchObject({ design: 'silk', palette: 'blue', colours: mockDesigns()[2]!.palettes[0]!.light, seed: 9 });
    expect(wanted).toEqual(before);
    expect(chosenSet(wallpaper({ design: 'haze', palette: 'graphite' }), 'dark')!.palette).toBe('blue');
    expect(chosenSet(wallpaper({ design: 'paper', palette: 'blue' }), 'dark')!.palette).toBe('blue');
    expect(chosenSet(wallpaper({ design: 'paper', palette: 'violet' }), 'dark')!.palette).toBe('rose');
  });
});

describe('another seed', () => {
  it('is the same sum as the real core has, and another number in range, whatever comes in', () => {
    // 1 * 48271 + 11 = 48282, and 1 is added to the rest of its division by 1,000,000.
    expect(nextSeed(1)).toBe(48_283);
    expect(nextSeed(5)).toBe(((5 * 48_271 + 11) % 1_000_000) + 1);
    for (const seed of [0, 1, 2, 999_999, 1_000_000, 1_000_001, Number.NaN, 2.7]) {
      const next = nextSeed(seed);
      expect(next).toBeGreaterThanOrEqual(1);
      expect(next).toBeLessThanOrEqual(1_000_000);
      expect(Number.isInteger(next)).toBe(true);
      expect(next).not.toBe(seed);
    }
  });

  it('does not come round again within the first hundred times', () => {
    const seen = new Set<number>();
    let seed = 1;
    for (let at = 0; at < 100; at += 1) {
      expect(seen.has(seed), `${seed} came twice`).toBe(false);
      seen.add(seed);
      seed = nextSeed(seed);
    }
  });
});

describe('the switches in the page address', () => {
  it('says how the wallpaper is, and usual for anything else', () => {
    for (const how of ['other', 'refused', 'safe', 'spotlight', 'kept', 'empty', 'gone']) {
      vi.stubGlobal('location', { search: `?wallpaper=${how}` });
      expect(mockWallpaper()).toBe(how);
    }
    for (const odd of ['?wallpaper=Safe', '?wallpaper=Spotlight', '?wallpaper=Kept', '?wallpaper=', '?wallpaper=usual', '?wallpapers=safe', '']) {
      vi.stubGlobal('location', { search: odd });
      expect(mockWallpaper(), odd).toBe('usual');
    }
  });

  it('can take the accent of the wallpaper away', () => {
    expect(wallpaperAccentOf(windows())).toMatch(/^#[0-9a-f]{6}$/);
    vi.stubGlobal('location', { search: '?accent=none' });
    expect(wallpaperAccentOf(windows())).toBeNull();
    expect(wallpaperAccentOf(drawn())).toBeNull();
    expect(initialState().appearance.wallpaperAccent).toBeNull();
  });
});

describe('the accent of the wallpaper', () => {
  it('follows the set of colours of a drawn picture, and is the picture of the stand-in own otherwise', () => {
    const colours = (['blue', 'green', 'rose', 'violet', 'graphite'] as const).map((palette) => wallpaperAccentOf(drawn({ palette })));
    expect(new Set(colours).size).toBe(5);
    expect(wallpaperAccentOf(windows())).not.toBe(wallpaperAccentOf(drawn()));
    expect(wallpaperAccentOf(windows())).toBe(wallpaperAccentOf({ ...windows(), palette: 'rose' }));
  });
});

describe('what the page is told at the start', () => {
  it('is that nothing is drawn, with the designs, one entry for each display and nothing saved', () => {
    const info = startOfWallpaper(displays, windows(), 'usual');
    expect(info).toEqual({
      designs: mockDesigns(),
      displays: [{ width: 1536, height: 960, ours: false }],
      state: 'idle',
      folder: null,
      problem: null,
      canRestore: false,
      spotlight: false,
      last: [],
      saving: null,
      saved: null,
    });
  });

  it('is that the picture is WowOS own when the source is drawn, and that it can be put back', () => {
    const info = startOfWallpaper(displays, drawn({ seed: 77 }), 'usual');
    expect(info.displays.map(({ ours }) => ours)).toEqual([true]);
    expect(info).toMatchObject({ canRestore: true, state: 'idle', last: [{ design: 'haze', palette: 'blue', seed: 77, hue: 0 }] });
  });

  it('has a row for each display, and names the state of the switch', () => {
    const two = initialState().displays.concat({ ...displays[0]!, id: 'MOCK-2', bounds: { x: 1536, y: 0, width: 2560, height: 1440 } });
    expect(startOfWallpaper(two, windows(), 'usual').displays.map(({ width, height }) => [width, height])).toEqual([[1536, 960], [2560, 1440]]);
    for (const how of ['other', 'refused', 'safe'] as const) {
      const info = startOfWallpaper(displays, drawn(), how);
      // The picture on the desktop is not WowOS's in any of these. Where another was chosen over WowOS's, what was there before can be put back and
      // WowOS's picture can be gone back to; in the others WowOS has put nothing up.
      expect([info.state, info.canRestore, info.displays[0]!.ours, info.last.length]).toEqual([how, how === 'other', false, how === 'other' ? 1 : 0]);
      expect(info.spotlight, how).toBe(false);
    }
  });

  it('is that WowOS own picture is up over Windows Spotlight, which can be put back, in the one case where the switch says spotlight', () => {
    const info = startOfWallpaper(displays, windows(), 'spotlight');
    expect(info).toMatchObject({ state: 'idle', canRestore: true, spotlight: true, displays: [{ ours: true }], last: [{ seed: 1 }] });
    // A person whose picture was up before WowOS's is not told of Spotlight.
    expect(startOfWallpaper(displays, drawn(), 'usual').spotlight).toBe(false);
  });

  it('is that a putting back did not work on every display: refused, the first display still WowOS\'s, and the old picture kept', () => {
    const two = initialState().displays.concat({ ...displays[0]!, id: 'MOCK-2', bounds: { x: 1536, y: 0, width: 2560, height: 1440 } });
    for (const [list, ours] of [[displays, [true]], [two, [true, false]]] as const) {
      const info = startOfWallpaper(list, windows(), 'kept');
      expect(info.displays.map((display) => display.ours)).toEqual(ours);
      expect(info).toMatchObject({ state: 'refused', canRestore: true, spotlight: false, last: [{ seed: 1 }] });
    }
  });
});

describe('what a size is and what a copy is called', () => {
  it('is one of five words, none, or a refusal in words', () => {
    expect(SAVE_SIZES.map((size) => sizeOf(size))).toEqual(SAVE_SIZES);
    expect([sizeOf(null), sizeOf(undefined)]).toEqual([null, null]);
    for (const odd of ['2k', '4K', '', 4, {}, false]) expect(() => sizeOf(odd), String(odd)).toThrow(SIZE_REFUSED);
  });

  it('has a name that says the picture, its colors, light or dark, the pixels and the seed, as the core names it, and no place', () => {
    const name = savedNameOf(drawn({ design: 'silk', palette: 'rose', seed: 9 }), '4k');
    expect(name).toBe('Silk rose dark 3840x2160 seed 9.png');
    expect(name).not.toMatch(/[\\/:]/);
    expect(savedNameOf(drawn({ design: 'paper', palette: 'green', seed: 2 }), 'display', { width: 1536, height: 960 }, false)).toBe('Paper green light 1536x960 seed 2.png');
    // A copy above 3840 by 2160 pixels is a JPEG, as the core writes it.
    expect(savedNameOf(drawn(), '8k')).toMatch(/ 7680x4320 seed 1\.jpg$/);
    expect(savedNameOf(drawn(), '5k', { width: 1080, height: 1920 })).toMatch(/ 2880x5120 seed 1\.jpg$/);
  });

  it('has the pixels of a copy as the core has them: the display\'s own, or a screen, turned upright for a display that stands so', () => {
    expect(copyPixels('display', { width: 1536, height: 960 })).toEqual({ width: 1536, height: 960 });
    expect(copyPixels('4k', { width: 1536, height: 960 })).toEqual({ width: 3840, height: 2160 });
    expect(copyPixels('6k', { width: 1080, height: 1920 })).toEqual({ width: 3456, height: 6144 });
  });

  it('says of a picture the words and numbers that make it again', () => {
    expect(madeOf(drawn({ design: 'paper', palette: 'violet', seed: 12 }))).toEqual({ design: 'paper', palette: 'violet', seed: 12, hue: 0 });
    // The hue is one of them now, and `any` stays `any` in what is told, as it does in the core's record.
    expect(madeOf(drawn({ design: 'any', palette: 'blue', seed: 3, hue: -40 }))).toEqual({ design: 'any', palette: 'blue', seed: 3, hue: -40 });
  });

  it('names a copy with the hue when it is not 0, and the day while a new picture is drawn every day, and the design that `any` took', () => {
    expect(savedNameOf(drawn({ design: 'silk', palette: 'rose', seed: 9, hue: -30 }), '4k')).toBe('Silk rose dark 3840x2160 seed 9 hue -30.png');
    expect(savedNameOf(drawn({ seed: 9, hue: 0, change: 'day' }), '4k', undefined, true, 20_261_226)).toBe('Haze blue dark 3840x2160 seed 9 day 20261226.png');
    expect(savedNameOf(drawn({ seed: 9, hue: 120, change: 'day' }), 'display', { width: 1536, height: 960 }, false, 20_270_101)).toBe(
      'Haze blue light 1536x960 seed 9 hue 120 day 20270101.png',
    );
    const any = savedNameOf(drawn({ design: 'any', seed: 4 }), 'display');
    expect(any.startsWith('Any')).toBe(false);
    expect(any.toLowerCase().startsWith(anyOf(4))).toBe(true);
    // The set that is drawn, when the design lacks the chosen one (Haze has no graphite).
    expect(savedNameOf(drawn({ design: 'haze', palette: 'graphite', seed: 3 }), 'display')).toBe('Haze blue dark 1920x1080 seed 3.png');
  });

  it('says today as the core counts it: year, month and day as one number, by the clock of this computer', () => {
    expect(todayNumber(new Date(2026, 11, 26, 3, 30))).toBe(20_261_226);
    expect(todayNumber(new Date(2027, 0, 1, 0, 0))).toBe(20_270_101);
    expect(todayNumber(new Date(2026, 5, 9, 23, 59))).toBe(20_260_609);
    expect(todayNumber()).toBeGreaterThan(20_260_000);
  });

  it('takes a design for `any` among the ones that are offered, the same one for the same seed, and not always the same one', () => {
    for (const seed of [1, 2, 3, 4, 5, 77, 1_000_000, Number.NaN]) {
      expect(mockDesigns().map(({ id }) => id), String(seed)).toContain(anyOf(seed));
      expect(anyOf(seed)).toBe(anyOf(seed));
    }
    expect(new Set([1, 2, 3, 4, 5, 6, 7, 8].map((seed) => anyOf(seed))).size).toBe(8);
    expect(anyOf(3, ['night', 'sands'])).toBe('sands');
    expect(chosenSet(drawn({ design: 'any', seed: 2 }), 'dark')!.design).toBe(anyOf(2));
  });

  it('has the accent of the picture follow its set, none for Sands whose colours are too quiet, and none for any picture while the switch says so', () => {
    expect(wallpaperAccentOf(drawn({ design: 'sands', palette: 'sand' }))).toBeNull();
    expect(wallpaperAccentOf(drawn({ design: 'ribbons', palette: 'green' }))).toMatch(/^#[0-9a-f]{6}$/);
    expect(wallpaperAccentOf(drawn({ design: 'any', palette: 'blue', seed: 1 }))).toMatch(/^#[0-9a-f]{6}$/);
  });
});

describe('the worker of the stand-in', () => {
  let now: Wallpaper;
  let told: WallpaperInfo[];
  let sources: string[];
  let worker: MockWallpapers;
  let theme: 'dark' | 'light';
  const start = (how: WallpaperHow = 'usual', first: Wallpaper = windows()) => {
    now = first;
    told = [];
    sources = [];
    theme = 'dark';
    worker = startWallpapers(
      {
        settings: () => now,
        displays: () => displays,
        theme: () => theme,
        tell: (info) => told.push(info),
        setSource: (source) => {
          sources.push(source);
          const before = now;
          now = { ...now, source };
          worker.asked(before, now);
        },
      },
      how,
    );
  };
  /** The settings change, and the worker is asked as `commands::after_change` asks it. */
  const change = (next: Partial<Wallpaper>) => {
    const before = now;
    now = { ...now, ...next };
    worker.asked(before, now);
  };

  beforeEach(() => vi.useFakeTimers());

  it('draws a picture a moment after the source becomes drawn, and tells the page when it is there, and not before (it says drawing only to one that asks)', () => {
    start();
    change({ source: 'drawn' });
    expect(told).toEqual([]);
    expect(worker.info()).toMatchObject({ state: 'drawing', canRestore: false, displays: [{ ours: false }] });
    vi.advanceTimersByTime(DRAW_MS - 1);
    expect(told).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(told.map(({ state }) => state)).toEqual(['idle']);
    expect(worker.info()).toMatchObject({ state: 'idle', canRestore: true, displays: [{ ours: true }], last: [{ seed: 1 }] });
  });

  it('draws only the newest of a run of changes', () => {
    start(undefined, drawn());
    change({ seed: 2 });
    vi.advanceTimersByTime(DRAW_MS - 100);
    change({ seed: 3 });
    vi.advanceTimersByTime(DRAW_MS - 100);
    expect(told).toEqual([]);
    vi.advanceTimersByTime(100);
    expect(told).toHaveLength(1);
    expect(told.at(-1)).toMatchObject({ state: 'idle', last: [{ seed: 3 }, { seed: 1 }] });
    // The same picture twice in a row is one entry, as the core's record has it (one that comes round later is an entry of its own), and the list
    // keeps the newest eight.
    change({ design: 'silk' });
    change({ design: 'haze' });
    vi.advanceTimersByTime(DRAW_MS);
    expect(worker.info().last.map(({ seed }) => seed)).toEqual([3, 1]);
    change({ seed: 1 });
    vi.advanceTimersByTime(DRAW_MS);
    expect(worker.info().last.map(({ seed }) => seed)).toEqual([1, 3, 1]);
    for (let seed = 10; seed < 30; seed += 1) {
      change({ seed });
      vi.advanceTimersByTime(DRAW_MS);
    }
    expect(worker.info().last.map(({ seed }) => seed)).toEqual([29, 28, 27, 26, 25, 24, 23, 22]);
    expect(worker.info().last).toHaveLength(MOST_MADE);
  });

  it('leaves Windows own picture alone however the other settings are changed', () => {
    start();
    change({ design: 'silk', palette: 'rose', seed: 5 });
    vi.advanceTimersByTime(DRAW_MS * 2);
    expect(told).toEqual([]);
    expect(worker.info()).toMatchObject({ state: 'idle', canRestore: false });
  });

  it('puts back what was there when the source goes from drawn to windows, also while a picture is being drawn, and keeps the pictures to go back to', () => {
    start(undefined, drawn());
    change({ seed: 2 });
    expect(worker.info().state).toBe('drawing');
    change({ source: 'windows' });
    expect(worker.info()).toMatchObject({ state: 'drawing', displays: [{ ours: true }] });
    vi.advanceTimersByTime(BACK_MS);
    expect(told.map(({ state }) => state)).toEqual(['idle']);
    expect(worker.info()).toMatchObject({ state: 'idle', canRestore: false, displays: [{ ours: false }], last: [{ seed: 1 }] });
    // The picture that was being drawn is not put on after it.
    vi.advanceTimersByTime(DRAW_MS * 2);
    expect(worker.info()).toMatchObject({ state: 'idle', displays: [{ ours: false }] });
    expect(told).toHaveLength(1);
  });

  it('restores by writing the source while it is drawn, and by itself when it is windows already; and refuses with nothing to restore, as the core does', () => {
    start(undefined, drawn());
    worker.restore();
    expect(sources).toEqual(['windows']);
    vi.advanceTimersByTime(BACK_MS);
    expect(worker.info()).toMatchObject({ canRestore: false, displays: [{ ours: false }] });
    expect(() => worker.restore()).toThrow(NO_RECORD);
    expect(sources).toEqual(['windows']);
    expect(told).toHaveLength(1);
  });

  it('restores by itself when a record is left and the source is windows already (after a failure or a lost settings file)', () => {
    start('other');
    vi.advanceTimersByTime(0);
    // The settings said drawn at the start, which is what `other` is; here they are windows again and the record stays.
    now = { ...now, source: 'windows' };
    sources.length = 0;
    worker.restore();
    expect(sources).toEqual([]);
    vi.advanceTimersByTime(BACK_MS);
    expect(worker.info()).toMatchObject({ canRestore: false, state: 'idle', displays: [{ ours: false }] });
  });

  it('has the person\'s choice drawn and put on while another picture is up ("other") or the last change failed ("refused"), and then says idle', () => {
    for (const how of ['other', 'refused'] as const) {
      start(how);
      // What the page finds at the start: the settings say that WowOS draws, and it is not so on the desktop.
      vi.advanceTimersByTime(0);
      expect(sources, how).toEqual(['drawn']);
      expect(told, how).toEqual([]);
      expect(worker.info(), how).toMatchObject({ state: how, displays: [{ ours: false }] });
      change({ seed: 2 });
      expect(worker.info().state, how).toBe('drawing');
      vi.advanceTimersByTime(DRAW_MS);
      expect(worker.info(), how).toMatchObject({ state: 'idle', displays: [{ ours: true }], canRestore: true });
      expect(told.map(({ state }) => state), how).toEqual(['idle']);
    }
  });

  it('draws the picture of the settings for a click on the design that is chosen already in these two states, and in no other', () => {
    for (const how of ['other', 'refused'] as const) {
      start(how, drawn());
      worker.chosenAgain();
      expect(worker.info().state, how).toBe('drawing');
      vi.advanceTimersByTime(DRAW_MS);
      expect(worker.info(), how).toMatchObject({ state: 'idle', displays: [{ ours: true }] });
      expect(worker.info().last[0], how).toEqual(madeOf(now));
      // It is up now: the same click once more does nothing.
      told = [];
      worker.chosenAgain();
      vi.advanceTimersByTime(DRAW_MS);
      expect([worker.info().state, told], how).toEqual(['idle', []]);
    }
    for (const [how, first] of [['usual', drawn()], ['usual', windows()], ['safe', drawn()], ['kept', windows()]] as const) {
      start(how, first);
      const before = worker.info();
      worker.chosenAgain();
      vi.advanceTimersByTime(DRAW_MS);
      expect([worker.info(), told], how).toEqual([before, []]);
    }
  });

  it('writes the source as drawn once when it starts as "other" or "refused", and not when the settings say it already', () => {
    start('other', drawn());
    vi.advanceTimersByTime(0);
    expect(sources).toEqual([]);
    start('usual');
    vi.advanceTimersByTime(0);
    expect(sources).toEqual([]);
  });

  it('writes the source as drawn once when it starts as "spotlight" too, and draws nothing for it', () => {
    start('spotlight');
    vi.advanceTimersByTime(0);
    expect(sources).toEqual(['drawn']);
    expect(told).toEqual([]);
    expect(worker.info()).toMatchObject({ state: 'idle', spotlight: true, canRestore: true, displays: [{ ours: true }] });
    vi.advanceTimersByTime(DRAW_MS * 2);
    expect(told).toEqual([]);
  });

  it('says Spotlight while WowOS picture is up over it, keeps saying it after the putting back, and stops at the next picture of WowOS', () => {
    start('spotlight', drawn());
    expect(worker.info().spotlight).toBe(true);
    // Another picture of WowOS's while the first record stands: what is there before it is still Spotlight.
    change({ seed: 2 });
    vi.advanceTimersByTime(DRAW_MS);
    expect(worker.info()).toMatchObject({ spotlight: true, canRestore: true, last: [{ seed: 2 }, { seed: 1 }] });
    // Putting back brings the one picture it showed, not Spotlight, and the page goes on telling that, as the real worker does.
    worker.restore();
    vi.advanceTimersByTime(BACK_MS);
    expect(told.at(-1)).toMatchObject({ spotlight: true, canRestore: false, displays: [{ ours: false }] });
    expect(worker.info().spotlight).toBe(true);
    // A picture of WowOS's put up again has no record, and what is taken as before it is the picture that came back.
    change({ source: 'drawn', seed: 3 });
    vi.advanceTimersByTime(DRAW_MS);
    expect(told.at(-1)).toMatchObject({ spotlight: false, canRestore: true, displays: [{ ours: true }] });
    expect(worker.info().spotlight).toBe(false);
    // It does not come back by itself: another picture, and another putting back, leave it off.
    change({ seed: 4 });
    vi.advanceTimersByTime(DRAW_MS);
    worker.restore();
    vi.advanceTimersByTime(BACK_MS);
    expect(worker.info().spotlight).toBe(false);
  });

  it('never says Spotlight to a person who did not have it, and not in Safe Mode', () => {
    for (const how of ['usual', 'other', 'refused', 'safe'] as const) {
      start(how, drawn());
      change({ seed: 2 });
      vi.advanceTimersByTime(DRAW_MS);
      expect(worker.info().spotlight, how).toBe(false);
      if (how !== 'safe') {
        worker.restore();
        vi.advanceTimersByTime(BACK_MS);
        expect(worker.info().spotlight, how).toBe(false);
      }
    }
  });

  it('starts as "kept" with the source at windows, as the person left it, and writes it once when the settings say drawn', () => {
    start('kept');
    vi.advanceTimersByTime(0);
    expect(sources).toEqual([]);
    expect(worker.info()).toMatchObject({ state: 'refused', canRestore: true, displays: [{ ours: true }] });
    start('kept', drawn());
    vi.advanceTimersByTime(DRAW_MS * 2);
    expect(sources).toEqual(['windows']);
    // That write is no choice of a person: it puts nothing back and draws nothing, and the page is told nothing.
    expect(told).toEqual([]);
    expect(worker.info()).toMatchObject({ state: 'refused', displays: [{ ours: true }] });
  });

  it('puts back what is kept when Put Back is tried again, and says idle; and a click on a design draws and says idle', () => {
    start('kept');
    worker.restore();
    expect(worker.info().state).toBe('drawing');
    vi.advanceTimersByTime(BACK_MS);
    expect(worker.info()).toMatchObject({ state: 'idle', canRestore: false, displays: [{ ours: false }] });
    expect(() => worker.restore()).toThrow(NO_RECORD);
    start('kept');
    change({ source: 'drawn', seed: 2 });
    vi.advanceTimersByTime(DRAW_MS);
    expect(worker.info()).toMatchObject({ state: 'idle', canRestore: true, displays: [{ ours: true }], last: [{ seed: 2 }, { seed: 1 }] });
  });

  it('draws and puts back nothing in Safe Mode, and goes on saying so, but still refuses what the core refuses', () => {
    start('safe');
    change({ source: 'drawn' });
    vi.advanceTimersByTime(DRAW_MS * 2);
    change({ source: 'windows' });
    vi.advanceTimersByTime(BACK_MS * 2);
    expect(told).toEqual([]);
    expect(worker.info().state).toBe('safe');
    expect(() => worker.restore()).toThrow(SAFE);
  });

  it('writes a copy in steps, and says the name of the file when it is done', () => {
    start('usual', drawn({ design: 'paper', palette: 'green', seed: 4 }));
    worker.save('4k');
    expect(told.map(({ saving }) => saving)).toEqual([{ size: '4k', done: 0 }]);
    for (let step = 1; step < SAVE_STEPS; step += 1) {
      vi.advanceTimersByTime(SAVE_STEP_MS);
      expect(told.at(-1)!.saving).toEqual({ size: '4k', done: step / SAVE_STEPS });
    }
    vi.advanceTimersByTime(SAVE_STEP_MS);
    expect(told.at(-1)).toMatchObject({ saving: null, saved: 'Paper green dark 3840x2160 seed 4.png' });
    vi.advanceTimersByTime(SAVE_STEP_MS * 10);
    expect(told).toHaveLength(SAVE_STEPS + 1);
  });

  it('turns a second copy down as busy while one is under way, and stops the one under way when asked for none', () => {
    start();
    worker.save('display');
    expect(() => worker.save('8k')).toThrow(BUSY);
    vi.advanceTimersByTime(SAVE_STEP_MS);
    worker.save(null);
    expect(worker.info()).toMatchObject({ saving: null, saved: null });
    vi.advanceTimersByTime(SAVE_STEP_MS * 10);
    expect(worker.info().saved).toBeNull();
    // Nothing is told for a stop when nothing is under way.
    const count = told.length;
    worker.save(null);
    expect(told).toHaveLength(count);
    // And a new copy may begin.
    worker.save('5k');
    expect(worker.info().saving).toEqual({ size: '5k', done: 0 });
  });

  it('saves in Safe Mode too, where nothing is set', () => {
    start('safe');
    worker.save('display');
    vi.advanceTimersByTime(SAVE_STEP_MS * SAVE_STEPS);
    expect(worker.info()).toMatchObject({ state: 'safe', saved: 'Haze blue dark 1536x960 seed 1.png' });
  });

  it('says what it would show of a saved copy only when there is one, and refuses when there is none, as the core does', () => {
    const say = vi.spyOn(console, 'info').mockImplementation(() => undefined);
    start();
    expect(() => worker.showSaved()).toThrow(NOTHING_SAVED);
    expect(say).not.toHaveBeenCalled();
    worker.save('display');
    vi.advanceTimersByTime(SAVE_STEP_MS * SAVE_STEPS);
    worker.showSaved();
    expect(say).toHaveBeenCalledWith('[mock] show in its folder', 'Haze blue dark 1536x960 seed 1.png');
    say.mockRestore();
  });

  it('names a copy light when the picture is always light, and by the theme when it follows it', () => {
    start('usual', drawn({ scheme: 'light' }));
    worker.save('display');
    vi.advanceTimersByTime(SAVE_STEP_MS * SAVE_STEPS);
    expect(worker.info().saved).toBe('Haze blue light 1536x960 seed 1.png');
    start('usual', drawn({ scheme: 'theme' }));
    theme = 'light';
    worker.save('display');
    vi.advanceTimersByTime(SAVE_STEP_MS * SAVE_STEPS);
    expect(worker.info().saved).toBe('Haze blue light 1536x960 seed 1.png');
    start('usual', drawn({ scheme: 'theme' }));
    worker.save('4k');
    vi.advanceTimersByTime(SAVE_STEP_MS * SAVE_STEPS);
    expect(worker.info().saved).toBe('Haze blue dark 3840x2160 seed 1.png');
  });

  it('hands out copies, so that a page cannot change what it keeps', () => {
    start();
    const info = worker.info();
    info.designs.length = 0;
    info.displays[0]!.ours = true;
    expect(worker.info().designs).toHaveLength(8);
    expect(worker.info().displays[0]!.ours).toBe(false);
  });

  it('records the hue with what is drawn, so that Previous One can bring it back', () => {
    start(undefined, drawn({ hue: 30 }));
    change({ hue: -60 });
    vi.advanceTimersByTime(DRAW_MS);
    expect(worker.info().last.map(({ hue }) => hue)).toEqual([-60, 30]);
  });
});

describe('the slideshow of the person\'s own folder, in the stand-in', () => {
  let now: Wallpaper;
  let told: WallpaperInfo[];
  let sources: string[];
  let worker: MockWallpapers;
  const folder = (change: Partial<Wallpaper> = {}): Wallpaper => ({ ...windows(), source: 'folder', ...change });
  const start = (how: WallpaperHow = 'usual', first: Wallpaper = windows()) => {
    now = first;
    told = [];
    sources = [];
    worker = startWallpapers(
      {
        settings: () => now,
        displays: () => displays,
        tell: (info) => told.push(info),
        setSource: (source) => {
          sources.push(source);
          const before = now;
          now = { ...now, source };
          worker.asked(before, now);
        },
      },
      how,
    );
  };
  const change = (next: Partial<Wallpaper>) => {
    const before = now;
    now = { ...now, ...next };
    worker.asked(before, now);
  };

  beforeEach(() => vi.useFakeTimers());

  it('is put on a moment after the source becomes the folder, with nothing drawn: no picture is added to the ones to go back to, and what was there can be put back', () => {
    start();
    change({ source: 'folder' });
    expect(told).toEqual([]);
    expect(worker.info()).toMatchObject({ state: 'drawing', canRestore: false });
    vi.advanceTimersByTime(DRAW_MS);
    expect(told.map(({ state }) => state)).toEqual(['idle']);
    expect(worker.info()).toMatchObject({ state: 'idle', canRestore: true, displays: [{ ours: true }], last: [], problem: null });
  });

  it('does not put the old picture back on the way from WowOS\'s own picture to the folder, and keeps what it has to go back to', () => {
    start(undefined, drawn());
    change({ source: 'folder' });
    vi.advanceTimersByTime(DRAW_MS);
    expect(worker.info()).toMatchObject({ state: 'idle', canRestore: true, displays: [{ ours: true }], last: [{ seed: 1 }] });
    expect(sources).toEqual([]);
  });

  it('draws a picture again when the source goes from the folder to a design, with no putting back in between', () => {
    start(undefined, folder());
    change({ source: 'drawn', seed: 5 });
    vi.advanceTimersByTime(DRAW_MS);
    expect(worker.info()).toMatchObject({ state: 'idle', last: [{ seed: 5 }] });
  });

  it('puts back what was there when the source goes from the folder to windows', () => {
    start(undefined, folder());
    vi.advanceTimersByTime(0);
    change({ source: 'windows' });
    vi.advanceTimersByTime(BACK_MS);
    expect(worker.info()).toMatchObject({ state: 'idle', canRestore: false, displays: [{ ours: false }] });
  });

  it('is put on again only when how the pictures come was changed, and for no other setting of the page', () => {
    start(undefined, folder());
    for (const next of [{ seed: 9 }, { hue: 30 }, { design: 'silk' as const }, { scheme: 'dark' as const }, { change: 'day' as const }, { displays: 'own' as const }]) {
      change(next);
      vi.advanceTimersByTime(DRAW_MS);
      expect(told, JSON.stringify(next)).toEqual([]);
      expect(worker.info().state, JSON.stringify(next)).toBe('idle');
    }
    for (const next of [{ every: 'hour' as const }, { shuffle: false }, { fit: 'fit' as const }]) {
      change(next);
      expect(worker.info().state, JSON.stringify(next)).toBe('drawing');
      vi.advanceTimersByTime(DRAW_MS);
      expect(told.at(-1), JSON.stringify(next)).toMatchObject({ state: 'idle', problem: null });
    }
  });

  it('is put on again for a folder that is chosen again while the source is the folder already, and not while it is on its way', () => {
    start(undefined, folder());
    worker.folderChosen();
    expect(worker.info().state).toBe('drawing');
    vi.advanceTimersByTime(DRAW_MS - 1);
    worker.folderChosen();
    vi.advanceTimersByTime(1);
    expect(told).toHaveLength(1);
    // With the source something else, a folder that is chosen changes the source, which is what puts it on.
    start(undefined, windows());
    worker.folderChosen();
    vi.advanceTimersByTime(DRAW_MS);
    expect(told).toEqual([]);
  });

  it('is refused with the problem, and nothing is changed on the desktop, for a folder that holds no picture or is not there', () => {
    for (const how of ['empty', 'gone'] as const) {
      start(how, drawn());
      change({ source: 'folder' });
      vi.advanceTimersByTime(DRAW_MS);
      expect(worker.info(), how).toMatchObject({ state: 'refused', problem: how, last: [{ seed: 1 }] });
      expect(told.at(-1), how).toMatchObject({ state: 'refused', problem: how });
      // A design that is chosen after it is drawn, and the problem is gone.
      change({ source: 'drawn', seed: 2 });
      vi.advanceTimersByTime(DRAW_MS);
      expect(worker.info(), how).toMatchObject({ state: 'idle', problem: null });
    }
  });

  it('restores by writing the source while the folder is up, as it does while a design is', () => {
    start(undefined, folder());
    vi.advanceTimersByTime(0);
    worker.folderChosen();
    vi.advanceTimersByTime(DRAW_MS);
    worker.restore();
    expect(sources).toEqual(['windows']);
    vi.advanceTimersByTime(BACK_MS);
    expect(worker.info()).toMatchObject({ canRestore: false, displays: [{ ours: false }] });
  });

  it('sets nothing in Safe Mode, whatever is chosen', () => {
    start('safe', windows());
    change({ source: 'folder' });
    worker.folderChosen();
    vi.advanceTimersByTime(DRAW_MS * 2);
    expect(told).toEqual([]);
    expect(worker.info().state).toBe('safe');
  });

  it('starts as WowOS\'s with the source at the folder, which is what the settings of a person who had chosen one say', () => {
    expect(startOfWallpaper(displays, folder(), 'usual').displays.map(({ ours }) => ours)).toEqual([true]);
    expect(startOfWallpaper(displays, folder(), 'empty').state).toBe('idle');
  });
});
