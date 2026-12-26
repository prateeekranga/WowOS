import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import table from '../../../crates/wowos-shell/src/settings_table.json';
import {
  ACTIONS,
  BRIGHTNESS_FLOOR,
  LOOKS,
  MODULE_GLYPHS,
  QUICK_PAGES,
  batteryDetail,
  blocksOf,
  connectionsOf,
  heldNote,
  inPlace,
  lacks,
  networkWords,
  outputName,
  quickOf,
  radioDetail,
  readingsOf,
  readingsSaid,
  steadyName,
  refusedNote,
  remembered,
  trackWords,
} from './hub';
import { component } from './settings/source';
import { readStylesheet } from './tokens';
import { hubShapes } from './ui/shapes/hub';
import type { HubModule, HubSwitch, NetworkStatus, RadioState, SettingsTableEntry, SystemStatus } from './types';

const wireless: NetworkStatus = { kind: 'wifi', name: 'Home', bars: 3, internet: true };
const none: NetworkStatus = { kind: 'none', name: '', bars: 0, internet: false };
const cable: NetworkStatus = { kind: 'ethernet', name: 'Office', bars: 4, internet: true };
const status = (wifi: RadioState | null, bluetooth: RadioState | null, network = wireless) => ({ wifi, bluetooth, network });

describe('the connections of the Control Hub', () => {
  it('are the two radios on a laptop', () => {
    expect(connectionsOf(status('on', 'off'))).toEqual(['wifi', 'bluetooth']);
    // Switched off, they are where they were.
    expect(connectionsOf(status('off', 'off', none))).toEqual(['wifi', 'bluetooth']);
    expect(connectionsOf(status('blocked', 'blocked', none))).toEqual(['wifi', 'bluetooth']);
  });

  it('have the network first when there is a cable, beside two radios', () => {
    expect(connectionsOf(status('on', 'on', cable))).toEqual(['network', 'wifi', 'bluetooth']);
    expect(connectionsOf(status('on', null, cable))).toEqual(['network', 'wifi']);
  });

  it('have the network instead of a radio that is not there', () => {
    expect(connectionsOf(status(null, 'on', cable))).toEqual(['network', 'bluetooth']);
    expect(connectionsOf(status(null, null, none))).toEqual(['network']);
    // Windows does not list the radio, and yet there is a wireless network.
    expect(connectionsOf(status(null, null))).toEqual(['network']);
  });

  it('name the network and say what it is called, or what is the matter with it', () => {
    expect(networkWords(wireless)).toEqual({ title: 'Wi-Fi', detail: 'Home' });
    expect(networkWords(cable)).toEqual({ title: 'Ethernet', detail: 'Office' });
    expect(networkWords({ ...cable, internet: false })).toEqual({ title: 'Ethernet', detail: 'No internet' });
    expect(networkWords(none)).toEqual({ title: 'Network', detail: 'Not connected' });
    expect(networkWords({ ...wireless, name: '' }).detail).toBe('On');
  });

  it('say what a radio is at, and Wi-Fi what it is connected to', () => {
    expect(radioDetail('wifi', status('on', 'on'), null)).toBe('Home');
    expect(radioDetail('wifi', status('on', 'on', { ...wireless, name: '' }), null)).toBe('On');
    expect(radioDetail('wifi', status('on', 'on', { ...wireless, internet: false }), null)).toBe('No internet');
    expect(radioDetail('wifi', status('on', 'on', none), null)).toBe('Not connected');
    // On a cable, the name of that network belongs to another tile.
    expect(radioDetail('wifi', status('on', 'on', cable), null)).toBe('Not connected');
    // The network is read a little later than the radio.
    expect(radioDetail('wifi', status('off', 'on'), null)).toBe('Off');
    expect(radioDetail('bluetooth', status('on', 'on'), null)).toBe('On');
    expect(radioDetail('bluetooth', status('on', 'off'), null)).toBe('Off');
    expect(radioDetail('bluetooth', status('on', 'blocked'), null)).toBe('Unavailable');
    expect(radioDetail('bluetooth', status('on', null), null)).toBe('Unavailable');
  });

  it('say what is under way until it is so', () => {
    expect(radioDetail('wifi', status('on', 'on'), false)).toBe('Turning off…');
    expect(radioDetail('bluetooth', status('on', 'off'), true)).toBe('Turning on…');
  });
});

describe('what is said about a radio that was not switched', () => {
  it('names the radio and leads to where something can be done', () => {
    // From the core it is a text, from the stand-in an error.
    expect(refusedNote('wifi', false, 'not-allowed')).toEqual({ words: 'Windows does not let apps turn Wi-Fi on or off.', action: 'radio-settings' });
    expect(refusedNote('bluetooth', true, new Error('not-allowed'))?.action).toBe('radio-settings');
    expect(refusedNote('bluetooth', true, 'failed')).toEqual({ words: 'Bluetooth could not be turned on.', action: 'bluetooth-settings' });
    expect(refusedNote('wifi', false, new Error('failed'))).toEqual({ words: 'Wi-Fi could not be turned off.', action: 'wifi-settings' });
    expect(refusedNote('wifi', true, 'something new')?.words).toBe('Wi-Fi could not be turned on.');
    expect(heldNote('wifi')).toEqual({ words: expect.stringContaining('Wi-Fi is switched off on the computer itself'), action: 'wifi-settings' });
  });

  it('is nothing when the first press is still under way', () => {
    expect(refusedNote('wifi', true, 'busy')).toBeNull();
  });
});

describe('the rows of the apps that have sound', () => {
  const rows = (...ids: string[]) => ids.map((id) => ({ id }));
  const ids = (list: { id: string }[]) => list.map((row) => row.id);

  it('stay where they are when another app begins to play', () => {
    let known = remembered([], rows('music', 'windows'));
    expect(known).toEqual(['music', 'windows']);
    // By its name it would be the first.
    const now = rows('browser', 'music', 'windows');
    known = remembered(known, now);
    expect(ids(inPlace(known, now))).toEqual(['music', 'windows', 'browser']);
  });

  it('give an app that was away its old place again', () => {
    const known = remembered([], rows('browser', 'music', 'windows'));
    expect(ids(inPlace(known, rows('music', 'windows')))).toEqual(['music', 'windows']);
    expect(ids(inPlace(known, rows('browser', 'music', 'windows')))).toEqual(['browser', 'music', 'windows']);
  });

  it('are the same list when nothing has come, so that nothing is drawn again', () => {
    const known = remembered([], rows('a', 'b'));
    expect(remembered(known, rows('b'))).toBe(known);
    expect(ids(inPlace([], rows('b', 'a')))).toEqual(['b', 'a']);
  });
});

describe('the table of looks', () => {
  it('has a line for each word of hub.look, and none besides, in the order of the table', () => {
    const words = (table as unknown as SettingsTableEntry[]).find((entry) => entry.name === 'hub.look')!.words!;
    expect(Object.keys(LOOKS)).toEqual(words);
  });

  it('has the numbers of the drawings: width, radius, padding and gap', () => {
    expect(LOOKS).toEqual({
      tiles: { width: 324, radius: 22, padding: 12, gap: 10 },
      list: { width: 304, radius: 16, padding: 8, gap: 0 },
      board: { width: 456, radius: 20, padding: 12, gap: 8 },
      rings: { width: 312, radius: 30, padding: 16, gap: 12 },
    });
  });

  it('keeps the radius of a panel for Tiles, which is the hub as it was', () => {
    const root = readStylesheet(fileURLToPath(new URL('../app.css', import.meta.url))).tokens(':root');
    expect(`${LOOKS.tiles.radius}px`).toBe(root['--radius-panel']);
  });

  it('gives every look whole pixels, a frame that is rounder than its padding and a width that holds a row of names', () => {
    for (const [look, { width, radius, padding, gap }] of Object.entries(LOOKS)) {
      for (const number of [width, radius, padding, gap]) expect(Number.isInteger(number), look).toBe(true);
      // The corner of a part inside the frame is the frame's radius less the padding, and a part has at least 8.
      expect(radius - padding, look).toBeGreaterThanOrEqual(8);
      expect(width, look).toBeGreaterThanOrEqual(300);
      expect(gap, look).toBeGreaterThanOrEqual(0);
    }
  });
});

// The words of the lists in the table, which the model keeps in step with.
const wordsOf = (name: string) => (table as unknown as SettingsTableEntry[]).find((entry) => entry.name === name)!.words!;

describe('the blocks of the Control Hub', () => {
  const laptop = { brightness: 0.7, battery: { present: true, percent: 80, charging: false, saver: false } } as Pick<SystemStatus, 'brightness' | 'battery'>;
  const desktop = { brightness: null, battery: { present: false, percent: 0, charging: false, saver: false } } as Pick<SystemStatus, 'brightness' | 'battery'>;
  const DEFAULT: HubModule[] = ['connections', 'switches', 'display', 'sound', 'playing', 'battery'];

  it('are four kinds, and the usual modules give today\u2019s hub: the switches, the levels, what plays, the battery', () => {
    expect(blocksOf(DEFAULT, laptop)).toEqual([
      { kind: 'toggles', parts: ['connections', 'switches'] },
      { kind: 'levels', parts: ['display', 'sound'] },
      { kind: 'playing', parts: ['playing'] },
      { kind: 'figures', parts: ['battery'] },
    ]);
  });

  it('leave out what this computer lacks and leave no hole', () => {
    expect(blocksOf(DEFAULT, desktop)).toEqual([
      { kind: 'toggles', parts: ['connections', 'switches'] },
      { kind: 'levels', parts: ['sound'] },
      { kind: 'playing', parts: ['playing'] },
    ]);
    expect(blocksOf(['display', 'battery'], desktop)).toEqual([]);
    // The module between two that belong together is the one that is not there.
    expect(blocksOf(['display', 'battery', 'sound'], { ...laptop, battery: desktop.battery })).toEqual([{ kind: 'levels', parts: ['display', 'sound'] }]);
  });

  it('join neighbours of a kind and keep apart the ones that something else separates', () => {
    expect(blocksOf(['connections', 'display', 'switches'], laptop).map((block) => [block.kind, block.parts])).toEqual([
      ['toggles', ['connections']],
      ['levels', ['display']],
      ['toggles', ['switches']],
    ]);
    expect(blocksOf(['battery', 'readings', 'playing'], laptop).map((block) => [block.kind, block.parts])).toEqual([
      ['figures', ['battery', 'readings']],
      ['playing', ['playing']],
    ]);
    // What plays is a block of its own, however often it is said.
    expect(blocksOf(['playing', 'playing'], laptop)).toEqual([{ kind: 'playing', parts: ['playing'] }]);
  });

  it('stand in the order of the person, whatever it is', () => {
    expect(blocksOf(['battery', 'sound', 'readings', 'switches'], laptop).map((block) => block.parts)).toEqual([['battery'], ['sound'], ['readings'], ['switches']]);
    expect(blocksOf(['sound', 'display'], laptop)).toEqual([{ kind: 'levels', parts: ['sound', 'display'] }]);
  });

  it('pass over a word that is no module, and a module said twice', () => {
    expect(blocksOf(['sound', 'weather', 'sound', 'constructor', '__proto__', 'playing'], laptop).map((block) => block.parts)).toEqual([['sound'], ['playing']]);
    expect(blocksOf([], laptop)).toEqual([]);
  });

  it('draw the quick switches only when the person has chosen some', () => {
    expect(blocksOf(['switches', 'sound'], laptop, [])).toEqual([{ kind: 'levels', parts: ['sound'] }]);
    expect(blocksOf(['switches'], laptop, ['dark'])).toEqual([{ kind: 'toggles', parts: ['switches'] }]);
    expect(blocksOf(['switches'], laptop)).toEqual([{ kind: 'toggles', parts: ['switches'] }]);
  });

  it('have a module for each word of hub.modules, with a symbol that is there', () => {
    expect([...Object.keys(MODULE_GLYPHS)].sort()).toEqual([...wordsOf('hub.modules')].sort());
    // Every module is some block's: each of the seven comes out of the usual call.
    expect(blocksOf(wordsOf('hub.modules'), laptop).flatMap((block) => block.parts).sort()).toEqual([...wordsOf('hub.modules')].sort());
    expect(MODULE_GLYPHS).toEqual({ connections: 'wifi', switches: 'hub', display: 'sun', sound: 'sound', playing: 'note', readings: 'chip', battery: 'battery' });
    for (const glyph of Object.values(MODULE_GLYPHS)) expect(symbols(), glyph).toContain(glyph);
  });

  it('say what this computer lacks: no brightness to set, no battery, and, if asked, no quick switch chosen', () => {
    expect([lacks('display', laptop), lacks('display', desktop)]).toEqual([false, true]);
    expect([lacks('battery', laptop), lacks('battery', desktop)]).toEqual([false, true]);
    // A battery that is empty is still a battery.
    expect(lacks('battery', { ...laptop, battery: { ...laptop.battery, percent: 0 } })).toBe(false);
    for (const module of ['connections', 'sound', 'playing', 'readings'] as const) expect(lacks(module, desktop), module).toBe(false);
    expect([lacks('switches', desktop), lacks('switches', desktop, []), lacks('switches', desktop, ['lock'])]).toEqual([false, true, false]);
  });
});

/** The names of the symbols there are: those written in Glyph.svelte itself and those of the areas. */
function symbols(): string[] {
  const block = /const common = \{([\s\S]*?)\n {2}\} as const/.exec(component('lib/ui/Glyph.svelte').script)?.[1] ?? '';
  return [...[...block.matchAll(/^ {4}(\w+): /gm)].map((m) => m[1]!), ...Object.keys(hubShapes)];
}

describe('the quick switches', () => {
  const state = { dark: true, awake: false };
  const SWITCHES = ['dark', 'awake', 'lock', 'desktop', 'nightLight', 'quiet', 'hotspot'] as const satisfies readonly HubSwitch[];

  it('have a name, a symbol and a kind each, the same in every look', () => {
    const all = quickOf(SWITCHES, state);
    expect(all.map((one) => one.id)).toEqual([...SWITCHES]);
    expect(all.map((one) => one.name)).toEqual(['Dark Mode', 'Keep Awake', 'Lock', 'Show Desktop', 'Night Light', 'Do Not Disturb', 'Mobile Hotspot']);
    expect(all.map((one) => one.kind)).toEqual(['switch', 'switch', 'button', 'button', 'page', 'page', 'page']);
    for (const one of all) {
      expect(one.name.length, one.id).toBeGreaterThan(0);
      expect(symbols(), one.id).toContain(one.glyph);
    }
    expect(new Set(all.map((one) => one.glyph)).size).toBe(all.length);
  });

  it('are the seven words of hub.switches, each with a page of Windows Settings from Microsoft\u2019s list', () => {
    expect([...SWITCHES]).toEqual(wordsOf('hub.switches'));
    expect(Object.keys(QUICK_PAGES)).toEqual([...SWITCHES]);
    for (const address of Object.values(QUICK_PAGES)) expect(address).toMatch(/^ms-settings:[a-z-]+$/);
    // The three that only open a page open this one.
    expect([QUICK_PAGES.nightLight, QUICK_PAGES.quiet, QUICK_PAGES.hotspot]).toEqual(['ms-settings:nightlight', 'ms-settings:notifications', 'ms-settings:network-mobilehotspot']);
    expect(quickOf(['quiet'], state)[0]!.page).toBe('ms-settings:notifications');
  });

  it('are on or off for a switch, and say so in words, and for the others neither', () => {
    expect(quickOf(['dark', 'awake'], state).map((one) => [one.on, one.detail])).toEqual([
      [true, 'On'],
      [false, 'Off'],
    ]);
    expect(quickOf(['dark', 'awake'], { dark: false, awake: true }).map((one) => one.on)).toEqual([false, true]);
    for (const one of quickOf(['lock', 'desktop', 'nightLight', 'quiet', 'hotspot'], { dark: true, awake: true })) {
      expect([one.on, one.detail], one.id).toEqual([false, null]);
    }
  });

  it('stand in the order of the person, each once, and pass over a word that is none', () => {
    expect(quickOf(['lock', 'dark', 'lock', 'nothing', 'constructor', 'awake'], state).map((one) => one.id)).toEqual(['lock', 'dark', 'awake']);
    expect(quickOf([], state)).toEqual([]);
  });
});

describe('the places that the hub leads to', () => {
  const commands = readFileSync(fileURLToPath(new URL('../../../src-tauri/src/commands.rs', import.meta.url)), 'utf8');

  it('are actions that the core knows, and the actions that the controls run are there too', () => {
    for (const action of [...Object.values(ACTIONS), 'toggle-theme', 'lock', 'show-desktop']) expect(commands, action).toContain(`"${action}" =>`);
    // The page about WowOS's own Settings is asked for by a word after the way in.
    expect(commands).toContain('const SETTINGS_WAY: &str = "settings:"');
  });

  it('open only what the core lets an address be: Settings pages', () => {
    for (const address of Object.values(QUICK_PAGES)) expect(address.startsWith('ms-settings:')).toBe(true);
  });
});

describe('the name of the button of the readings', () => {
  const read = (processor: number | null, memory: number | null) => readingsOf({ processor, memory: memory ?? 0, used: 7.4, total: 16 }).map((one, i) => (i === 1 && memory === null ? { ...one, percent: null } : one));

  it('stands still for as long as the button has the keyboard, so that a screen reader does not say it again every second', () => {
    const name = steadyName();
    expect(name(read(12, 46), false)).toBe('Processor, 12 percent. Memory, 46 percent');
    expect(name(read(20, 47), false)).toBe('Processor, 20 percent. Memory, 47 percent');
    expect(name(read(20, 47), true)).toBe('Processor, 20 percent. Memory, 47 percent');
    expect(name(read(93, 60), true)).toBe('Processor, 20 percent. Memory, 47 percent');
    // The keyboard is somewhere else, and comes again: the figures of that moment.
    expect(name(read(93, 60), false)).toBe('Processor, 93 percent. Memory, 60 percent');
    expect(name(read(94, 60), true)).toBe('Processor, 94 percent. Memory, 60 percent');
  });

  it('takes the first figures when they come while the button has the keyboard already, and stands still from then on', () => {
    const name = steadyName();
    expect(name(read(null, 46), true)).toBe('Processor, not read yet. Memory, 46 percent');
    expect(name(read(12, 46), true)).toBe('Processor, 12 percent. Memory, 46 percent');
    expect(name(read(13, 46), true)).toBe('Processor, 12 percent. Memory, 46 percent');
  });
});

describe('the figures of the readings', () => {
  it('are two dashes before anything has been read', () => {
    const none = readingsOf(null);
    expect(none.map((one) => [one.id, one.text, one.percent, one.ratio, one.detail])).toEqual([
      ['processor', '\u2013', null, null, null],
      ['memory', '\u2013', null, null, null],
    ]);
    expect(readingsSaid(none)).toBe('Processor, not read yet. Memory, not read yet');
  });

  it('have no processor for the first second, which needs two readings', () => {
    const first = readingsOf({ processor: null, memory: 61, used: 9.8, total: 16 });
    expect(first.map((one) => one.text)).toEqual(['\u2013', '61%']);
    expect(first[1]!.detail).toBe('9.8 of 16 GB');
    expect(first[0]!.detail).toBeNull();
  });

  it('are whole percents with a share for a bar, and are said by name', () => {
    const now = readingsOf({ processor: 12, memory: 46, used: 7.4, total: 16 });
    expect(now.map((one) => [one.text, one.percent, one.ratio])).toEqual([
      ['12%', 12, 0.12],
      ['46%', 46, 0.46],
    ]);
    expect(readingsSaid(now)).toBe('Processor, 12 percent. Memory, 46 percent');
  });

  it('are held between nothing and everything, and made whole', () => {
    expect(readingsOf({ processor: 104, memory: -3, used: 0, total: 8 }).map((one) => one.percent)).toEqual([100, 0]);
    expect(readingsOf({ processor: 12.6, memory: 0.4, used: 0, total: 8 }).map((one) => one.percent)).toEqual([13, 0]);
  });
});

describe('the words of the other places', () => {
  it('say what the battery does, and where the sound comes out, and what plays', () => {
    expect(batteryDetail({ saver: false, charging: false })).toBe('On battery');
    expect(batteryDetail({ saver: false, charging: true })).toBe('Charging');
    // Energy saver is told before charging: it is the one that explains a dim display.
    expect(batteryDetail({ saver: true, charging: true })).toBe('Energy saver on');
    expect(outputName({ id: 'a', name: 'Speakers', device: 'USB', kind: 'speakers', current: true })).toBe('Speakers');
    expect(outputName(null)).toBe('No output');
    expect(trackWords({ title: 'Night Drive', artist: 'The Lanterns', app: 'Music', playing: true, canPrevious: true, canNext: true })).toEqual({ title: 'Night Drive', detail: 'The Lanterns \u00b7 Music' });
    expect(trackWords({ title: 'Night Drive', artist: '', app: 'Music', playing: true, canPrevious: false, canNext: false }).detail).toBe('Music');
  });

  it('keep the floor of the brightness that the core keeps', () => {
    expect(BRIGHTNESS_FLOOR).toBe(0.05);
  });
});
