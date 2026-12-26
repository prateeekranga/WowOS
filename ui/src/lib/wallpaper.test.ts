// What the Wallpaper page works out, tried state by state: the designs it offers, the card that carries the ring, the first row's words, where
// Previous One goes, the sizes of a copy, and the calls to the core (with a bridge that is a stand-in).

import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Settings, WallpaperInfo, WallpaperMade, WallpaperPalette } from './types';

const calls: { command: string; args?: Record<string, unknown> }[] = [];
let answer: (command: string) => unknown = () => undefined;
let heard: ((payload: unknown) => void) | null = null;
let listening = '';
let unlistened = 0;

vi.mock('./bridge', () => ({
  bridge: () => ({
    invoke: async (command: string, args?: Record<string, unknown>) => {
      calls.push({ command, args });
      const value = answer(command);
      if (value instanceof Error) throw value;
      return value;
    },
    listen: async (event: string, handler: (payload: unknown) => void) => {
      listening = event;
      heard = handler;
      return () => void unlistened++;
    },
  }),
}));

const w = await import('./wallpaper');

const wallpaper = (over: Partial<Settings['wallpaper']> = {}): Settings['wallpaper'] => ({
  source: 'drawn',
  design: 'haze',
  palette: 'blue',
  scheme: 'theme',
  seed: 7,
  hue: 0,
  change: 'never',
  displays: 'same',
  every: 'day',
  shuffle: true,
  fit: 'fill',
  ...over,
});

const set = (id: WallpaperPalette, tint: string) => ({ id, light: [tint, tint, tint, tint, tint], dark: ['#000001', '#000002', '#000003', '#000004', '#000005'] });
const made = (seed: number, over: Partial<WallpaperMade> = {}): WallpaperMade => ({ design: 'haze', palette: 'blue', seed, hue: 0, ...over });

function info(over: Partial<WallpaperInfo> = {}): WallpaperInfo {
  return {
    designs: [
      { id: 'haze', palettes: [set('blue', '#aaaaaa'), set('green', '#bbbbbb'), set('rose', '#cccccc')] },
      { id: 'ridges', palettes: [set('blue', '#111111'), set('graphite', '#222222')] },
    ],
    displays: [{ width: 1920, height: 1200, ours: true }],
    state: 'idle',
    folder: null,
    problem: null,
    canRestore: true,
    spotlight: false,
    last: [made(7)],
    saving: null,
    saved: null,
    ...over,
  };
}

beforeEach(() => {
  calls.length = 0;
  answer = () => undefined;
  heard = null;
  listening = '';
  unlistened = 0;
});

describe('what is on offer', () => {
  it('draws a card for each design the core offers, in its order, and only for words the table knows', () => {
    const table = ['haze', 'ridges', 'silk', 'paper'];
    expect(w.offered(info(), table)).toEqual(['haze', 'ridges']);
    const odd = info({ designs: [{ id: 'paper', palettes: [] }, { id: 'ribbons' as never, palettes: [] }, { id: 'haze', palettes: [] }] });
    expect(w.offered(odd, table)).toEqual(['paper', 'haze']);
  });

  it('puts the card for `any` behind the others, only where there is more than one design to take among, and only where the table has the word', () => {
    const table = ['haze', 'ridges', 'any'];
    expect(w.withAny(['haze', 'ridges'], table)).toEqual(['haze', 'ridges', 'any']);
    expect(w.withAny(['haze'], table)).toEqual(['haze']);
    expect(w.withAny([], table)).toEqual([]);
    expect(w.withAny(['haze', 'ridges'], ['haze', 'ridges'])).toEqual(['haze', 'ridges']);
    // The list that was given is not changed.
    const given = ['haze', 'ridges'] as const;
    w.withAny(given, table);
    expect(given).toEqual(['haze', 'ridges']);
  });

  it('knows nothing of what the core offers before it has answered, and offers the designs of the table', () => {
    expect(w.offered(null, ['haze', 'ridges', 'sands', 'any'])).toEqual(['haze', 'ridges', 'sands']);
    expect(w.setsOf(null, 'haze')).toEqual([]);
  });

  it('gives the sets of a design, and none for one the core does not have', () => {
    expect(w.setsOf(info(), 'ridges').map((one) => one.id)).toEqual(['blue', 'graphite']);
    expect(w.setsOf(info(), 'silk')).toEqual([]);
  });

  it('draws a design in the stored set when it has it, else in its first, and writes nothing for that', () => {
    expect(w.paletteFor(info(), 'haze', 'rose')).toBe('rose');
    expect(w.paletteFor(info(), 'ridges', 'rose')).toBe('blue');
    expect(w.paletteFor(info(), 'ridges', 'graphite')).toBe('graphite');
    // Nothing is known of the design: the stored one is all there is.
    expect(w.paletteFor(info(), 'silk', 'violet')).toBe('violet');
    expect(w.paletteFor(null, 'ridges', 'rose')).toBe('rose');
  });

  it('is dark when asked or when the theme is, and only follows the theme when it is told to', () => {
    expect(w.isDark('theme', 'dark')).toBe(true);
    expect(w.isDark('theme', 'light')).toBe(false);
    expect(w.isDark('dark', 'light')).toBe(true);
    expect(w.isDark('light', 'dark')).toBe(false);
  });

  it('gives the five colours of a set for the light or the dark picture, and none for a set that is not there', () => {
    expect(w.coloursOf(info(), 'haze', 'blue', false)).toEqual(['#aaaaaa', '#aaaaaa', '#aaaaaa', '#aaaaaa', '#aaaaaa']);
    expect(w.coloursOf(info(), 'haze', 'blue', true)).toHaveLength(5);
    expect(w.coloursOf(info(), 'ridges', 'rose', true)).toEqual([]);
    expect(w.coloursOf(null, 'haze', 'blue', true)).toEqual([]);
  });
});

describe('the shape and the size of a picture', () => {
  it('is the shape of the display, within what a card can hold', () => {
    expect(w.shapeOf({ width: 1920, height: 1200 })).toBe(1.6);
    expect(w.shapeOf({ width: 1920, height: 1080 })).toBe(1.778);
    expect(w.shapeOf({ width: 3440, height: 1440 })).toBe(2.389);
    expect(w.shapeOf({ width: 3840, height: 1600 })).toBe(2.4);
    expect(w.shapeOf({ width: 5120, height: 1440 })).toBe(2.4);
    expect(w.shapeOf({ width: 1080, height: 1920 })).toBe(1.25);
    expect(w.shapeOf({ width: 1000, height: 1000 })).toBe(1.25);
  });

  it('is a usual one for a display that is not there or has no size', () => {
    for (const display of [undefined, { width: 0, height: 100 }, { width: 100, height: 0 }, { width: Number.NaN, height: 100 }]) expect(w.shapeOf(display)).toBe(1.6);
  });

  it('asks for the smallest width that is sharp enough, from a few that the engine can keep, and never more than 640', () => {
    expect(w.pictureWidth(300, 1)).toBe(320);
    expect(w.pictureWidth(300, 1.25)).toBe(480);
    expect(w.pictureWidth(300, 2)).toBe(640);
    expect(w.pictureWidth(300, 3)).toBe(640);
    expect(w.pictureWidth(176, 1)).toBe(240);
    expect(w.pictureWidth(100, 1)).toBe(160);
    expect(w.pictureWidth(300, 0)).toBe(320);
    expect(w.pictureWidth(300, Number.NaN)).toBe(320);
  });

  it('has a height from the shape and the width, at least one pixel', () => {
    expect(w.pixelsOf(480, 1.6)).toEqual({ width: 480, height: 300 });
    expect(w.pixelsOf(640, 2.4)).toEqual({ width: 640, height: 267 });
    expect(w.pixelsOf(1, 100)).toEqual({ width: 1, height: 1 });
  });

  it('blends the colours of a set into a gradient, and a disc of wedges, and says nothing for none', () => {
    expect(w.gradientOf(['#111111', '#222222', '#333333'])).toBe('linear-gradient(150deg, #111111 0%, #222222 50%, #333333 100%)');
    expect(w.gradientOf(['#111111'])).toBe('linear-gradient(150deg, #111111 0%)');
    expect(w.gradientOf([])).toBe('');
    expect(w.pieOf(['#111111', '#222222', '#333333', '#444444'])).toBe('conic-gradient(from -90deg, #111111 0deg 90deg, #222222 90deg 180deg, #333333 180deg 270deg, #444444 270deg 360deg)');
    expect(w.pieOf([])).toBe('');
  });
});

describe('what the first row says', () => {
  const drawn = wallpaper();

  it('leaves the wallpaper alone while the source is Windows', () => {
    expect(w.statementOf(wallpaper({ source: 'windows' }), info({ displays: [{ width: 1, height: 1, ours: false }] }), false)).toBe('alone');
    expect(w.statementOf(wallpaper({ source: 'windows' }), null, false)).toBe('alone');
  });

  it('says that a picture is WowOS’s while a display shows it, and nothing while it is not clear what is there', () => {
    expect(w.statementOf(drawn, info(), false)).toBe('ours');
    expect(w.statementOf(drawn, info({ displays: [{ width: 1, height: 1, ours: false }] }), false)).toBe('unknown');
    expect(w.statementOf(drawn, null, false)).toBe('unknown');
  });

  it('says drawing when the core says so, and from the click on, before the core has said anything', () => {
    expect(w.statementOf(drawn, info({ state: 'drawing' }), false)).toBe('drawing');
    expect(w.statementOf(drawn, info({ state: 'other' }), true)).toBe('drawing');
    expect(w.statementOf(wallpaper({ source: 'windows' }), info(), true)).toBe('drawing');
  });

  it('says that the old picture is being put back from the click on, and the mode that sets nothing still wins', () => {
    expect(w.statementOf(drawn, info(), false, true)).toBe('back');
    expect(w.statementOf(wallpaper({ source: 'windows' }), info({ state: 'other' }), false, true)).toBe('back');
    expect(w.statementOf(drawn, info({ state: 'safe' }), false, true)).toBe('safe');
  });

  it('says that another picture stays, that the last change failed, and that this mode sets nothing', () => {
    expect(w.statementOf(drawn, info({ state: 'other' }), false)).toBe('other');
    expect(w.statementOf(drawn, info({ state: 'refused' }), false)).toBe('refused');
    expect(w.statementOf(drawn, info({ state: 'safe' }), false)).toBe('safe');
    // The mode that sets nothing wins over a wait: nothing is going to be drawn.
    expect(w.statementOf(drawn, info({ state: 'safe' }), true)).toBe('safe');
  });

  it('does not say that Windows refused a picture when the settings leave the wallpaper to Windows: the old picture was put back only in part, or not at all', () => {
    const left = wallpaper({ source: 'windows' });
    // The core ends a putting back that did not work on every display, or failed, as refused with the source at windows. A look at the desktop that
    // failed ends the same way, and then there is no record: nothing of WowOS's can be up, and nothing is kept.
    expect(w.statementOf(left, info({ state: 'refused', canRestore: true }), false)).toBe('partly');
    expect(w.statementOf(left, info({ state: 'refused', canRestore: false }), false)).toBe('unchecked');
    // While WowOS draws the wallpaper the refusal is that of a picture, as before, whether or not something is kept.
    expect(w.statementOf(drawn, info({ state: 'refused', canRestore: true }), false)).toBe('refused');
    expect(w.statementOf(drawn, info({ state: 'refused', canRestore: false }), false)).toBe('refused');
    // Drawing and putting back, and the mode that sets nothing, still come first.
    expect(w.statementOf(left, info({ state: 'refused' }), true)).toBe('drawing');
    expect(w.statementOf(left, info({ state: 'refused' }), false, true)).toBe('back');
    expect(w.statementOf(left, info({ state: 'safe' }), false)).toBe('safe');
  });
});

describe('what the first row says while the wallpaper is the slideshow of a folder', () => {
  const folder = wallpaper({ source: 'folder' });

  it('says nothing before the core has answered, and that the slideshow is up once it has, with the name of the folder', () => {
    expect(w.statementOf(folder, null, false)).toBe('unknown');
    expect(w.statementOf(folder, info({ folder: 'Holiday' }), false)).toBe('folder');
    // No folder is known: nothing could be said of it.
    expect(w.statementOf(folder, info({ folder: null }), false)).toBe('unknown');
  });

  it('says that the slideshow is being put on while the core is at it, and is never a drawing, whatever the page waited for before', () => {
    expect(w.statementOf(folder, info({ folder: 'Holiday', state: 'drawing' }), false)).toBe('starting');
    expect(w.statementOf(folder, info({ folder: 'Holiday' }), true)).toBe('folder');
  });

  it('says what was wrong with the folder, as far as the core says, and that another picture was chosen in Windows since', () => {
    expect(w.statementOf(folder, info({ folder: 'Holiday', state: 'refused', problem: 'gone' }), false)).toBe('folderGone');
    expect(w.statementOf(folder, info({ folder: 'Holiday', state: 'refused', problem: 'empty' }), false)).toBe('folderEmpty');
    expect(w.statementOf(folder, info({ folder: 'Holiday', state: 'refused', problem: null }), false)).toBe('folderRefused');
    expect(w.statementOf(folder, info({ folder: 'Holiday', state: 'other' }), false)).toBe('folderOther');
  });

  it('still says that the old picture is being put back, and what a mode that sets nothing says', () => {
    expect(w.statementOf(folder, info({ folder: 'Holiday' }), false, true)).toBe('back');
    expect(w.statementOf(folder, info({ folder: 'Holiday', state: 'safe' }), false)).toBe('safe');
  });

  it('says nothing of a problem that is left over from a folder once the wallpaper is something else', () => {
    expect(w.statementOf(wallpaper({ source: 'drawn' }), info({ problem: 'gone' }), false)).toBe('ours');
    expect(w.statementOf(wallpaper({ source: 'windows' }), info({ problem: 'gone' }), false)).toBe('alone');
  });
});

describe('when the person\'s own picture is up over the one that WowOS keeps', () => {
  const none = [{ width: 1920, height: 1200, ours: false }];
  const left = wallpaper({ source: 'windows' });

  it('is when an old picture is kept and no display shows WowOS\'s', () => {
    expect(w.ownIsUp(wallpaper(), info({ state: 'other', displays: none }), false)).toBe(true);
    expect(w.ownIsUp(wallpaper(), info({ state: 'idle', displays: none }), false)).toBe(true);
    expect(w.ownIsUp(left, info({ state: 'idle', displays: none }), false)).toBe(true);
    expect(w.ownIsUp(wallpaper(), info({ state: 'refused', displays: none }), false)).toBe(true);
  });

  it('is not when WowOS\'s picture is on any display, also on one of several', () => {
    expect(w.ownIsUp(wallpaper(), info({ state: 'other' }), false)).toBe(false);
    expect(w.ownIsUp(wallpaper(), info({ displays: [...none, { width: 1, height: 1, ours: true }] }), false)).toBe(false);
  });

  it('is not when nothing is kept, or the page does not know yet', () => {
    expect(w.ownIsUp(wallpaper(), info({ canRestore: false, displays: none }), false)).toBe(false);
    expect(w.ownIsUp(wallpaper(), null, false)).toBe(false);
  });

  it('is not while a picture is on its way, in the page\'s mind or the core\'s', () => {
    expect(w.ownIsUp(wallpaper(), info({ displays: none }), true)).toBe(false);
    expect(w.ownIsUp(wallpaper(), info({ state: 'drawing', displays: none }), false)).toBe(false);
  });

  it('is not after a putting back that did not work: it is tried again, and the core says every display is not WowOS\'s until it has looked again', () => {
    expect(w.ownIsUp(left, info({ state: 'refused', canRestore: true, displays: none }), false)).toBe(false);
    expect(w.ownIsUp(left, info({ state: 'refused', canRestore: true }), false)).toBe(false);
  });
});

describe('the card with the ring', () => {
  it('is the design of the settings while WowOS draws the wallpaper and the state is idle or drawing', () => {
    expect(w.ringOn(wallpaper({ design: 'silk' }), info(), false, null)).toBe('silk');
    expect(w.ringOn(wallpaper({ design: 'silk' }), info({ state: 'drawing' }), false, null)).toBe('silk');
  });

  it('is never there while another picture was chosen in Windows, after a failure, in the mode that sets nothing, or while Windows’ own is left alone', () => {
    for (const state of ['other', 'refused', 'safe'] as const) expect(w.ringOn(wallpaper(), info({ state }), false, null), state).toBeNull();
    expect(w.ringOn(wallpaper({ source: 'windows' }), info(), false, null)).toBeNull();
  });

  it('goes to the card that was clicked in that moment, whatever the state was, and in no case in the mode that sets nothing', () => {
    expect(w.ringOn(wallpaper({ source: 'windows' }), info(), true, 'paper')).toBe('paper');
    expect(w.ringOn(wallpaper(), info({ state: 'other' }), true, 'paper')).toBe('paper');
    expect(w.ringOn(wallpaper(), info({ state: 'safe' }), false, 'paper')).toBeNull();
  });

  it('stays on the design of the settings while the page waits, though the state still says another picture was chosen', () => {
    expect(w.ringOn(wallpaper(), info({ state: 'other' }), true, null)).toBe('haze');
  });

  it('is on the design of the settings before the core has answered, which is what a person who looks again sees', () => {
    expect(w.ringOn(wallpaper(), null, false, null)).toBe('haze');
  });
});

describe('the mark of what a display shows', () => {
  it('changes with the picture that was put up and with whether a display shows WowOS’s, and with nothing else', () => {
    const base = w.desktopMark(info());
    expect(w.desktopMark(info())).toBe(base);
    expect(w.desktopMark(info({ last: [made(8)] }))).not.toBe(base);
    expect(w.desktopMark(info({ displays: [{ width: 1920, height: 1200, ours: false }] }))).not.toBe(base);
    expect(w.desktopMark(info({ state: 'drawing', canRestore: false, saved: 'x.png' }))).toBe(base);
    expect(w.desktopMark(null)).toBe(0);
    expect(Number.isInteger(base) && base >= 0).toBe(true);
  });
});

describe('Previous One', () => {
  const four = [made(4), made(3), made(2), made(1)];

  it('goes to the one before the one that is up, and then one further back each time while the walk goes on', () => {
    const first = w.olderOne(four, null);
    expect(first?.target).toEqual(made(3));
    // The core puts what was gone back to at the front, so the list now has it first and the one that was left second.
    const then = [made(3), ...four];
    const second = w.olderOne(then, first!.walk);
    expect(second?.target).toEqual(made(2));
    const third = w.olderOne([made(2), ...then], second!.walk);
    expect(third?.target).toEqual(made(1));
    // Nothing is before the first.
    expect(w.olderOne([made(1), ...[made(2), ...then]], third!.walk)).toBeNull();
  });

  it('begins a new walk when the picture that is up is not the one the walk put up', () => {
    const first = w.olderOne(four, null)!;
    // Another One made seed 9; the one before it is 4, which is no longer the walk's.
    const fresh = [made(9), ...four];
    expect(w.olderOne(fresh, first.walk)?.target).toEqual(made(4));
  });

  it('has nothing to go back to with one picture or none, and leaves out a picture that appears twice', () => {
    expect(w.olderOne([], null)).toBeNull();
    expect(w.olderOne([made(1)], null)).toBeNull();
    expect(w.olderOne([made(2), made(2), made(1)], null)?.target).toEqual(made(1));
    expect(w.olderOne([made(2), made(1), made(2)], null)?.target).toEqual(made(1));
  });

  it('passes over a picture the settings could not take, which would be refused whole', () => {
    const usable = (one: WallpaperMade) => one.seed !== 3;
    expect(w.olderOne(four, null, usable)?.target).toEqual(made(2));
    expect(w.olderOne([made(4), made(3)], null, usable)).toBeNull();
  });

  it('writes the words, the number, the hue and the source, as one change', () => {
    const changes = w.changesFor(made(5, { design: 'ridges', palette: 'rose', hue: 40 }));
    expect(changes).toEqual([
      { path: 'wallpaper.design', value: 'ridges' },
      { path: 'wallpaper.palette', value: 'rose' },
      { path: 'wallpaper.seed', value: 5 },
      { path: 'wallpaper.hue', value: 40 },
      { path: 'wallpaper.source', value: 'drawn' },
    ]);
  });

  it('knows when two pictures are the same', () => {
    expect(w.sameMade(made(1), made(1))).toBe(true);
    expect(w.sameMade(made(1), made(2))).toBe(false);
    expect(w.sameMade(made(1), made(1, { palette: 'rose' }))).toBe(false);
    expect(w.sameMade(made(1), made(1, { hue: 10 }))).toBe(false);
  });
});

describe('the sizes of a copy', () => {
  it('are this display’s and the four screens’, in that order', () => {
    const sizes = w.sizesFor({ width: 1920, height: 1200 });
    expect(sizes.map((one) => one.size)).toEqual(['display', '4k', '5k', '6k', '8k']);
    expect(sizes.map((one) => w.pixelsText(one))).toEqual(['1920 × 1200', '3840 × 2160', '5120 × 2880', '6144 × 3456', '7680 × 4320']);
  });

  it('stand upright for a display that stands so, as the core makes them', () => {
    expect(w.sizesFor({ width: 1080, height: 1920 }).map((one) => w.pixelsText(one))).toEqual(['1080 × 1920', '2160 × 3840', '2880 × 5120', '3456 × 6144', '4320 × 7680']);
  });

  it('are there before a display is known', () => {
    expect(w.sizesFor(undefined)).toHaveLength(5);
  });
});

describe('what the core refuses with', () => {
  it('is told in a few words, whatever it throws', () => {
    expect(w.refusalOf(new Error('wallpaper:busy'))).toBe('busy');
    expect(w.refusalOf('wallpaper:busy')).toBe('busy');
    expect(w.refusalOf(' wallpaper:safe ')).toBe('safe');
    expect(w.refusalOf(new Error('wallpaper:no-record'))).toBe('nothing');
    expect(w.refusalOf(new Error('wallpaper:save-failed'))).toBe('failed');
    expect(w.refusalOf(undefined)).toBe('failed');
  });
});

describe('choosing a folder of the person\'s own pictures', () => {
  it('asks the core, which has the person choose in Windows\' window, and says what came of it, never a place', async () => {
    answer = () => ({ did: 'chosen' });
    expect(await w.choosePictures()).toBe('chosen');
    answer = () => ({ did: 'cancelled' });
    expect(await w.choosePictures()).toBe('cancelled');
    expect(calls).toEqual([{ command: 'choose_pictures' }, { command: 'choose_pictures' }]);
  });

  it('never rejects: a window of the kind that is open already is busy, and anything else that goes wrong is a failure', async () => {
    answer = () => new Error('busy');
    expect(await w.choosePictures()).toBe('busy');
    answer = () => new Error('failed');
    expect(await w.choosePictures()).toBe('failed');
    answer = () => new Error('settings only');
    expect(await w.choosePictures()).toBe('failed');
  });
});

describe('the calls to the core', () => {
  it('start a copy, stop it, put the old picture back and show the file, each by its command, and answer null when the core did', async () => {
    expect(await w.saveCopy('4k')).toBeNull();
    expect(await w.stopSaving()).toBeNull();
    expect(await w.putBack()).toBeNull();
    expect(await w.showSaved()).toBeNull();
    expect(calls).toEqual([
      { command: 'save_wallpaper', args: { size: '4k' } },
      { command: 'save_wallpaper', args: { size: null } },
      { command: 'restore_wallpaper', args: {} },
      { command: 'show_saved_wallpaper', args: {} },
    ]);
  });

  it('never reject: a refusal comes back as a word', async () => {
    answer = () => new Error('wallpaper:busy');
    expect(await w.saveCopy('8k')).toBe('busy');
    answer = () => new Error('wallpaper:no-record');
    expect(await w.putBack()).toBe('nothing');
  });

  it('ask what the page shows, and come out empty-handed when the core cannot say', async () => {
    answer = () => info();
    expect((await w.askWallpaper())?.state).toBe('idle');
    // The only refusal `wallpaper_info` has now: it is for the Settings window alone.
    answer = () => new Error('settings only');
    expect(await w.askWallpaper()).toBeNull();
  });
});

describe('learning what the page shows', () => {
  const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

  it('asks once, listens for the event, and hands over each whole answer', async () => {
    answer = () => info({ state: 'drawing' });
    const got: WallpaperInfo[] = [];
    const stop = w.learnWallpaper((next) => got.push(next));
    await settle();
    expect(listening).toBe('wallpaper://changed');
    expect(calls.map((call) => call.command)).toEqual(['wallpaper_info']);
    expect(got.map((one) => one.state)).toEqual(['drawing']);
    heard!(info({ state: 'idle' }));
    expect(got.map((one) => one.state)).toEqual(['drawing', 'idle']);
    stop();
    await settle();
    expect(unlistened).toBe(1);
  });

  it('keeps an answer that comes after an event from taking its place, since the event is newer', async () => {
    let release: (value: WallpaperInfo) => void = () => undefined;
    answer = () => new Promise<WallpaperInfo>((resolve) => (release = resolve));
    const got: string[] = [];
    w.learnWallpaper((next) => got.push(next.state));
    await settle();
    heard!(info({ state: 'idle' }));
    release(info({ state: 'drawing' }));
    await settle();
    expect(got).toEqual(['idle']);
  });

  it('says nothing after it was stopped, and nothing when the core cannot answer', async () => {
    answer = () => new Error('settings only');
    const got: string[] = [];
    const stop = w.learnWallpaper((next) => got.push(next.state));
    await settle();
    expect(got).toEqual([]);
    stop();
    heard!(info());
    expect(got).toEqual([]);
  });
});
