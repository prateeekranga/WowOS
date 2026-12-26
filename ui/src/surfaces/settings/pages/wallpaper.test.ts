// The page Wallpaper in each state it has, drawn with `svelte/server` (no screen): the page keeps its state in `WallpaperPage`, which is given here
// what a test says the core has told it, and the bridge is a stand-in that only makes addresses. What moves, how it looks and what a click does is seen
// in a browser, on the stage; what a click writes and the waiting are in `lib/wallpaper.svelte.test.ts`.

import { render } from 'svelte/server';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState } from '../../../lib/mock/data';
import { shell } from '../../../lib/state.svelte';
import { t } from '../../../lib/strings';
import { component } from '../../../lib/settings/source';
import type { ShellState, WallpaperInfo, WallpaperMade, WallpaperPalette } from '../../../lib/types';
import type { WallpaperPage } from '../../../lib/wallpaper.svelte';

/** What the next page that is made starts with: the fields of `WallpaperPage` that a test sets. */
let given: Partial<Record<'info' | 'waiting' | 'backing' | 'asked' | 'size' | 'outcome' | 'restoreProblem' | 'walk' | 'choosing' | 'folderOutcome', unknown>> = {};
/** Every small picture that the page asked the bridge for since the test began, as it was asked. */
const asks: Record<string, unknown>[] = [];

vi.mock('../../../lib/bridge', () => ({
  bridge: () => ({
    paintUrl: (ask: Record<string, unknown>, again?: number) => {
      asks.push(ask);
      return `paint:${'now' in ask ? `now/${ask.now}/${ask.width}x${ask.height}` : `${ask.design}/${ask.palette}/${ask.dark ? 'dark' : 'light'}/${ask.seed}/${ask.width}x${ask.height}`}${again === undefined ? '' : `#${again}`}`;
    },
    invoke: async () => undefined,
    listen: async () => () => undefined,
  }),
}));
vi.mock('../../../lib/wallpaper.svelte', async (original) => {
  const real = await original<typeof import('../../../lib/wallpaper.svelte')>();
  return {
    ...real,
    WallpaperPage: class extends real.WallpaperPage {
      constructor(wallpaper: ConstructorParameters<typeof real.WallpaperPage>[0], deps: ConstructorParameters<typeof real.WallpaperPage>[1]) {
        super(wallpaper, deps);
        Object.assign(this, given);
      }
    },
  };
});

const { default: Wallpaper } = await import('./Wallpaper.svelte');
const { default: WallNow } = await import('../art/WallNow.svelte');
const { default: WallSave } = await import('../art/WallSave.svelte');
const { sizesFor } = await import('../../../lib/wallpaper');

const set = (id: WallpaperPalette, light: string, dark: string) => ({ id, light: [light, light, light, light, light], dark: [dark, dark, dark, dark, dark] });
const made = (seed: number, over: Partial<WallpaperMade> = {}): WallpaperMade => ({ design: 'haze', palette: 'blue', seed, hue: 0, ...over });

function info(over: Partial<WallpaperInfo> = {}): WallpaperInfo {
  return {
    designs: [
      { id: 'haze', palettes: [set('blue', '#dde8f3', '#0d1424'), set('green', '#e6efe4', '#0c1714'), set('rose', '#f6e9e6', '#190f1c')] },
      { id: 'ridges', palettes: [set('blue', '#cadcee', '#0a1130'), set('rose', '#e3d9ea', '#140d24')] },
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

let s: ShellState;
function draw(): string {
  shell.s = s;
  return render(Wallpaper, { props: { s, info: null } }).body;
}
const text = (html: string) => html.replace(/<!--[\s\S]*?-->/g, '').replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ').trim();
const tags = (html: string, pattern: string) => [...html.matchAll(new RegExp(`<[a-z]+[^>]*${pattern}[^>]*>`, 'g'))].map((m) => m[0]);
const radios = (html: string, group: string) => {
  const start = html.indexOf(`aria-label="${group}"`);
  const end = html.indexOf('</div>', start);
  return tags(html.slice(start, end), 'role="radio"');
};
const checked = (list: string[]) => list.filter((one) => one.includes('aria-checked="true"'));

beforeEach(() => {
  asks.length = 0;
  s = initialState();
  s.settings.wallpaper = { source: 'drawn', design: 'haze', palette: 'blue', scheme: 'dark', seed: 7, hue: 0, change: 'never', displays: 'same', every: 'day', shuffle: true, fit: 'fill' };
  given = { info: info() };
});
afterEach(() => {
  shell.s = null;
  given = {};
});

describe('the cards', () => {
  it('are one for each design the core offers, in its order, and then Any, each named with its colors and whether it is light or dark', () => {
    const html = draw();
    const cards = radios(html, 'Design');
    expect(cards).toHaveLength(3);
    expect(cards[0]).toContain('aria-label="Haze, blue, dark"');
    expect(cards[1]).toContain('aria-label="Ridges, blue, dark"');
    expect(cards[2]).toContain('aria-label="Any, blue, dark"');
  });

  it('have no card for Any while the core offers one design only, for there is nothing to take among', () => {
    given = { info: info({ designs: [info().designs[0]!] }) };
    const cards = radios(draw(), 'Design');
    expect(cards).toHaveLength(1);
    expect(cards[0]).toContain('Haze');
  });

  it('show Any as the first designs side by side, each in the picture that its own card has, and ask for no picture of Any itself', () => {
    const html = draw();
    const from = html.indexOf('<span class="mix');
    const mix = html.slice(from, html.indexOf('<span class="name', from));
    expect(from).toBeGreaterThan(0);
    expect(mix.match(/<span class="part[^"]*">/g)).toHaveLength(2);
    expect(mix).toContain('src="paint:haze/blue/dark/7/320x200"');
    expect(mix).toContain('src="paint:ridges/blue/dark/7/320x200"');
    expect(asks.filter((ask) => ask.design === 'any')).toEqual([]);
  });

  it('carry the ring on Any while that is the design of the settings, and Any is a click like the others', () => {
    s.settings.wallpaper.design = 'any';
    const cards = radios(draw(), 'Design');
    expect(checked(cards)).toHaveLength(1);
    expect(checked(cards)[0]).toContain('Any');
  });

  it('are asked for in the hue that is set, and in none that the thumb is not at', () => {
    s.settings.wallpaper.hue = 40;
    draw();
    const cards = asks.filter((ask) => 'design' in ask);
    expect(cards.length).toBeGreaterThan(1);
    for (const ask of cards) expect(ask.hue, String(ask.design)).toBe(40);
  });

  it('ring the design of the settings while WowOS draws the wallpaper', () => {
    s.settings.wallpaper.design = 'ridges';
    expect(checked(radios(draw(), 'Design'))).toHaveLength(1);
    expect(checked(radios(draw(), 'Design'))[0]).toContain('Ridges');
  });

  it('are asked for in the colors and the version that are chosen, with the seed, and in the shape of the display', () => {
    const html = draw();
    // Here a CSS pixel is a device pixel, and a card is about 300 wide, so the smallest width that is sharp enough is 320.
    expect(html).toContain('src="paint:haze/blue/dark/7/320x200"');
    expect(html).toContain('src="paint:ridges/blue/dark/7/320x200"');
    expect(html).toContain('--shape: 1.6');
  });

  it('follow the theme of Windows while the scheme says so, and the person’s word when it does not', () => {
    s.settings.wallpaper.scheme = 'theme';
    s.appearance.theme = 'light';
    expect(draw()).toContain('paint:haze/blue/light/7');
    s.appearance.theme = 'dark';
    expect(draw()).toContain('paint:haze/blue/dark/7');
    s.settings.wallpaper.scheme = 'light';
    expect(draw()).toContain('paint:haze/blue/light/7');
  });

  it('draw a design that does not have the stored set in its first one, and write nothing for it', () => {
    s.settings.wallpaper.palette = 'green';
    const html = draw();
    expect(html).toContain('paint:haze/green/dark/7');
    expect(html).toContain('paint:ridges/blue/dark/7');
    expect(radios(html, 'Design')[1]).toContain('aria-label="Ridges, blue, dark"');
  });

  it('have the shape of the display, within what a card can hold', () => {
    given = { info: info({ displays: [{ width: 5120, height: 1440, ours: true }] }) };
    expect(draw()).toContain('--shape: 2.4');
    given = { info: info({ displays: [{ width: 1080, height: 1920, ours: true }] }) };
    expect(draw()).toContain('--shape: 1.25');
  });

  it('stand in their shape with the colors of the set before the core has told what it offers', () => {
    given = {};
    const html = draw();
    const cards = radios(html, 'Design');
    expect(cards).toHaveLength(9); // Any and the eight designs
    expect(html).not.toContain('paint:');
  });

  it('carry no ring while another picture was chosen in Windows, or after a failure, or in the mode that sets nothing', () => {
    for (const state of ['other', 'refused', 'safe'] as const) {
      given = { info: info({ state }) };
      expect(checked(radios(draw(), 'Design')), state).toHaveLength(0);
    }
  });

  it('carry the ring on the card that was clicked, from that moment on', () => {
    s.settings.wallpaper.source = 'windows';
    given = { info: info({ displays: [{ width: 1920, height: 1200, ours: false }] }), waiting: true, asked: 'ridges' };
    expect(checked(radios(draw(), 'Design'))[0]).toContain('Ridges');
  });
});

describe('the colors', () => {
  it('are the sets of the chosen design, each with its name, and the stored one is chosen', () => {
    const colors = radios(draw(), 'Colors');
    expect(colors.map((one) => /aria-checked="(true|false)"/.exec(one)![1])).toEqual(['true', 'false', 'false']);
    s.settings.wallpaper.design = 'ridges';
    s.settings.wallpaper.palette = 'rose';
    const ridges = radios(draw(), 'Colors');
    expect(ridges).toHaveLength(2);
    expect(checked(ridges)).toHaveLength(1);
  });

  it('show the first set as chosen when the design has not the stored one', () => {
    s.settings.wallpaper.design = 'ridges';
    s.settings.wallpaper.palette = 'green';
    const html = draw();
    const group = html.slice(html.indexOf('aria-label="Colors"'));
    expect(text(group.slice(0, group.indexOf('Light or dark')))).toContain('Blue');
    expect(checked(radios(html, 'Colors'))).toHaveLength(1);
  });

  it('are each a disc of the five colors of the set in the version that is chosen', () => {
    const html = draw();
    expect(html).toContain('conic-gradient(from -90deg, #0d1424 0deg 72deg');
    s.settings.wallpaper.scheme = 'light';
    expect(draw()).toContain('conic-gradient(from -90deg, #dde8f3 0deg 72deg');
  });
});

describe('the first row', () => {
  const says = () => text(/class="says[^"]*"[\s\S]*?<\/div>/.exec(draw())![0]);

  it('says what is on the desktop, by the name of the picture, with a small picture of it', () => {
    const html = draw();
    expect(says()).toContain('Haze, blue, dark');
    expect(says()).toContain('Drawn by WowOS at exactly the pixels of your display.');
    expect(html).toMatch(/src="paint:now\/0\/240x150#\d+"/);
  });

  it('says the name of the picture that is up, which is not always the one of the settings', () => {
    given = { info: info({ last: [made(9, { design: 'ridges', palette: 'rose' })] }) };
    expect(says()).toContain('Ridges, rose, dark');
  });

  it('names the set that a design is drawn in when it lacks the one that was chosen, as the colors row does', () => {
    given = { info: info({ last: [made(9, { design: 'ridges', palette: 'green' })] }) };
    expect(says()).toContain('Ridges, blue, dark');
  });

  it('leaves Windows’ own wallpaper alone and says so, with no picture of the desktop', () => {
    s.settings.wallpaper.source = 'windows';
    given = { info: info({ displays: [{ width: 1920, height: 1200, ours: false }] }) };
    expect(says()).toContain('WowOS leaves your wallpaper alone.');
    expect(says()).toContain('Choose a design below');
    expect(draw()).not.toContain('paint:now');
  });

  it('says that a picture is being drawn from the click on, with the colors that are coming in the box where the picture will be', () => {
    given = { info: info({ displays: [{ width: 1920, height: 1200, ours: false }] }), waiting: true };
    const html = draw();
    expect(says()).toContain('Drawing your new picture');
    expect(html).toMatch(/class="screen busy/);
    expect(html).not.toContain('paint:now');
    expect(html).toContain('linear-gradient(150deg, #0d1424 0%');
  });

  it('says that the old picture is being put back, with no small picture of the desktop', () => {
    given = { info: info(), backing: true };
    expect(says()).toContain('Putting your old picture back…');
    expect(draw()).not.toContain('paint:now');
  });

  it('says that another picture was chosen in Windows, and how to get WowOS’s back', () => {
    given = { info: info({ state: 'other', displays: [{ width: 1920, height: 1200, ours: false }] }) };
    expect(says()).toContain('You chose another picture in Windows, so WowOS leaves it alone.');
    expect(says()).toContain('Another One, or a click on a design, puts WowOS’s picture back.');
    expect(draw()).not.toContain('paint:now');
  });

  it('says that Windows did not take the picture, and what to do', () => {
    given = { info: info({ state: 'refused' }) };
    expect(says()).toContain('Windows did not take the picture.');
    expect(says()).toContain('A click on a design tries again.');
  });

  it('says that the old picture may not be back on every display, and what to press, when the wallpaper is left to Windows and the old one is kept', () => {
    s.settings.wallpaper.source = 'windows';
    given = {
      info: info({
        state: 'refused',
        displays: [
          { width: 1920, height: 1200, ours: true },
          { width: 2560, height: 1440, ours: false },
        ],
      }),
    };
    expect(says()).toContain('Your old picture may not be back on every display.');
    expect(says()).toContain('WowOS still keeps it.');
    // The name of the button is the one on the page, so that the sentence does not point at a button that is not there.
    expect(says()).toContain(`Try ${t('wallpaper.button.restore')} again.`);
    expect(draw()).not.toContain('paint:now');
    // Not the words about a picture that Windows did not take: none was chosen.
    expect(says()).not.toContain('Windows did not take');
    expect(says()).not.toContain('A click on a design');
  });

  it('says that there is no old picture to put back, and where to choose another one, when it was refused and nothing is kept', () => {
    s.settings.wallpaper.source = 'windows';
    given = { info: info({ state: 'refused', canRestore: false, displays: [{ width: 1920, height: 1200, ours: false }] }) };
    expect(says()).toContain('WowOS has no old picture to put back.');
    expect(says()).toContain('choose another one in Windows Settings');
    expect(says()).not.toContain('Put Back');
  });

  it('keeps the words about a picture that Windows did not take for a failed change while WowOS draws, whatever is kept', () => {
    for (const canRestore of [true, false]) {
      given = { info: info({ state: 'refused', canRestore }) };
      expect(says(), String(canRestore)).toContain('Windows did not take the picture.');
      expect(says(), String(canRestore)).toContain('A click on a design tries again.');
      expect(says(), String(canRestore)).not.toContain('may not be back');
    }
  });

  it('says that this mode sets nothing, and that a copy can still be saved', () => {
    given = { info: info({ state: 'safe', displays: [{ width: 1920, height: 1200, ours: false }] }) };
    expect(says()).toContain('changes nothing on this computer');
    expect(says()).toContain('Saving a copy still works.');
  });

  it('shows a small picture for each display that shows WowOS’s, with its name when there are several', () => {
    given = {
      info: info({
        displays: [
          { width: 1920, height: 1200, ours: true },
          { width: 1080, height: 1920, ours: true },
          { width: 2560, height: 1440, ours: false },
        ],
      }),
    };
    const html = draw();
    expect(html).toMatch(/paint:now\/0\/240x150/);
    expect(html).toMatch(/paint:now\/1\/240x192/);
    expect(html).not.toContain('paint:now/2');
    expect(text(html)).toContain('Display 1');
    expect(text(html)).toContain('Display 2');
    expect(text(html)).not.toContain('Display 3');
  });

  it('asks for what a display shows only while the display shows WowOS’s, and tells the stand-in the picture that is up for exactly those', () => {
    given = {
      info: info({
        displays: [
          { width: 1920, height: 1200, ours: true },
          { width: 1920, height: 1200, ours: false },
          { width: 1080, height: 1920, ours: true },
        ],
        last: [made(9, { design: 'ridges', palette: 'rose' })],
      }),
    };
    draw();
    const now = asks.filter((ask) => 'now' in ask);
    expect(now.map((ask) => ask.now)).toEqual([0, 2]);
    for (const ask of now) expect(ask.likeness, String(ask.now)).toMatchObject({ design: 'ridges', palette: 'rose', seed: 9, dark: true });
  });

  it('asks for nothing of a display while one is being drawn or put back, and while the displays show another picture', () => {
    const away = [{ width: 1920, height: 1200, ours: false }];
    for (const state of [{ info: info({ displays: away }), waiting: true }, { info: info(), backing: true }, { info: info({ state: 'other', displays: away }) }]) {
      asks.length = 0;
      given = state;
      draw();
      expect(asks.filter((ask) => 'now' in ask)).toEqual([]);
    }
  });

  it('says that Windows shows the pictures of the folder, by its name and never a place, with no small picture of the desktop, since WowOS drew nothing', () => {
    s.settings.wallpaper.source = 'folder';
    given = { info: info({ folder: 'Holiday' }) };
    expect(says()).toContain('Windows shows the pictures of “Holiday”.');
    expect(says()).toContain('One after the other.');
    expect(draw()).not.toContain('paint:now');
  });

  it('says what is wrong with the folder, and that the desktop was left as it was', () => {
    s.settings.wallpaper.source = 'folder';
    given = { info: info({ folder: 'Holiday', state: 'refused', problem: 'gone' }) };
    expect(says()).toContain('The folder of your pictures is not there any more.');
    expect(says()).toContain('Your desktop was left as it was.');
    given = { info: info({ folder: 'Holiday', state: 'refused', problem: 'empty' }) };
    expect(says()).toContain('There is no picture in your folder that Windows can show.');
    given = { info: info({ folder: 'Holiday', state: 'refused' }) };
    expect(says()).toContain('Windows did not take your pictures.');
    expect(says()).not.toContain('A click on a design');
  });

  it('says that the slideshow is being started, and that another picture was chosen in Windows, and how to get the pictures back', () => {
    s.settings.wallpaper.source = 'folder';
    given = { info: info({ folder: 'Holiday', state: 'drawing' }) };
    expect(says()).toContain('Starting your slideshow…');
    expect(says()).not.toContain('Drawing');
    given = { info: info({ folder: 'Holiday', state: 'other', displays: [{ width: 1920, height: 1200, ours: false }] }) };
    expect(says()).toContain('You chose another picture in Windows, so WowOS leaves it alone.');
    expect(says()).toContain('Choose Folder below brings your pictures back');
  });

  it('says nothing before it is clear what is there, though its place is on the page, where what is put into it is heard', () => {
    s.settings.wallpaper.source = 'drawn';
    given = {};
    const html = draw();
    expect(text(/class="says[^"]*" role="status">([\s\S]*?)<\/div>/.exec(html)![1]!)).toBe('');
  });
});

describe('the buttons', () => {
  const button = (html: string, name: string) => tags(html, 'class="push[^"]*"').find((one) => one.includes('id="row-wallpaper-' + name + '-do"'));

  it('has Another One only while WowOS draws the wallpaper, for it has nothing to work on before, and it is then ready to be pressed', () => {
    for (const source of ['windows', 'folder'] as const) {
      s.settings.wallpaper.source = source;
      const html = draw();
      expect(button(html, 'another'), source).toBeUndefined();
      expect(text(html), source).not.toContain('Draws another picture in the same design and colors.');
    }
    s.settings.wallpaper.source = 'drawn';
    const on = draw();
    expect(button(on, 'another')).toBeDefined();
    expect(button(on, 'another')).not.toContain('disabled');
    expect(text(on)).toContain('Draws another picture in the same design and colors.');
  });

  it('has Previous One only while WowOS draws the wallpaper as well', () => {
    s.settings.wallpaper.source = 'windows';
    expect(button(draw(), 'previous')).toBeUndefined();
    s.settings.wallpaper.source = 'drawn';
    expect(button(draw(), 'previous')).toBeDefined();
  });

  it('has Previous One off with one picture, and on with two', () => {
    expect(button(draw(), 'previous')).toContain('disabled');
    expect(text(draw())).toContain('No earlier picture yet.');
    given = { info: info({ last: [made(7), made(6)] }) };
    expect(button(draw(), 'previous')).not.toContain('disabled');
    expect(text(draw())).not.toContain('No earlier picture yet.');
  });

  it('has Previous One off while a new picture comes every day, and says so where its words are', () => {
    given = { info: info({ last: [made(7), made(6)] }) };
    s.settings.wallpaper.change = 'day';
    const html = draw();
    expect(button(html, 'previous')).toContain('disabled');
    expect(text(html)).toContain('Not while a new picture comes every day.');
    expect(text(html)).not.toContain('No earlier picture yet.');
  });

  it('names a button by what it says, since each says it all', () => {
    expect(draw()).not.toMatch(/aria-labelledby="row-wallpaper-another-do/);
  });

  it('has the old picture put back only while the core can, and says why when it cannot, and what went wrong when it did', () => {
    expect(button(draw(), 'restore')).not.toContain('disabled');
    given = { info: info({ canRestore: false }) };
    expect(button(draw(), 'restore')).toContain('disabled');
    expect(text(draw())).toContain('Nothing to put back yet.');
    given = { info: info(), restoreProblem: 'failed' };
    expect(text(draw())).toContain('The old picture could not be put back.');
    given = { info: info(), restoreProblem: 'safe' };
    expect(text(draw())).toContain('changes nothing on this computer');
  });

  it('has Put Back off while the person\'s own picture is up and no display shows WowOS\'s, with the reason where Nothing to put back yet would stand', () => {
    const away = [{ width: 1920, height: 1200, ours: false }];
    given = { info: info({ state: 'other', displays: away }) };
    const html = draw();
    expect(button(html, 'restore')).toContain('disabled');
    expect(text(html)).toContain('Your own picture is up.');
    expect(text(html)).not.toContain('Nothing to put back yet.');
    // The reason is in the status place beside the button, as the others are.
    expect(/<span class="reason[^"]*" role="status">([^<]*)<\/span>/.exec(html.slice(html.indexOf('data-at="wallpaper.restore"')))![1]).toBe('Your own picture is up.');
    // The same where the settings leave the wallpaper to Windows, and one display of several that shows WowOS's puts the button on.
    s.settings.wallpaper.source = 'windows';
    given = { info: info({ displays: away }) };
    expect(button(draw(), 'restore')).toContain('disabled');
    given = { info: info({ displays: [...away, { width: 1920, height: 1200, ours: true }] }) };
    expect(button(draw(), 'restore')).not.toContain('disabled');
    expect(text(draw())).not.toContain('Your own picture is up.');
  });

  it('puts the other reasons before it: Safe Mode, nothing kept, a putting back that failed; and says nothing of it while a picture is on its way', () => {
    const away = [{ width: 1920, height: 1200, ours: false }];
    given = { info: info({ state: 'safe', canRestore: false, displays: away }), restoreProblem: 'safe' };
    expect(text(draw())).toContain('changes nothing on this computer');
    expect(text(draw())).not.toContain('Your own picture is up.');
    given = { info: info({ canRestore: false, displays: away }) };
    expect(text(draw())).toContain('Nothing to put back yet.');
    expect(text(draw())).not.toContain('Your own picture is up.');
    given = { info: info({ state: 'other', displays: away }), restoreProblem: 'failed' };
    expect(text(draw())).toContain('The old picture could not be put back.');
    expect(text(draw())).not.toContain('Your own picture is up.');
    given = { info: info({ state: 'other', displays: away }), restoreProblem: 'nothing' };
    expect(text(draw())).toContain('Nothing to put back yet.');
    expect(text(draw())).not.toContain('Your own picture is up.');
    given = { info: info({ state: 'other', displays: away }), waiting: true };
    expect(text(draw())).not.toContain('Your own picture is up.');
    expect(button(draw(), 'restore')).not.toContain('disabled');
  });

  it('keeps Put Back on after a putting back that did not work on every display, so that it can be tried again, although none is WowOS\'s by then', () => {
    s.settings.wallpaper.source = 'windows';
    for (const displays of [[{ width: 1920, height: 1200, ours: true }], [{ width: 1920, height: 1200, ours: false }]]) {
      given = { info: info({ state: 'refused', displays }) };
      const html = draw();
      expect(button(html, 'restore')).not.toContain('disabled');
      expect(text(html)).not.toContain('Your own picture is up.');
    }
  });

  it('has a status place beside Put Back that is on the page whether or not it holds anything', () => {
    expect(draw()).toMatch(/<span class="reason[^"]*" role="status">[^<]*<\/span>/);
  });
});

describe('Windows Spotlight', () => {
  const line =
    'Your old background was Windows Spotlight, so what comes back is the picture it showed, and you switch Spotlight itself on again in Windows Settings.';
  const restoreButton = (html: string) => tags(html, 'class="push[^"]*"').find((one) => one.includes('id="row-wallpaper-restore-do"'))!;
  /** The lines of the page that explain, each as its own words, in the order of the page. */
  const asides = (html: string) => [...html.matchAll(/<p class="aside[^"]*">([\s\S]*?)<\/p>/g)].map((m) => text(m[1]!));

  it('is said in a line of its own, under the row Put Back, only while the old background was Spotlight', () => {
    expect(text(draw())).not.toContain('Spotlight');
    given = { info: info({ spotlight: true }) };
    const html = draw();
    expect(asides(html)).toContain(line);
    // After the row and its group, and before the closing note of the page, so that it reads with the row and the note stays last.
    expect(html.indexOf(line)).toBeGreaterThan(html.indexOf('id="row-wallpaper-restore-do"'));
    expect(html.indexOf(line)).toBeLessThan(html.indexOf('With several virtual desktops'));
    expect(asides(html).at(-1)).toContain('With several virtual desktops');
    expect(restoreButton(html)).not.toContain('disabled');
  });

  it('is still there after the putting back, when the button is off and the place beside it says why', () => {
    given = { info: info({ spotlight: true, canRestore: false }) };
    const html = draw();
    expect(asides(html)).toContain(line);
    expect(restoreButton(html)).toContain('disabled');
    expect(text(html)).toContain('Nothing to put back yet.');
  });

  it('is not said before the core has told anything, nor to a person who did not have Spotlight', () => {
    given = {};
    expect(text(draw())).not.toContain('Spotlight');
    given = { info: info({ canRestore: false }) };
    expect(text(draw())).not.toContain('Spotlight');
  });

  it('leaves the other lines of the page as they are, and moves no row', () => {
    const rows = (html: string) => [...html.matchAll(/data-at="([^"]+)"/g)].map((m) => m[1]);
    const plain = draw();
    given = { info: info({ spotlight: true }) };
    const said = draw();
    expect(rows(said)).toEqual(rows(plain));
    expect(asides(said).filter((one) => one !== line)).toEqual(asides(plain));
  });
});

describe('saving a copy', () => {
  it('offers this display and the four screens with their pixels, and the one that is chosen', () => {
    given = { info: info(), size: '5k' };
    const html = draw();
    const options = tags(html, 'value="(display|4k|5k|6k|8k)"');
    expect(options).toHaveLength(5);
    expect(text(html)).toContain('This display (1920 × 1200 pixels)');
    expect(text(html)).toContain('8K (7680 × 4320 pixels)');
    expect(options.find((one) => one.includes('selected'))).toContain('value="5k"');
  });

  it('is there whatever is on the desktop, once the core has said which designs there are, and names the picture that is saved', () => {
    const save = (html: string) => /<button([^>]*)>Save a Copy<\/button>/.exec(html)![1]!;
    const what = (html: string) => text(/<span class="what[^"]*">([\s\S]*?)<\/span>/.exec(html)![1]!);
    given = {};
    expect(save(draw()), 'before the core has told anything').toContain('disabled');
    for (const source of ['windows', 'drawn'] as const) {
      s.settings.wallpaper.source = source;
      for (const state of ['idle', 'other', 'refused'] as const) {
        given = { info: info({ state }) };
        const html = draw();
        expect(save(html), `${source} ${state}`).not.toContain('disabled');
        expect(what(html), `${source} ${state}`).toBe(what(draw()));
        expect(what(html).split(', '), 'the design, its colours, light or dark').toHaveLength(3);
        expect(text(html)).toContain('Goes into the WowOS folder of your Pictures folder. Your desktop stays as it is.');
      }
    }
    // A copy that is being written while the old picture is put back can still be stopped.
    s.settings.wallpaper.source = 'windows';
    given = { info: info({ saving: { size: '8k', done: 0.4 } }) };
    expect(/<button([^>]*)>Stop<\/button>/.exec(draw())![1]).not.toContain('disabled');
  });

  it('shows how far the copy is, with a way to stop it, and no way to start another', () => {
    given = { info: info({ saving: { size: '4k', done: 0.4 } }) };
    const html = draw();
    expect(html).toMatch(/<progress[^>]*max="1"[^>]*value="0.4"/);
    expect(text(html)).toContain('Stop');
    expect(text(html)).not.toContain('Save a Copy');
    expect(tags(html, 'aria-label="Size"')[0]).toContain('disabled');
    expect(text(html)).toContain('Saving a copy…');
  });

  it('names the file that was saved, with a button that shows it in its folder', () => {
    given = { info: info({ saved: 'WowOS ridges rose 7 4k.png' }) };
    const html = draw();
    expect(text(html)).toContain('Saved as WowOS ridges rose 7 4k.png.');
    expect(text(html)).toContain('Show in Folder');
  });

  it('says what came of a copy that ended in no file: stopped, failed, or refused as busy', () => {
    for (const [outcome, words] of [
      ['stopped', 'Stopped. Nothing was saved.'],
      ['failed', 'The copy could not be saved.'],
      ['busy', 'A copy is being saved already.'],
    ] as const) {
      given = { info: info({ saved: 'x.png' }), outcome };
      const html = draw();
      expect(text(html), outcome).toContain(words);
      expect(text(html), outcome).not.toContain('Show in Folder');
    }
  });

  it('says in a line beneath that the desktop gets the pixels of the display, and that nothing is downloaded', () => {
    const line = text(draw());
    expect(line).toContain('exactly the pixels of your display, as sharp as it can be');
    expect(line).toContain('nothing is downloaded');
  });

  it('puts the status place on the page whether or not it holds anything', () => {
    const quiet = render(WallSave, {
      props: { ready: true, what: 'Haze, blue, dark', sizes: sizesFor({ width: 1920, height: 1200 }), size: 'display', onsize: () => undefined, saving: null, saved: null, outcome: null, onsave: () => undefined, onstop: () => undefined, onshow: () => undefined },
    }).body;
    expect(text(/class="status[^"]*" role="status">([\s\S]*?)<\/span>/.exec(quiet)![1]!)).toBe('');
  });
});

describe('the rows', () => {
  const rowsOf = (source: 'windows' | 'drawn' | 'folder') => {
    s.settings.wallpaper.source = source;
    return [...draw().matchAll(/data-at="([^"]+)"/g)].map((m) => m[1]);
  };
  const first = ['wallpaper.source', 'wallpaper.design', 'wallpaper.palette', 'wallpaper.scheme', 'wallpaper.hue', 'wallpaper.folder'];

  it('are the places of the page, in the order of the page, with the person\'s own folder right after the designs while WowOS draws the wallpaper', () => {
    expect(rowsOf('drawn')).toEqual([
      ...first,
      'wallpaper.change',
      'wallpaper.another',
      'wallpaper.previous',
      'wallpaper.save',
      'wallpaper.restore',
    ]);
  });

  it('draws how often, in what order and how they fit only while the folder is on the desktop, and then right below the button for the folder', () => {
    expect(rowsOf('folder')).toEqual([...first, 'wallpaper.every', 'wallpaper.shuffle', 'wallpaper.fit', 'wallpaper.change', 'wallpaper.save', 'wallpaper.restore']);
  });

  it('draws neither group of rows while the wallpaper is Windows\' own, and still the way a new picture comes', () => {
    expect(rowsOf('windows')).toEqual([...first, 'wallpaper.change', 'wallpaper.save', 'wallpaper.restore']);
  });

  it('have the row for several displays only where there are several, between the way a new picture comes and Another One', () => {
    s.displays = [...s.displays, { ...s.displays[0]!, id: 'second', primary: false }];
    const rows = [...draw().matchAll(/data-at="([^"]+)"/g)].map((m) => m[1]);
    expect(rows.slice(rows.indexOf('wallpaper.change'), rows.indexOf('wallpaper.another') + 1)).toEqual(['wallpaper.change', 'wallpaper.displays', 'wallpaper.another']);
    s.displays = s.displays.slice(0, 1);
    expect([...draw().matchAll(/data-at="([^"]+)"/g)].map((m) => m[1])).not.toContain('wallpaper.displays');
  });

  it('turn the colors with a slider from -180 to 180 that is let go to be written, and say the degrees with their sign', () => {
    s.settings.wallpaper.hue = 40;
    const html = draw();
    const slider = tags(html, 'type="range"')[0]!;
    expect(slider).toContain('aria-label="Turn the colors"');
    expect(slider).toContain('min="-180"');
    expect(slider).toContain('max="180"');
    expect(slider).toContain('step="10"');
    expect(text(html)).toContain('+40°');
    s.settings.wallpaper.hue = -90;
    expect(text(draw())).toContain('−90°');
    s.settings.wallpaper.hue = 0;
    expect(text(draw())).toContain('0°');
  });

  it('offers the three light and dark words of the table, by their names', () => {
    const html = draw();
    const group = radios(html, 'Light or dark picture');
    expect(group).toHaveLength(3);
    for (const word of ['With dark mode', 'Always light', 'Always dark']) expect(text(html)).toContain(word);
    expect(checked(group)).toHaveLength(1);
  });
});

describe('the pictures of the person\'s own folder', () => {
  const folderRow = (html: string) => html.slice(html.indexOf('data-at="wallpaper.folder"'), html.indexOf('data-at="wallpaper.change"'));
  const choose = (html: string) => tags(html, 'id="row-wallpaper-folder-do"')[0]!;

  it('are chosen with a button, whatever the wallpaper is now, which says the name of the folder that is kept and never a place', () => {
    for (const source of ['windows', 'drawn', 'folder'] as const) {
      s.settings.wallpaper.source = source;
      given = { info: info({ folder: 'Holiday' }) };
      const html = draw();
      expect(choose(html), source).not.toContain('disabled');
      expect(text(folderRow(html)), source).toContain('Choose Folder…');
      expect(text(folderRow(html)), source).toContain('Folder: Holiday');
    }
    given = {};
    expect(text(folderRow(draw()))).not.toContain('Folder:');
  });

  it('wait for Windows\' window while it is open, and say what came of a window that could not be opened or a folder that could not be used', () => {
    given = { info: info(), choosing: true };
    expect(choose(draw())).toContain('disabled');
    given = { info: info({ folder: 'Holiday' }), folderOutcome: 'busy' };
    expect(text(folderRow(draw()))).toContain('A window for choosing a folder is open already.');
    expect(text(folderRow(draw()))).not.toContain('Folder: Holiday');
    given = { info: info(), folderOutcome: 'failed' };
    expect(text(folderRow(draw()))).toContain('That folder could not be used.');
  });

  it('have their rows only while the wallpaper is the folder, for before that they would be three rows that are dimmed for one reason', () => {
    for (const source of ['windows', 'drawn'] as const) {
      s.settings.wallpaper.source = source;
      const html = draw();
      for (const row of ['every', 'shuffle', 'fit']) expect(html, `${source} ${row}`).not.toContain(`data-at="wallpaper.${row}"`);
      expect(text(html), source).not.toContain('Choose a folder of your own pictures first');
    }
    s.settings.wallpaper.source = 'folder';
    const html = draw();
    for (const row of ['every', 'shuffle', 'fit']) {
      const part = html.slice(html.indexOf(`data-at="wallpaper.${row}"`));
      expect(part.length, row).toBeLessThan(html.length);
      expect(part.slice(0, part.indexOf('</fieldset>')), row).not.toContain('disabled');
    }
  });

  it('offer how often, whether to shuffle and how to fit, by the words of the table with their names', () => {
    s.settings.wallpaper.source = 'folder';
    const html = draw();
    const every = html.slice(html.indexOf('data-at="wallpaper.every"'), html.indexOf('data-at="wallpaper.shuffle"'));
    expect(tags(every, 'value="(halfHour|hour|day)"')).toHaveLength(3);
    for (const name of ['30 minutes', '1 hour', '1 day']) expect(text(every)).toContain(name);
    expect(tags(every, 'value="day"')[0]).toContain('selected');
    expect(text(html)).toContain('Shuffle');
    const fit = radios(html, 'Fit to the screen');
    expect(fit).toHaveLength(2);
    expect(html.slice(html.indexOf('aria-label="Fit to the screen"'))).toMatch(/aria-checked="true"[^>]*>\s*Fill the screen/);
    expect(text(html)).toContain('Fill the screen');
    expect(text(html)).toContain('Fit inside');
  });
});

describe('the rows that are for what WowOS draws', () => {
  it('are away while the wallpaper is Windows\' own, and there while WowOS draws it, but the way a new picture comes is usable at any time', () => {
    s.settings.wallpaper.source = 'windows';
    const html = draw();
    expect(html).not.toContain('data-at="wallpaper.another"');
    expect(html).not.toContain('data-at="wallpaper.previous"');
    const change = html.slice(html.indexOf('data-at="wallpaper.change"'), html.indexOf('data-at="wallpaper.save"'));
    expect(change).not.toMatch(/<fieldset class="dimmable[^"]*" role="none" disabled/);
    expect(text(change)).toContain('It starts once you choose a design');
    s.settings.wallpaper.source = 'drawn';
    const drawn = draw();
    expect(drawn).toContain('data-at="wallpaper.another"');
    expect(text(drawn)).not.toContain('It starts once you choose a design');
  });

  it('are dimmed for several displays while the wallpaper is a folder, for Windows shows that by itself', () => {
    s.displays = [...s.displays, { ...s.displays[0]!, id: 'second', primary: false }];
    s.settings.wallpaper.source = 'folder';
    expect(text(draw())).toContain('Windows shows the pictures of your folder on every display by itself.');
    s.settings.wallpaper.source = 'drawn';
    expect(text(draw())).not.toContain('on every display by itself');
  });

  it('say how a new picture comes and which of the two ways is chosen', () => {
    s.settings.wallpaper.change = 'day';
    const html = draw();
    const group = radios(html, 'Change it by itself');
    expect(group).toHaveLength(2);
    expect(html.slice(html.indexOf('aria-label="Change it by itself"'))).toMatch(/aria-checked="true"[^>]*>\s*Every day/);
    expect(text(html)).toContain('After midnight WowOS draws another picture, in the same colors. It keeps the design you chose; with Any the design changes too.');
    expect(text(html)).toContain('A picture you chose in Windows is left alone.');
  });
});

describe('the parts the page is made of', () => {
  it('draw what the first row is given: pictures hidden from screen readers, and words in a place that is there when it is empty', () => {
    const html = render(WallNow, { props: { head: 'Ridges, rose, dark', more: 'More.', pictures: [{ key: '0', src: 'a.jpg', colours: ['#111111', '#222222'], shape: 1.6, caption: '', busy: false }] } }).body;
    expect(html).toMatch(/class="pictures[^"]*" aria-hidden="true"/);
    expect(html).toContain('role="status"');
    expect(text(html)).toContain('Ridges, rose, dark');
    const none = render(WallNow, { props: { head: '', more: '', pictures: [] } }).body;
    expect(none).toContain('role="status"');
    expect(none).not.toContain('pictures');
  });
});

describe('the files of the page', () => {
  const page = component('surfaces/settings/pages/Wallpaper.svelte');
  const art = ['WallPicture', 'WallNow', 'WallSave'].map((name) => [name, component(`surfaces/settings/art/${name}.svelte`)] as const);

  it('never ask the core for anything itself, and never build an address of a picture: the bridge does that, by hand', () => {
    expect(page.text).not.toMatch(/\.invoke\(|convertFileSrc|paint\.localhost/);
    expect(page.script).toContain('paintUrl(');
    for (const [name, one] of art) expect(one.text, name).not.toMatch(/\.invoke\(|convertFileSrc|paint\.localhost|bridge\(/);
  });

  it('write through the page’s own state, which goes through the one place that writes settings', () => {
    expect(page.text).not.toMatch(/lib\/settings\/change\.svelte|set\(/);
    expect(page.markup).toContain('onpick={(word) => page.putUp(word)}');
    expect(page.markup).toContain('on={page.ring}');
  });

  it('have a block in system colours wherever they draw a fill or a shadow, which a contrast theme drops, and keep the colors of a picture', () => {
    for (const [name, one] of [['Wallpaper', page] as const, ...art]) {
      if (/box-shadow|background/.test(one.style)) expect(one.forced, name).not.toBe('');
    }
    expect(component('surfaces/settings/art/WallPicture.svelte').forced).toMatch(/forced-color-adjust:\s*none/);
    expect(component('surfaces/settings/art/WallNow.svelte').forced).toMatch(/\.screen\s*\{[^}]*forced-color-adjust:\s*none/);
    expect(page.forced).toMatch(/\.pie\s*\{[^}]*forced-color-adjust:\s*none/);
    expect(component('surfaces/settings/art/WallSave.svelte').forced).toMatch(/\.push:focus-visible\s*\{[^}]*3px solid Highlight/);
  });

  it('keep the status places outside any condition, so that what is put into them is heard', () => {
    expect(component('surfaces/settings/art/WallNow.svelte').markup).toMatch(/<div class="says" role="status">/);
    expect(component('surfaces/settings/art/WallSave.svelte').markup).toMatch(/<span class="status" role="status">/);
    expect(page.markup.match(/<span class="reason" role="status">/g)).toHaveLength(2);
  });

  it('fade a picture in only the first time, and let the one that is there stay while another comes', () => {
    const picture = component('surfaces/settings/art/WallPicture.svelte');
    expect(picture.markup).toMatch(/onload=\{\(\) => \(have = true\)\}/);
    expect(picture.markup).toMatch(/onerror=\{\(\) => \(have = false\)\}/);
    // `ready` follows `have`, which is not reset when the address changes.
    expect(picture.script).not.toMatch(/have = false[^;]*src/);
  });
});
