import type { AppSound, BatteryStatus, MediaStatus, NetworkStatus, RadioState, Settings, SoundOutput, StatusLoad, SystemStatus } from '../types';
import { entryOf } from './settings';

// What the stand-in computer has for the Control Hub: radios, outputs, apps with sound and the load of the computer. `src-tauri/src/commands.rs`
// and `crates/wowos-shell/src/{radios,sound,load}.rs` are the real ones. What the page's address changes of all this stands further down:
// `?radios=`, `?load=`, `?battery=`, `?brightness=`, `?music=`, `?sound=` and `?names=` for what the computer says, `?look=`, `?modules=`,
// `?switches=` and `?today=` for what the person chose.

/** What a switch of the page's address says, or null when it says nothing, or there is no page (the tests of the core run without one). */
function asked(name: string): string | null {
  return typeof location === 'undefined' ? null : new URLSearchParams(location.search).get(name);
}

/** `?names=long`: the names that a real computer has when nobody has tidied them, 40 characters and more, one of them written right to left. */
export function mockLongNames(): boolean {
  return asked('names') === 'long';
}

/** The words of the usual name, or of the long one under `?names=long`. */
function named(usual: string, long: string): string {
  return mockLongNames() ? long : usual;
}

/**
 * How the radios of the stand-in behave: as they should, or as `?radios=` in the page's address says. `refused`: Windows does not
 * let apps switch them. `failed`: it tries and nothing happens. `held`: a switch on the computer holds them off. `none`: there
 * are none, and the computer is on a cable. `cable`: it is on a cable and has radios.
 */
export type Radios = 'usual' | 'refused' | 'failed' | 'held' | 'none' | 'cable';

export function mockRadios(): Radios {
  return (['refused', 'failed', 'held', 'none', 'cable'] as const).find((one) => one === asked('radios')) ?? 'usual';
}

const homeNetwork = (): NetworkStatus => ({
  kind: 'wifi',
  name: named('Home', 'Riverside Apartments Residents Network 5 GHz'),
  bars: 3,
  internet: true,
});
const officeNetwork = (): NetworkStatus => ({
  kind: 'ethernet',
  name: named('Office', 'Corporate Headquarters Third Floor Wired Network'),
  bars: 4,
  internet: true,
});

/**
 * The network that Wi-Fi finds again when it is switched on. The core stand-in puts it back, so it is the one of the start: the address of
 * a page does not change while the page is open.
 */
export const HOME: NetworkStatus = homeNetwork();
export const NOWHERE: NetworkStatus = { kind: 'none', name: '', bars: 0, internet: false };

/** What the status says of the network and the radios at the start. */
export function startOfRadios(how = mockRadios()): Pick<SystemStatus, 'network' | 'wifi' | 'bluetooth'> {
  if (how === 'none') return { network: officeNetwork(), wifi: null, bluetooth: null };
  if (how === 'cable') return { network: officeNetwork(), wifi: 'on', bluetooth: 'on' };
  if (how === 'held') return { network: NOWHERE, wifi: 'blocked', bluetooth: 'blocked' };
  return { network: homeNetwork(), wifi: 'on', bluetooth: 'off' };
}

/** How long the radio of the stand-in takes to go on or off, and how long it then takes to find its network, in milliseconds. */
export const SWITCH_MS = 900;
export const CONNECT_MS = 1500;

/** The status with a radio on or off. Off, Wi-Fi is connected to nothing at once; on, it takes a while (`CONNECT_MS`). */
export function withRadio(status: SystemStatus, radio: 'wifi' | 'bluetooth', on: boolean): SystemStatus {
  const state: RadioState = on ? 'on' : 'off';
  if (radio === 'bluetooth') return { ...status, bluetooth: state };
  return { ...status, wifi: state, network: status.network.kind === 'wifi' ? NOWHERE : status.network };
}

export function mockOutputs(): SoundOutput[] {
  return [
    {
      id: 'out-1',
      name: named('Speakers', 'Speakers (Realtek High Definition Audio Built-in Speaker)'),
      device: 'Built-in Audio',
      kind: 'speakers',
      current: true,
    },
    {
      id: 'out-2',
      name: named('Headphones', 'Headset Earphone (Jabra Evolve2 85 Stereo Hands-Free)'),
      device: 'USB Headset',
      kind: 'headphones',
      current: false,
    },
    { id: 'out-3', name: 'Desk Display', device: 'Display Audio', kind: 'screen', current: false },
  ];
}

export function mockSounds(): AppSound[] {
  return [
    { id: 'browser', name: named('Browser', 'Browser with Many Tabs for Research and Reading'), level: 1, muted: false, playing: false },
    { id: 'chat', name: 'Messages', level: 0.45, muted: true, playing: false },
    { id: 'music', name: named('Music', 'Music Player: The Complete Listening Experience'), level: 0.8, muted: false, playing: true },
    { id: 'windows', name: '', level: 0.6, muted: false, playing: false },
  ];
}

/** How often the stand-in reads the load while the hub looks: the tick of the status loop in `crates/wowos-shell/src/status.rs`. */
export const LOAD_MS = 1000;

/** Whether the stand-in computer can say how hard it works: `?load=none` says it cannot, and `status.load` stays null as it does when Windows will not tell. */
export function mockCanReadLoad(): boolean {
  return asked('load') !== 'none';
}

/**
 * The load at the `reading`th reading since the hub was opened, from 0, made up so that it moves. As in the real one (`load::Meter`), the
 * processor needs two readings to make a difference and is none at the first; memory is whole percent, and `used` and `total` are
 * gigabytes to one decimal.
 */
export function mockLoad(reading: number): StatusLoad {
  const total = 16;
  const memory = Math.round(61 + 3 * Math.sin(reading / 9));
  const processor = Math.round(Math.min(100, Math.max(1, 22 + 14 * Math.sin(reading / 2) + 8 * Math.sin(reading * 1.7))));
  return { processor: reading === 0 ? null : processor, memory, used: Math.round((total * memory) / 10) / 10, total };
}

// What the page's address says of the computer ---------------------------------------------------------------------------------------

/** What the stand-in computer says of the volume and of what plays when nothing is asked for; `initialState` has the same, and a test holds them equal. */
export const USUAL: { volume: SystemStatus['volume']; media: MediaStatus } = {
  volume: { level: 0.6, muted: false },
  media: { title: 'Night Drive', artist: 'The Lanterns', app: 'Music', playing: true, canPrevious: true, canNext: true },
};

/** The batteries of `?battery=`. Plugged in counts as charging, also when it is full (`status::battery_from`). */
const BATTERIES = {
  none: { present: false, percent: 0, charging: false, saver: false },
  low: { present: true, percent: 9, charging: false, saver: false },
  charging: { present: true, percent: 64, charging: true, saver: false },
  saver: { present: true, percent: 41, charging: false, saver: true },
  full: { present: true, percent: 100, charging: true, saver: false },
} satisfies Record<string, BatteryStatus>;

/** The sound of `?sound=`. At zero and not muted is another state than muted: Windows has both. */
const VOLUMES = {
  muted: { ...USUAL.volume, muted: true },
  zero: { level: 0, muted: false },
  full: { level: 1, muted: false },
} satisfies Record<string, SystemStatus['volume']>;

/** The track under `?names=long`: its title is Arabic and has 47 characters, and it stands beside a long artist. */
const LONG_TRACK = {
  title: 'ليالي المدينة الطويلة على الطريق الساحلي القديم',
  artist: 'The Lanterns with the Long Night Chamber Orchestra',
};

/** The part of the status that the address changes: only what it asks for, so that the usual values stay where `initialState` has them. */
export type Says = Partial<Pick<SystemStatus, 'battery' | 'volume' | 'brightness' | 'media'>>;

/**
 * What the computer says, as `?battery=none|low|charging|saver|full`, `?brightness=none` (the display does not allow it), `?music=none|paused`,
 * `?sound=muted|zero|full` and `?names=long` ask. Other words ask for nothing. The network, the outputs and the apps with sound have their long
 * names from `startOfRadios`, `mockOutputs` and `mockSounds`.
 */
export function mockSays(): Says {
  const says: Says = {};
  const battery = (Object.keys(BATTERIES) as (keyof typeof BATTERIES)[]).find((one) => one === asked('battery'));
  if (battery) says.battery = BATTERIES[battery];
  const sound = (Object.keys(VOLUMES) as (keyof typeof VOLUMES)[]).find((one) => one === asked('sound'));
  if (sound) says.volume = VOLUMES[sound];
  if (asked('brightness') === 'none') says.brightness = null;
  const music = (['none', 'paused'] as const).find((one) => one === asked('music'));
  if (music === 'none') says.media = null;
  else if (music === 'paused' || mockLongNames()) {
    says.media = { ...USUAL.media, ...(mockLongNames() && LONG_TRACK), ...(music === 'paused' && { playing: false }) };
  }
  return says;
}

/** The words of a list, as `?modules=` and `?switches=` give them: `all`, `none`, or words with commas. Nothing given is nothing asked. */
function wordsOf(name: 'hub.modules' | 'hub.switches', given: string | null): string[] | undefined {
  const known = entryOf(name)?.words ?? [];
  if (given === null || given === '') return undefined;
  if (given === 'all') return [...known];
  if (given === 'none') return [];
  // Cleaned as the core cleans a list (`settings::sanitize`): known words, each once, in the order given.
  // A space that a hand-typed address has is not part of a word.
  return given
    .split(',')
    .map((word) => word.trim())
    .filter((word, at, all) => known.includes(word) && all.indexOf(word) === at);
}

/**
 * What the page's address says of the Control Hub's own choices, which the person of the stand-in made at the start: `?look=tiles|list|board|rings`,
 * `?modules=`, `?switches=` and `?today=apart|tab`. Only what is asked for comes back, as in `mockGlass`; the table's defaults, which a reset gives, stay
 * what they are.
 */
export function mockHub(): Partial<Settings['hub']> {
  const hub: Partial<Settings['hub']> = {};
  const look = (entryOf('hub.look')?.words ?? []).find((one) => one === asked('look')) as Settings['hub']['look'] | undefined;
  if (look) hub.look = look;
  const modules = wordsOf('hub.modules', asked('modules'));
  if (modules) hub.modules = modules as Settings['hub']['modules'];
  const switches = wordsOf('hub.switches', asked('switches'));
  if (switches) hub.switches = switches as Settings['hub']['switches'];
  const today = (entryOf('hub.today')?.words ?? []).find((one) => one === asked('today')) as Settings['hub']['today'] | undefined;
  if (today) hub.today = today;
  return hub;
}
