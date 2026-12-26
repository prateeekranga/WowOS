// What the Control Hub shows, in which order and in which words, kept apart from its pages so that it can be tested.

import { t, type StringKey } from './strings';
import type { HubLook, HubModule, HubSwitch, MediaStatus, OutputKind, StatusLoad, SystemStatus } from './types';
import type { GlyphName } from './ui/Glyph.svelte';

/**
 * What the four looks of the Control Hub have in common, in CSS pixels: the panel's width and its corner radius, the space between the frame and
 * what is in it, and the gap between the parts. The frame, the panel and the pictures in Settings all read this, so a look has these four
 * numbers in one place. Tiles is the hub as it was before there were looks; the others are taken from the drawings that the looks were
 * made from. A radius that is the corner of a part inside is `radius - padding`: 8 in List and Board, 14 in Rings.
 */
export const LOOKS: Record<HubLook, { width: number; radius: number; padding: number; gap: number }> = {
  tiles: { width: 324, radius: 22, padding: 12, gap: 10 },
  list: { width: 304, radius: 16, padding: 8, gap: 0 },
  board: { width: 456, radius: 20, padding: 12, gap: 8 },
  rings: { width: 312, radius: 30, padding: 16, gap: 12 },
};

/** A radio that has a switch. The word is also the core's (`set_radio`). */
export type Radio = 'wifi' | 'bluetooth';

/** A connection of the computer that the hub shows: its network, or a radio that it can switch. */
export type Connection = 'network' | Radio;

export const RADIO_NAMES: Record<Radio, StringKey> = { wifi: 'hub.wifi', bluetooth: 'hub.bluetooth' };

/**
 * What the connections module shows, in order. The network has a place of its own besides the switch for Wi-Fi when there is a cable, and
 * instead of it when there is no such radio.
 */
export function connectionsOf({ network, wifi, bluetooth }: Pick<SystemStatus, 'network' | 'wifi' | 'bluetooth'>): Connection[] {
  const connections: Connection[] = [];
  if (wifi === null || network.kind === 'ethernet' || network.kind === 'cellular') connections.push('network');
  if (wifi !== null) connections.push('wifi');
  if (bluetooth !== null) connections.push('bluetooth');
  return connections;
}

/** The name of the network's place and the words under it. A place for a radio has `radioDetail`. */
export function networkWords(network: SystemStatus['network']): { title: string; detail: string } {
  const title = network.kind === 'wifi' ? t('hub.wifi') : network.kind === 'ethernet' ? t('status.network.ethernet') : t('hub.network');
  const detail = network.kind === 'none' ? t('status.network.none') : !network.internet ? t('hub.noInternet') : network.name || t('hub.on');
  return { title, detail };
}

/**
 * The words under the name of a radio. `asked` is what a press has asked for, as long as it is under way: it takes a second or two.
 * For Wi-Fi that is on they say what it is connected to.
 */
export function radioDetail(radio: Radio, status: Pick<SystemStatus, 'network' | 'wifi' | 'bluetooth'>, asked: boolean | null): string {
  if (asked !== null) return t(asked ? 'hub.turningOn' : 'hub.turningOff');
  const state = status[radio];
  // One that is gone while the hub is open: a stick that was pulled out.
  if (state === 'blocked' || state === null) return t('hub.blocked');
  if (state === 'off') return t('hub.off');
  if (radio === 'bluetooth') return t('hub.on');
  const { kind, name, internet } = status.network;
  if (kind !== 'wifi') return t('status.network.none');
  return internet ? name || t('hub.on') : t('hub.noInternet');
}

/** Something that has to be said under the tiles, and the action that opens the place where something can be done about it. */
export interface Note {
  words: string;
  action: string;
}

/** A radio that nobody can switch from here was pressed. */
export function heldNote(radio: Radio): Note {
  return { words: t('hub.heldOff', { name: t(RADIO_NAMES[radio]) }), action: `${radio}-settings` };
}

/** `set_radio` was refused. Null when there is nothing to say: this radio is being switched already. */
export function refusedNote(radio: Radio, on: boolean, error: unknown): Note | null {
  const code = (error instanceof Error ? error.message : String(error)).trim();
  if (code === 'busy') return null;
  const name = t(RADIO_NAMES[radio]);
  if (code === 'not-allowed') return { words: t('hub.notAllowed', { name }), action: 'radio-settings' };
  return { words: t(on ? 'hub.notTurnedOn' : 'hub.notTurnedOff', { name }), action: `${radio}-settings` };
}

// The page about sound ----------------------------------------------------------------------------

export const OUTPUT_GLYPHS: Record<OutputKind, GlyphName> = { speakers: 'speakers', headphones: 'headphones', screen: 'screen', other: 'sound' };

/** The `id` of the sounds that Windows itself makes, among the apps. They have no name and no picture. */
export const WINDOWS_SOUNDS = 'windows';

/** The ids in the order in which their rows are shown: those that are known already, and then the ones that have come. */
export function remembered(known: readonly string[], rows: readonly { id: string }[]): readonly string[] {
  const come = rows.map((row) => row.id).filter((id) => !known.includes(id));
  return come.length > 0 ? [...known, ...come] : known;
}

/**
 * The rows in the order of `known`. The core sorts the apps by their names, and an app that begins to play would push the others
 * down, away from a pointer that is about to move one of them; here it comes last, and one that was away has its old place again.
 */
export function inPlace<Row extends { id: string }>(known: readonly string[], rows: readonly Row[]): Row[] {
  const place = (row: Row) => {
    const at = known.indexOf(row.id);
    return at < 0 ? known.length : at;
  };
  return [...rows].sort((a, b) => place(a) - place(b));
}

// What is drawn ------------------------------------------------------------------------------------

/** The lowest level the core will set for the brightness (`MIN_BACKLIGHT` in `status.rs`): at 0% many panels go black.
 * A slider's low end stands for it. */
export const BRIGHTNESS_FLOOR = 0.05;

/** The four kinds of block a look has to draw. Each module belongs to one, and modules of one kind that stand side by side are one block. */
export type BlockKind = 'toggles' | 'levels' | 'playing' | 'figures';

const KIND_OF: Record<HubModule, BlockKind> = {
  connections: 'toggles',
  switches: 'toggles',
  display: 'levels',
  sound: 'levels',
  playing: 'playing',
  readings: 'figures',
  battery: 'figures',
};

/** A symbol for each module, for the list in Settings and for any look that wants one. */
export const MODULE_GLYPHS: Record<HubModule, GlyphName> = {
  connections: 'wifi',
  switches: 'hub',
  display: 'sun',
  sound: 'sound',
  playing: 'note',
  readings: 'chip',
  battery: 'battery',
};

/**
 * What a block is made of: its kind, and the modules in it in the person's order (`toggles`: connections and switches; `levels`: display and sound;
 * `figures`: readings and battery).
 */
export interface Block {
  kind: BlockKind;
  parts: HubModule[];
}

/**
 * Whether the computer has nothing for this module: no brightness to set (a desktop display that does not allow it), no battery, or, when the
 * person's quick switches are given, none chosen. The hub leaves such a module out; the page in Settings says `Not on this computer` and
 * still lets it be switched on.
 */
export function lacks(module: HubModule, status: Pick<SystemStatus, 'brightness' | 'battery'>, switches?: readonly HubSwitch[]): boolean {
  if (module === 'display') return status.brightness === null;
  if (module === 'battery') return !status.battery.present;
  if (module === 'switches') return switches !== undefined && switches.length === 0;
  return false;
}

/**
 * What is drawn, in the person's order: the modules that the computer has, with the neighbours of a kind joined into one block. A module that is
 * left out closes its place, so the ones on both sides of it become neighbours. A word that is no module, and a second one of the same, are passed over.
 * `switches` is the person's list of quick switches: without any, that module has nothing to show.
 */
export function blocksOf(modules: readonly string[], status: Pick<SystemStatus, 'brightness' | 'battery'>, switches?: readonly HubSwitch[]): Block[] {
  const blocks: Block[] = [];
  const seen = new Set<string>();
  for (const word of modules) {
    if (!Object.hasOwn(KIND_OF, word) || seen.has(word)) continue;
    seen.add(word);
    const module = word as HubModule;
    if (lacks(module, status, switches)) continue;
    const kind = KIND_OF[module];
    const last = blocks[blocks.length - 1];
    if (last?.kind === kind) last.parts.push(module);
    else blocks.push({ kind, parts: [module] });
  }
  return blocks;
}

// The quick switches ----------------------------------------------------------------------------------

/** How a quick switch is pressed: `switch` has a state and is on or off; `button` does something once; `page` only opens a page of Windows Settings. */
export type QuickKind = 'switch' | 'button' | 'page';

export interface Quick {
  id: HubSwitch;
  name: string;
  glyph: GlyphName;
  kind: QuickKind;
  /** Only a `switch` is ever on. */
  on: boolean;
  /** `On` or `Off` for a switch, where a look has room for the word; nothing for the others. */
  detail: string | null;
  /** The page of Windows Settings that a right-click, or the Menu key, opens for it (`QUICK_PAGES`). */
  page: string;
}

/**
 * The page of Windows Settings that goes with each quick switch, as Microsoft lists them
 * (https://learn.microsoft.com/windows/apps/develop/launch/launch-settings). The last three are what a press opens: nothing documented sets them.
 */
export const QUICK_PAGES: Record<HubSwitch, string> = {
  dark: 'ms-settings:colors',
  awake: 'ms-settings:powersleep',
  lock: 'ms-settings:lockscreen',
  desktop: 'ms-settings:taskbar',
  nightLight: 'ms-settings:nightlight',
  quiet: 'ms-settings:notifications',
  hotspot: 'ms-settings:network-mobilehotspot',
};

const QUICK: Record<HubSwitch, { name: StringKey; glyph: GlyphName; kind: QuickKind }> = {
  dark: { name: 'hub.darkMode', glyph: 'moon', kind: 'switch' },
  awake: { name: 'hub.keepAwake', glyph: 'cup', kind: 'switch' },
  lock: { name: 'hub.lock', glyph: 'lock', kind: 'button' },
  desktop: { name: 'hub.showDesktop', glyph: 'desktop', kind: 'button' },
  nightLight: { name: 'hub.nightLight', glyph: 'warm', kind: 'page' },
  quiet: { name: 'hub.doNotDisturb', glyph: 'quiet', kind: 'page' },
  hotspot: { name: 'hub.hotspot', glyph: 'hotspot', kind: 'page' },
};

/**
 * The quick switches in the person's order, each with the name, symbol and kind that every look draws the same. A word that is none, and a second
 * one of the same, are passed over.
 */
export function quickOf(ids: readonly string[], state: { dark: boolean; awake: boolean }): Quick[] {
  return ids
    .filter((id, at): id is HubSwitch => Object.hasOwn(QUICK, id) && ids.indexOf(id) === at)
    .map((id) => {
      const { name, glyph, kind } = QUICK[id];
      const on = kind === 'switch' && (id === 'dark' ? state.dark : state.awake);
      return { id, name: t(name), glyph, kind, on, detail: kind === 'switch' ? t(on ? 'hub.on' : 'hub.off') : null, page: QUICK_PAGES[id] };
    });
}

// What else is said in words ----------------------------------------------------------------------------

/** What the battery's place says under its name. */
export function batteryDetail(battery: Pick<SystemStatus['battery'], 'saver' | 'charging'>): string {
  return battery.saver ? t('hub.saver') : battery.charging ? t('hub.charging') : t('hub.onBattery');
}

/** What the sound's place says besides its name: where the sound comes out. The name of an output comes from its driver. */
export function outputName(output: SystemStatus['output']): string {
  return output ? output.name : t('hub.noOutput');
}

/** What is playing: the track, and under it the artist and the app. All three are what another program says. */
export function trackWords(media: MediaStatus): { title: string; detail: string } {
  return { title: media.title, detail: [media.artist, media.app].filter(Boolean).join(' · ') };
}

/** One figure of the readings. `percent` is null until it has been read; `text` is then a dash. */
export interface Reading {
  id: 'processor' | 'memory';
  name: string;
  percent: number | null;
  /** `12%`, or `–` while there is none. */
  text: string;
  /** How full a bar or a ring is, 0 to 1. Null as `percent` is. */
  ratio: number | null;
  /** What a screen reader says: the name and the figure in words. */
  said: string;
  /** The memory also says how much it is: `9.8 of 16 GB`. */
  detail: string | null;
}

const DASH = '\u2013';

/**
 * Processor and memory from what the core read. Before the first reading, and when Windows does not say, both are dashes; the processor alone
 * is one for the first second, as it needs two readings to be told.
 */
export function readingsOf(load: StatusLoad | null): Reading[] {
  const make = (id: Reading['id'], percent: number | null, detail: string | null): Reading => {
    const name = t(id === 'processor' ? 'hub.processor' : 'hub.memory');
    const known = percent === null ? null : Math.max(0, Math.min(100, Math.round(percent)));
    return {
      id,
      name,
      percent: known,
      text: known === null ? DASH : `${known}%`,
      ratio: known === null ? null : known / 100,
      said: known === null ? t('hub.readingNone', { name }) : t('hub.readingSaid', { name, value: known }),
      detail,
    };
  };
  return [
    make('processor', load?.processor ?? null, null),
    make('memory', load?.memory ?? null, load ? t('hub.memoryOf', { used: load.used, total: load.total }) : null),
  ];
}

/** What the one button of the readings says to a screen reader: both figures, by name. */
export function readingsSaid(readings: readonly Reading[]): string {
  return readings.map((reading) => reading.said).join('. ');
}

/**
 * What the button of the readings is called from one reading to the next. The figures change every second, and a screen reader speaks every change of the name of what has
 * the keyboard: so the name stays what it was from the moment the button has it, or from the first figures when they come later. On the screen the figures go on.
 */
export function steadyName(): (readings: readonly Reading[], focused: boolean) => string {
  let held: string | null = null;
  return (readings, focused) => {
    const now = readingsSaid(readings);
    if (!focused) held = null;
    else if (held === null && readings.every((reading) => reading.percent !== null)) held = now;
    return held ?? now;
  };
}

/** A place that is not on the page of the hub's own, in the words of the core's `run_action`; the quick switches have `QUICK_PAGES` instead. */
export const ACTIONS = {
  network: 'network-settings',
  wifi: 'wifi-settings',
  bluetooth: 'bluetooth-settings',
  battery: 'battery-settings',
  readings: 'task-manager',
} as const;

/** A place that something of the hub leads to: a page of Windows Settings, or Task Manager. What `Hub.openPage` is asked for. */
export type PageId = HubSwitch | keyof typeof ACTIONS;
