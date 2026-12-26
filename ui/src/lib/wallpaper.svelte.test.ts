// What the Wallpaper page does with a click, tried without a screen: it must feel answered at once, five clicks in a row must leave the ring on the last,
// a refusal must put everything back, an answer that was already on its way must not end the wait, a core that never answers must not leave the page
// saying "drawing" for ever, and the click on the design that is chosen already must do something when the picture on the desktop is not WowOS's.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Change } from './settings/change.svelte';
import type { Settings, WallpaperInfo, WallpaperMade } from './types';
import { GIVE_UP_MS, GRACE_MS, RING_HOLD_MS, WallpaperPage, type Deps } from './wallpaper.svelte';

type Wallpaper = Settings['wallpaper'];

let settings: Wallpaper;
const written: Change[][] = [];
let nexts = 0;
let verdict = true;
let chosen: 'chosen' | 'cancelled' | 'busy' | 'failed' = 'chosen';
const refusals: Record<string, 'busy' | 'safe' | 'nothing' | 'failed' | null> = { save: null, putBack: null };
const told: ((info: WallpaperInfo) => void)[] = [];
let asked: WallpaperInfo | null = null;
let askedCount = 0;
const stops: string[] = [];

const made = (seed: number): WallpaperMade => ({ design: 'haze', palette: 'blue', seed, hue: 0 });
const info = (over: Partial<WallpaperInfo> = {}): WallpaperInfo => ({
  designs: [],
  displays: [{ width: 1920, height: 1200, ours: true }],
  state: 'idle',
  folder: null,
  problem: null,
  canRestore: true,
  spotlight: false,
  last: [made(1)],
  saving: null,
  saved: null,
  ...over,
});

function page(over: Partial<Deps> = {}): WallpaperPage {
  const deps: Partial<Deps> = {
    write: async (changes) => {
      written.push(changes);
      // What a core that took the change does to the settings, which the page reads back.
      if (verdict) for (const one of changes) (settings as unknown as Record<string, unknown>)[one.path.slice('wallpaper.'.length)] = one.value;
      return verdict;
    },
    another: () => void nexts++,
    ask: async () => (askedCount++, asked),
    learn: (callback) => (told.push(callback), () => void stops.push('learn')),
    save: async () => refusals.save ?? null,
    stopSaving: async () => (stops.push('saving'), null),
    putBack: async () => refusals.putBack ?? null,
    showSaved: async () => (stops.push('show'), null),
    chooseFolder: async () => chosen,
    ...over,
  };
  return new WallpaperPage(() => settings, deps);
}

beforeEach(() => {
  vi.useFakeTimers();
  settings = { source: 'windows', design: 'haze', palette: 'blue', scheme: 'theme', seed: 1, hue: 0, change: 'never', displays: 'same', every: 'day', shuffle: true, fit: 'fill' };
  written.length = 0;
  nexts = 0;
  verdict = true;
  chosen = 'chosen';
  refusals.save = refusals.putBack = null;
  told.length = 0;
  asked = null;
  askedCount = 0;
  stops.length = 0;
});
afterEach(() => {
  vi.useRealTimers();
});

describe('a click on a design', () => {
  it('writes the design and the source as one change, rings the card in that moment, and says that a picture is being drawn', async () => {
    const p = page();
    p.told(info());
    p.putUp('ridges');
    // Before the core has said anything: the ring is there and the first row says drawing.
    expect(p.ring).toBe('ridges');
    expect(p.statement).toBe('drawing');
    await vi.advanceTimersByTimeAsync(0);
    expect(written).toEqual([
      [
        { path: 'wallpaper.design', value: 'ridges' },
        { path: 'wallpaper.source', value: 'drawn' },
      ],
    ]);
  });

  it('is answered by the core with drawing and then with the picture, which ends the wait', async () => {
    const p = page();
    p.told(info());
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(450);
    p.told(info({ state: 'drawing' }));
    expect(p.statement).toBe('drawing');
    p.told(info({ state: 'idle', last: [made(2), made(1)] }));
    expect(p.waiting).toBe(false);
    expect(p.statement).toBe('ours');
    expect(p.ring).toBe('ridges');
  });

  it('keeps the ring on the last of five clicks in a row, and asks the core five times (it draws only the last)', async () => {
    const p = page();
    p.told(info());
    for (const design of ['ridges', 'silk', 'paper', 'haze', 'silk']) {
      p.putUp(design);
      expect(p.ring).toBe(design);
    }
    await vi.advanceTimersByTimeAsync(0);
    expect(written.map((changes) => changes[0]!.value)).toEqual(['ridges', 'silk', 'paper', 'haze', 'silk']);
    expect(p.ring).toBe('silk');
    expect(p.waiting).toBe(true);
  });

  it('takes the ring back and stops saying drawing when the core refuses', async () => {
    verdict = false;
    const p = page();
    p.told(info());
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(0);
    expect(p.asked).toBeNull();
    expect(p.waiting).toBe(false);
    expect(p.ring).toBeNull();
    expect(p.statement).toBe('alone');
  });

  it('lets an earlier refusal take away only its own ring, not the one of a later click', async () => {
    let first = true;
    const p = page({
      write: async (changes) => {
        const mine = first;
        first = false;
        // The first answer comes late, as a refusal, when the second click has been made.
        if (mine) await new Promise((resolve) => setTimeout(resolve, 100));
        written.push(changes);
        return !mine;
      },
    });
    p.told(info());
    p.putUp('ridges');
    p.putUp('silk');
    await vi.advanceTimersByTimeAsync(200);
    expect(p.ring).toBe('silk');
    expect(p.waiting).toBe(true);
  });

  it('lets the ring go to the settings once they say the design, and not before', async () => {
    const p = page();
    p.told(info());
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(0);
    expect(p.asked).toBe('ridges');
    p.settled();
    // The stand-in settings above were written by the writer, so they say it already.
    expect(p.asked).toBeNull();
    // Another design chosen later is the settings' to show: the ring is not held for the old click.
    settings.design = 'silk';
    p.settled();
    expect(p.ring).toBe('silk');
  });

  it('lets the ring go after a while even if the settings never say it', async () => {
    const p = page({ write: async () => true });
    p.told(info());
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(RING_HOLD_MS - 1);
    expect(p.asked).toBe('ridges');
    await vi.advanceTimersByTimeAsync(2);
    expect(p.asked).toBeNull();
  });

  it('writes nothing for a click on the design that is chosen already while the picture is WowOS’s', async () => {
    settings.source = 'drawn';
    const p = page();
    p.told(info());
    p.putUp('haze');
    await vi.advanceTimersByTimeAsync(0);
    expect(written).toEqual([]);
    expect(nexts).toBe(0);
    expect(p.waiting).toBe(false);
  });

  it('asks for the very picture of the chosen design again when another picture was chosen in Windows, or the last change failed', async () => {
    settings.source = 'drawn';
    for (const state of ['other', 'refused'] as const) {
      written.length = 0;
      const p = page();
      p.told(info({ state }));
      expect(p.ring, state).toBeNull();
      p.putUp('haze');
      expect(p.waiting, state).toBe(true);
      expect(p.statement, state).toBe('drawing');
      expect(p.ring, state).toBe('haze');
      await vi.advanceTimersByTimeAsync(0);
      // The source once more and nothing else: the core knows it for a click by that, and the picture is the one of the settings, not another one.
      expect(written, state).toEqual([[{ path: 'wallpaper.source', value: 'drawn' }]]);
      expect(nexts, state).toBe(0);
    }
  });

  it('ends the wait and the ring of such a click when the core refuses it', async () => {
    settings.source = 'drawn';
    const p = page({ write: async () => false });
    p.told(info({ state: 'refused' }));
    p.putUp('haze');
    await vi.advanceTimersByTimeAsync(0);
    expect([p.waiting, p.asked, p.statement]).toEqual([false, null, 'refused']);
  });

  it('does not say drawing, and does not ring a card, in the mode that sets nothing', async () => {
    const p = page();
    p.told(info({ state: 'safe', displays: [{ width: 1920, height: 1200, ours: false }] }));
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(0);
    expect(written).toHaveLength(1);
    expect(p.waiting).toBe(false);
    expect(p.statement).toBe('safe');
    expect(p.ring).toBeNull();
  });
});

describe('a change of the settings that the page did not make', () => {
  it('is a picture to be drawn when it leaves the wallpaper to WowOS (an undo of the window), and none when it gives it back to Windows (a reset)', () => {
    const p = page();
    p.told(info());
    p.settled();
    expect(p.waiting).toBe(false);
    settings.source = 'drawn';
    settings.design = 'silk';
    p.settled();
    expect(p.waiting).toBe(true);
    expect(p.statement).toBe('drawing');
    const q = page();
    q.told(info());
    settings.source = 'drawn';
    q.settled();
    q.told(info());
    settings.source = 'windows';
    q.settled();
    expect(q.statement).toBe('alone');
  });

  it('is not noticed twice for one change, and not at all in the mode that sets nothing, or for the first look', () => {
    settings.source = 'drawn';
    const p = page();
    p.told(info({ state: 'safe' }));
    p.settled();
    settings.seed = 9;
    p.settled();
    expect(p.waiting).toBe(false);
    const q = page();
    q.told(info());
    q.settled();
    expect(q.waiting).toBe(false);
    settings.seed = 10;
    q.settled();
    expect(q.waiting).toBe(true);
    q.settled();
    expect(q.waiting).toBe(true);
  });

  it('is not taken for another when the page made it itself', async () => {
    const p = page();
    p.told(info());
    p.settled();
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(0);
    const turnBefore = p.waiting;
    p.settled();
    expect(turnBefore).toBe(true);
    expect(p.waiting).toBe(true);
    // The one wait ends with the one answer.
    await vi.advanceTimersByTimeAsync(GRACE_MS + 10);
    p.told(info());
    expect(p.waiting).toBe(false);
  });
});

describe('the wait for the core', () => {
  it('is not ended by an answer that was already on its way when the click was made', async () => {
    settings.source = 'drawn';
    const p = page();
    p.told(info({ state: 'other' }));
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(GRACE_MS - 50);
    p.told(info({ state: 'other' }));
    expect(p.waiting).toBe(true);
    expect(p.statement).toBe('drawing');
    await vi.advanceTimersByTimeAsync(100);
    p.told(info({ state: 'idle' }));
    expect(p.waiting).toBe(false);
  });

  it('asks once more after an answer that came too early to count, because it may be the only one', async () => {
    const p = page();
    p.told(info());
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(120);
    p.told(info({ last: [made(2), made(1)] }));
    p.told(info({ last: [made(2), made(1)] }));
    expect(p.waiting).toBe(true);
    // Still at work: the wait goes on until the core says that it is done.
    asked = info({ state: 'drawing' });
    await vi.advanceTimersByTimeAsync(GRACE_MS - 120);
    expect(askedCount).toBe(1);
    expect(p.waiting).toBe(true);
    p.told(info());
    expect(p.waiting).toBe(false);

    // Done already: the page says so at the end of the grace, and not twelve seconds later.
    asked = info({ last: [made(3)] });
    p.putUp('silk');
    p.told(info());
    await vi.advanceTimersByTimeAsync(GRACE_MS);
    expect(askedCount).toBe(2);
    expect(p.waiting).toBe(false);
    await vi.advanceTimersByTimeAsync(GIVE_UP_MS);
    expect(askedCount).toBe(2);
  });

  it('asks the core once when it has heard nothing for a long time, and goes by that', async () => {
    asked = info({ state: 'refused' });
    const p = page();
    p.told(info());
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(GIVE_UP_MS - 10);
    expect(p.waiting).toBe(true);
    expect(askedCount).toBe(0);
    await vi.advanceTimersByTimeAsync(20);
    expect(askedCount).toBe(1);
    expect(p.waiting).toBe(false);
    expect(p.statement).toBe('refused');
  });

  it('stops waiting even when the core cannot say what is so', async () => {
    asked = null;
    const p = page();
    p.told(info());
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(GIVE_UP_MS + 10);
    expect(p.waiting).toBe(false);
    expect(p.info?.state).toBe('idle');
  });

  it('is let go when the page is left', async () => {
    const p = page();
    const stop = p.start();
    p.told(info());
    p.putUp('ridges');
    stop();
    await vi.advanceTimersByTimeAsync(GIVE_UP_MS + 10);
    expect(askedCount).toBe(0);
    expect(stops).toContain('learn');
  });
});

describe('the other changes the page makes', () => {
  it('writes a colour or a light and dark and says drawing only while WowOS draws the wallpaper', async () => {
    const p = page();
    p.told(info());
    await p.choose([{ path: 'wallpaper.palette', value: 'rose' }]);
    expect(p.waiting).toBe(false);
    settings.source = 'drawn';
    await p.choose([{ path: 'wallpaper.scheme', value: 'dark' }]);
    expect(p.waiting).toBe(true);
    expect(written.map((changes) => changes[0]!.path)).toEqual(['wallpaper.palette', 'wallpaper.scheme']);
  });

  it('asks nothing of the core when the change would change nothing', async () => {
    settings.source = 'drawn';
    const p = page();
    p.told(info());
    await p.choose([{ path: 'wallpaper.palette', value: 'blue' }]);
    await p.choose([
      { path: 'wallpaper.design', value: 'haze' },
      { path: 'wallpaper.source', value: 'drawn' },
    ]);
    expect(written).toEqual([]);
    expect(p.waiting).toBe(false);
  });

  it('does what Another One does only while WowOS draws the wallpaper', () => {
    const p = page();
    p.told(info());
    p.another();
    expect(nexts).toBe(0);
    expect(p.waiting).toBe(false);
    settings.source = 'drawn';
    p.another();
    expect(nexts).toBe(1);
    expect(p.waiting).toBe(true);
  });
});

describe('Previous One', () => {
  it('has nothing to go to with one picture, and goes back one further at each press as the core puts what was gone back to in front of its list', async () => {
    settings.source = 'drawn';
    const p = page();
    p.told(info({ last: [made(1)] }));
    expect(p.older).toBeNull();
    p.told(info({ last: [made(4), made(3), made(2), made(1)] }));
    p.previous();
    await vi.advanceTimersByTimeAsync(0);
    expect(written[0]!.find((one) => one.path === 'wallpaper.seed')?.value).toBe(3);
    p.told(info({ last: [made(3), made(4), made(3), made(2), made(1)] }));
    p.previous();
    await vi.advanceTimersByTimeAsync(0);
    expect(written[1]!.find((one) => one.path === 'wallpaper.seed')?.value).toBe(2);
    expect(written[1]!.map((one) => one.path)).toEqual(['wallpaper.design', 'wallpaper.palette', 'wallpaper.seed', 'wallpaper.hue', 'wallpaper.source']);
  });

  it('is off while the settings could not take the picture that comes before', () => {
    const p = page();
    p.told(info({ last: [made(2), { ...made(1), design: 'lava' as never }] }));
    expect(p.older).toBeNull();
    // Nor one with a hue that the table has no step for, which would be refused whole.
    p.told(info({ last: [made(2), { ...made(1), hue: 15 }] }));
    expect(p.older).toBeNull();
    p.told(info({ last: [made(2), { ...made(1), hue: 200 }] }));
    expect(p.older).toBeNull();
  });

  it('brings the hue of the earlier picture back with it, since the hue is a setting now', async () => {
    settings.source = 'drawn';
    settings.hue = 90;
    const p = page();
    p.told(info({ last: [{ ...made(2), hue: 90 }, { ...made(1), hue: -40 }] }));
    p.previous();
    await vi.advanceTimersByTimeAsync(0);
    expect(written[0]!.find((one) => one.path === 'wallpaper.hue')?.value).toBe(-40);
    expect(written[0]!.find((one) => one.path === 'wallpaper.seed')?.value).toBe(1);
  });

  it('is off while a new picture comes every day, since the picture of a day is made from the day as well as from the number that is kept', () => {
    settings.source = 'drawn';
    settings.change = 'day';
    const p = page();
    p.told(info({ last: [made(4), made(3), made(2)] }));
    expect(p.older).toBeNull();
    settings.change = 'never';
    expect(p.older).not.toBeNull();
  });
});

describe('the folder of the person\'s own pictures', () => {
  it('is chosen in Windows\' window, which the button waits for, and says nothing when the folder was chosen or the window was closed', async () => {
    const p = page();
    const running = p.chooseFolder();
    expect(p.choosing).toBe(true);
    // A second press while the window is open is none: the core would answer it busy.
    await p.chooseFolder();
    await running;
    expect(p.choosing).toBe(false);
    expect(p.folderOutcome).toBeNull();
    chosen = 'cancelled';
    await p.chooseFolder();
    expect(p.folderOutcome).toBeNull();
  });

  it('says what came of a window that was open already, and of a folder that could not be used, until the next try', async () => {
    const p = page();
    chosen = 'busy';
    await p.chooseFolder();
    expect(p.folderOutcome).toBe('busy');
    chosen = 'failed';
    await p.chooseFolder();
    expect(p.folderOutcome).toBe('failed');
    chosen = 'chosen';
    const again = p.chooseFolder();
    expect(p.folderOutcome).toBeNull();
    await again;
  });

  it('is said in what the first row says: starting, up, another picture chosen since, and the folder gone, empty or not taken, never as a drawing', () => {
    settings.source = 'folder';
    const p = page();
    expect(p.statement).toBe('unknown');
    p.told(info({ folder: 'Holiday' }));
    expect(p.statement).toBe('folder');
    p.told(info({ folder: 'Holiday', state: 'drawing' }));
    expect(p.statement).toBe('starting');
    p.told(info({ folder: 'Holiday', state: 'other' }));
    expect(p.statement).toBe('folderOther');
    p.told(info({ folder: 'Holiday', state: 'refused', problem: 'gone' }));
    expect(p.statement).toBe('folderGone');
    p.told(info({ folder: 'Holiday', state: 'refused', problem: 'empty' }));
    expect(p.statement).toBe('folderEmpty');
    p.told(info({ folder: 'Holiday', state: 'refused' }));
    expect(p.statement).toBe('folderRefused');
  });

  it('is left for a design by one click that writes the design and the source, and waits for the picture that is drawn then', async () => {
    settings.source = 'folder';
    const p = page();
    p.told(info({ folder: 'Holiday' }));
    p.putUp('ridges');
    await vi.advanceTimersByTimeAsync(0);
    expect(written[0]).toEqual([
      { path: 'wallpaper.design', value: 'ridges' },
      { path: 'wallpaper.source', value: 'drawn' },
    ]);
    expect(p.waiting).toBe(true);
    expect(p.statement).toBe('drawing');
  });
});

describe('putting the old picture back, as the page says it', () => {
  it('says that it is being put back from the click on, and stops saying so when the core says there is nothing left to put back', async () => {
    const p = page();
    p.told(info({ canRestore: true }));
    await p.restore();
    expect(p.backing).toBe(true);
    expect(p.statement).toBe('back');
    // An answer that was on its way when the button was pressed does not end it.
    await vi.advanceTimersByTimeAsync(GRACE_MS - 100);
    p.told(info({ canRestore: false }));
    expect(p.backing).toBe(true);
    await vi.advanceTimersByTimeAsync(200);
    p.told(info({ canRestore: false }));
    expect(p.backing).toBe(false);
  });

  it('stops saying so at the end of the grace when the picture was back sooner than that', async () => {
    const p = page();
    p.told(info());
    await p.restore();
    settings.source = 'windows';
    asked = info({ canRestore: false, displays: [{ width: 1920, height: 1200, ours: false }] });
    await vi.advanceTimersByTimeAsync(40);
    // The one message of the core, 40 ms after the click.
    p.told(asked);
    expect(p.statement).toBe('back');
    await vi.advanceTimersByTimeAsync(GRACE_MS - 40);
    expect(p.backing).toBe(false);
    expect(p.statement).toBe('alone');
  });

  it('stops saying so when the core refuses, or when the last change failed, or when it says nothing for a long time', async () => {
    refusals.putBack = 'safe';
    const refused = page();
    refused.told(info());
    await refused.restore();
    expect(refused.backing).toBe(false);
    expect(refused.restoreProblem).toBe('safe');

    refusals.putBack = null;
    const failed = page();
    failed.told(info());
    await failed.restore();
    await vi.advanceTimersByTimeAsync(GRACE_MS + 10);
    failed.told(info({ state: 'refused' }));
    expect(failed.backing).toBe(false);

    asked = info({ canRestore: false });
    const silent = page();
    silent.told(info());
    await silent.restore();
    await vi.advanceTimersByTimeAsync(GIVE_UP_MS + 10);
    expect(askedCount).toBe(1);
    expect(silent.backing).toBe(false);
  });
});

describe('putting the old picture back', () => {
  it('can be done while the core says there is one, and tells what the core says when it cannot', async () => {
    const p = page();
    expect(p.canRestore).toBe(false);
    p.told(info({ canRestore: true }));
    expect(p.canRestore).toBe(true);
    refusals.putBack = 'safe';
    await p.restore();
    expect(p.restoreProblem).toBe('safe');
    refusals.putBack = null;
    await p.restore();
    expect(p.restoreProblem).toBeNull();
  });

  const none = [{ width: 1920, height: 1200, ours: false }];

  it('is off while the person\'s own picture is up and no display shows WowOS\'s, and says why', () => {
    settings.source = 'drawn';
    const p = page();
    p.told(info({ state: 'other', displays: none }));
    expect(p.ownIsUp).toBe(true);
    expect(p.canRestore).toBe(false);
    // WowOS's picture comes up on one of the displays: there is something to put back again.
    p.told(info({ state: 'idle', displays: [...none, { width: 1, height: 1, ours: true }] }));
    expect(p.ownIsUp).toBe(false);
    expect(p.canRestore).toBe(true);
  });

  it('is off for the same reason with the source at Windows, when a look found the picture to be another and a record is kept', () => {
    const p = page();
    p.told(info({ state: 'idle', displays: none }));
    expect(p.ownIsUp).toBe(true);
    expect(p.canRestore).toBe(false);
  });

  it('stays on while a picture is on its way, and while it is not known what is on the desktop', () => {
    settings.source = 'drawn';
    const p = page();
    expect(p.ownIsUp).toBe(false);
    p.told(info({ state: 'drawing', displays: none }));
    expect(p.ownIsUp).toBe(false);
    p.told(info({ state: 'other', displays: none }));
    p.putUp('ridges');
    expect(p.ownIsUp).toBe(false);
    expect(p.canRestore).toBe(true);
  });

  it('stays on after a putting back that did not work, so that it can be tried again, although the core then says that no display is WowOS\'s', () => {
    const p = page();
    p.told(info({ state: 'refused', canRestore: true, displays: none }));
    expect(p.statement).toBe('partly');
    expect(p.ownIsUp).toBe(false);
    expect(p.canRestore).toBe(true);
  });

  it('says partly while something is kept and the settings leave the wallpaper to Windows, unchecked when nothing is, and refused while WowOS draws', () => {
    const p = page();
    p.told(info({ state: 'refused', canRestore: true }));
    expect(p.statement).toBe('partly');
    p.told(info({ state: 'refused', canRestore: false }));
    expect(p.statement).toBe('unchecked');
    settings.source = 'drawn';
    expect(p.statement).toBe('refused');
  });
});

describe('a copy', () => {
  it('is started at the size that is chosen, and a second one that the core refuses is said to be busy', async () => {
    const sizes: string[] = [];
    const p = page({ save: async (size) => (sizes.push(size), refusals.save ?? null) });
    p.size = '8k';
    await p.save();
    expect(sizes).toEqual(['8k']);
    expect(p.outcome).toBeNull();
    refusals.save = 'busy';
    await p.save();
    expect(p.outcome).toBe('busy');
    refusals.save = 'failed';
    await p.save();
    expect(p.outcome).toBe('failed');
    refusals.save = null;
    await p.save();
    expect(p.outcome).toBeNull();
  });

  it('ends in a file, or was stopped, or did not work: it is told from what the core says when the writing is over', async () => {
    const p = page();
    p.told(info({ saving: { size: '4k', done: 0.5 } }));
    p.told(info({ saved: 'WowOS haze blue 1 4k.png' }));
    expect(p.outcome).toBeNull();
    // The next one is stopped by the person.
    await p.save();
    p.told(info({ saved: 'WowOS haze blue 1 4k.png', saving: { size: '5k', done: 0.2 } }));
    await p.stop();
    p.told(info({ saved: 'WowOS haze blue 1 4k.png' }));
    expect(p.outcome).toBe('stopped');
    expect(stops).toContain('saving');
    // The one after that is not stopped and leaves no file.
    await p.save();
    p.told(info({ saved: 'WowOS haze blue 1 4k.png', saving: { size: '6k', done: 0.4 } }));
    p.told(info({ saved: 'WowOS haze blue 1 4k.png' }));
    expect(p.outcome).toBe('failed');
  });

  it('asks the core to show the file', () => {
    page().show();
    expect(stops).toContain('show');
  });
});
