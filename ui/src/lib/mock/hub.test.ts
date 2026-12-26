// What the address of the page changes in the Control Hub of the stand-in: the choices of the person (`?look=`, `?modules=`, `?switches=`, `?today=`) and
// what the computer says (`?battery=`, `?brightness=`, `?music=`, `?sound=`, `?names=`), by themselves and together with `?radios=` and `?load=`.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { isLow } from '../ui/statusText';
import { defaultSettings, initialState } from './data';
import { USUAL, mockCanReadLoad, mockHub, mockLongNames, mockOutputs, mockSays, mockSounds, startOfRadios } from './hub';

const at = (search: string) => vi.stubGlobal('location', { search });
afterEach(() => vi.unstubAllGlobals());

/** The characters of a name, counted as a person counts them: one outside the basic plane is one. */
const length = (name: string) => Array.from(name).length;
const rightToLeft = (name: string) => /[\u0590-\u08ff]/.test(name);

describe('the choices of the person, put into the settings at the start', () => {
  it('ask for nothing when the address says nothing, and then the settings are the usual ones', () => {
    expect(mockHub()).toEqual({});
    expect(initialState().settings.hub).toEqual(defaultSettings().hub);
    at('?surface=panel&look=');
    expect(mockHub()).toEqual({});
  });

  it('take a look by its word, and nothing for a word that is none', () => {
    for (const look of ['tiles', 'list', 'board', 'rings'] as const) {
      at(`?look=${look}`);
      expect(mockHub()).toEqual({ look });
      expect(initialState().settings.hub.look).toBe(look);
    }
    for (const word of ['', 'List', 'grid', 'all']) {
      at(`?look=${word}`);
      expect(mockHub(), word).toEqual({});
    }
  });

  it('take the day as a tab or as a panel of its own, and nothing for another word', () => {
    for (const today of ['tab', 'apart'] as const) {
      at(`?today=${today}`);
      expect(mockHub()).toEqual({ today });
      expect(initialState().settings.hub.today).toBe(today);
    }
    for (const word of ['', 'Tab', 'both']) {
      at(`?today=${word}`);
      expect(mockHub(), word).toEqual({});
    }
  });

  it('take all the words of a list, none, or the words given, cleaned as the core cleans a list', () => {
    at('?modules=all&switches=all');
    expect(mockHub()).toEqual({
      modules: ['connections', 'switches', 'display', 'sound', 'playing', 'readings', 'battery'],
      switches: ['dark', 'awake', 'lock', 'desktop', 'nightLight', 'quiet', 'hotspot'],
    });
    at('?modules=none&switches=none');
    expect(mockHub()).toEqual({ modules: [], switches: [] });
    // Known words, each once, in the order given: what the core keeps of such a list. A space is not part of a word.
    at('?modules=sound,display,sound,bogus,%20battery&switches=lock,dark,lock,airplane,Dark');
    expect(mockHub()).toEqual({ modules: ['sound', 'display', 'battery'], switches: ['lock', 'dark'] });
    // Nothing known is an empty list, as in the core, and nothing given is nothing asked.
    at('?modules=bogus&switches=');
    expect(mockHub()).toEqual({ modules: [] });
  });

  it('are what the first state has, while the usual values of the table stay the ones a reset gives', () => {
    at('?look=rings&modules=readings,battery&switches=none&material=frosted');
    const state = initialState();
    expect(state.settings.hub).toEqual({ look: 'rings', modules: ['readings', 'battery'], switches: [], today: 'apart' });
    // Beside the choice of the glass, and the other groups are not touched.
    expect(state.settings.appearance.material).toBe('frosted');
    expect(state.settings.dock).toEqual(defaultSettings().dock);
    expect(defaultSettings().hub).toEqual({
      look: 'tiles',
      modules: ['connections', 'switches', 'display', 'sound', 'playing', 'battery'],
      switches: ['dark', 'awake'],
      today: 'apart',
    });
  });
});

describe('what the computer says', () => {
  it('is nothing when the address asks for nothing, and the first state has the usual values', () => {
    expect(mockSays()).toEqual({});
    at('?battery=bogus&brightness=yes&music=loud&sound=max&names=short');
    expect(mockSays()).toEqual({});
    vi.unstubAllGlobals();
    const { status } = initialState();
    expect(status.volume).toEqual(USUAL.volume);
    expect(status.media).toEqual(USUAL.media);
    expect(status.battery).toEqual({ present: true, percent: 82, charging: false, saver: false });
    expect(status.brightness).toBe(0.7);
    expect([status.network.name, status.output?.name]).toEqual(['Home', 'Speakers']);
  });

  it('has the five states of a battery, and the sentence of the stand-in for each', () => {
    const battery = (word: string) => {
      at(`?battery=${word}`);
      return initialState().status.battery;
    };
    expect(battery('none')).toEqual({ present: false, percent: 0, charging: false, saver: false });
    expect(battery('low')).toMatchObject({ present: true, charging: false, saver: false });
    expect(isLow(battery('low'))).toBe(true);
    expect(battery('charging')).toMatchObject({ present: true, charging: true, saver: false });
    expect(isLow(battery('charging'))).toBe(false);
    expect(battery('saver')).toMatchObject({ present: true, charging: false, saver: true });
    expect(isLow(battery('saver'))).toBe(false);
    // Plugged in and full counts as charging, as the core says it.
    expect(battery('full')).toEqual({ present: true, percent: 100, charging: true, saver: false });
  });

  it('can have no brightness, no music or paused music, and a volume that is muted, at zero or full', () => {
    at('?brightness=none');
    expect(initialState().status.brightness).toBeNull();
    at('?music=none');
    expect(initialState().status.media).toBeNull();
    at('?music=paused');
    expect(initialState().status.media).toEqual({ ...USUAL.media, playing: false });
    // Muted keeps its level, which is what Windows does; zero is another state, and is not muted.
    at('?sound=muted');
    expect(initialState().status.volume).toEqual({ level: USUAL.volume.level, muted: true });
    at('?sound=zero');
    expect(initialState().status.volume).toEqual({ level: 0, muted: false });
    at('?sound=full');
    expect(initialState().status.volume).toEqual({ level: 1, muted: false });
  });

  it('go together with each other and with the radios and the load', () => {
    at('?battery=low&brightness=none&music=paused&sound=zero&names=long&radios=cable&load=none&look=board');
    const { status, settings } = initialState();
    expect(status.battery.percent).toBe(9);
    expect(status.brightness).toBeNull();
    expect(status.media).toMatchObject({ playing: false, title: expect.stringMatching(/^\p{Script=Arabic}/u) });
    expect(status.volume).toEqual({ level: 0, muted: false });
    expect([status.wifi, status.bluetooth, status.network.kind]).toEqual(['on', 'on', 'ethernet']);
    expect(length(status.network.name)).toBeGreaterThanOrEqual(40);
    expect(mockCanReadLoad()).toBe(false);
    expect(status.load).toBeNull();
    expect(settings.hub.look).toBe('board');
  });

  it('has no music at all rather than a long track when both are asked for', () => {
    at('?music=none&names=long');
    expect(initialState().status.media).toBeNull();
  });
});

describe('long names', () => {
  it('are the network, two outputs, two apps with sound and the track, each of 40 characters and more', () => {
    at('?names=long');
    expect(mockLongNames()).toBe(true);
    const { status } = initialState();
    const outputs = mockOutputs();
    const apps = mockSounds();
    expect(status.network).toMatchObject({ kind: 'wifi', internet: true });
    expect(outputs.map((output) => length(output.name) >= 40)).toEqual([true, true, false]);
    expect(apps.map((app) => [app.id, length(app.name) >= 40])).toEqual([
      ['browser', true],
      ['chat', false],
      ['music', true],
      ['windows', false],
    ]);
    // The unnamed sounds of Windows stay unnamed, and the output that sound comes out of is the first one.
    expect(apps.find((app) => app.id === 'windows')!.name).toBe('');
    expect(status.output).toEqual(outputs[0]);
    const long = [status.network.name, outputs[0]!.name, outputs[1]!.name, apps[0]!.name, apps[2]!.name, status.media!.title, status.media!.artist];
    for (const name of long) expect(length(name), name).toBeGreaterThanOrEqual(40);
  });

  it('have one that is written right to left: the title of the track', () => {
    at('?names=long');
    const { status } = initialState();
    const names = [
      status.network.name,
      ...mockOutputs().map((output) => output.name),
      ...mockSounds().map((app) => app.name),
      status.media!.title,
      status.media!.artist,
      status.media!.app,
    ];
    expect(names.filter(rightToLeft)).toEqual([status.media!.title]);
  });

  it('are the network of the cable too, and there is no name where there is no network', () => {
    at('?names=long&radios=none');
    expect(startOfRadios()).toMatchObject({ network: { kind: 'ethernet' }, wifi: null });
    expect(length(startOfRadios().network.name)).toBeGreaterThanOrEqual(40);
    at('?names=long&radios=held');
    expect(startOfRadios().network.name).toBe('');
  });

  it('are the name of the network that Wi-Fi finds again, because the stand-in puts the one of the start back', async () => {
    at('?names=long');
    vi.resetModules();
    const { HOME } = await import('./hub');
    expect(length(HOME.name)).toBeGreaterThanOrEqual(40);
    expect(HOME.name).toBe(initialState().status.network.name);
  });

  it('are the usual names when the address does not ask for them', () => {
    expect(mockOutputs().map((output) => output.name)).toEqual(['Speakers', 'Headphones', 'Desk Display']);
    expect(mockSounds().map((app) => app.name)).toEqual(['Browser', 'Messages', 'Music', '']);
    expect(startOfRadios().network.name).toBe('Home');
    at('?radios=cable');
    expect(startOfRadios().network.name).toBe('Office');
  });
});
