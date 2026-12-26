// How the stand-in core changes, resets and takes back settings: the way the real core does (`settings::apply`, `journal.rs` and the gate of
// `change_settings` in `src-tauri/src/commands.rs`), with the words, ranges and defaults of `crates/wowos-shell/src/settings_table.json`,
// which the real core is held to as well. A change that the real core refuses is refused here with the same sentence, so that a page that is
// tried in a browser shows what it will show in the program. Nothing here touches the page or the state: every function takes the
// settings it is to judge and answers new ones.

import table from '../../../../crates/wowos-shell/src/settings_table.json';
import { MOST_WEB_ADDRESS, webAddressFits } from '../search/engines';
import type { Settings, SettingsTableEntry } from '../types';
import { shortcutRefusal } from './shortcut';

/** Every setting there is, in the order of the file. */
export const settingsTable = table as unknown as SettingsTableEntry[];
const byName = new Map(settingsTable.map((entry) => [entry.name, entry]));

/** The line of the table for a setting, or undefined for a name that is none (a place in a list, a group, a typing mistake). */
export const entryOf = (name: string): SettingsTableEntry | undefined => byName.get(name);

/** The most settings that one change or one reset may name, as in the real core. */
export const MOST_CHANGES = 64;
export const MOST_RESETS = 256;

/** What made the changes that can be taken back (`journal::What`): a reset, a ready-made style, or a settings file that was loaded. */
export type JournalWhat = 'reset' | 'style' | 'file';

/** What a reset, a style or a loaded file changed: for each setting what it was and what it was made. */
export interface Journal {
  what: JournalWhat;
  steps: { name: string; was: unknown; became: unknown }[];
}

export const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value);

/** The values compared as the file would write them. */
const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/**
 * Finds the setting a path names the way the real core does (`settings::apply`): the dots become the slashes of a JSON pointer, which
 * may also step into a list by its position. Undefined when there is no such setting. `holder[key]` is the setting itself, and `name` is
 * its name spelled with dots, which is what the table and the rules for shortcuts go by: the core judges what a change comes to and not how
 * the path was written, so `search/shortcut` is the setting `search.shortcut`.
 */
export function settingSlot(
  root: unknown,
  path: string,
): { holder: Record<string, unknown> | unknown[]; key: string; name: string } | undefined {
  const tokens = `/${path.replaceAll('.', '/')}`
    .split('/')
    .slice(1)
    .map((token) => token.replaceAll('~1', '/').replaceAll('~0', '~'));
  let node: unknown = root;
  for (const [at, token] of tokens.entries()) {
    let next: unknown;
    if (Array.isArray(node)) {
      if (!/^(?:0|[1-9][0-9]*)$/.test(token) || Number(token) >= node.length) return undefined;
      next = node[Number(token)];
    } else if (isObject(node) && Object.hasOwn(node, token)) {
      next = node[token];
    } else {
      return undefined;
    }
    if (at === tokens.length - 1) return { holder: node as Record<string, unknown> | unknown[], key: token, name: tokens.join('.') };
    node = next;
  }
  return undefined;
}

/** The value of the setting `name`, or undefined when no setting has that name. */
export function valueOf(settings: Settings, name: string): unknown {
  const slot = settingSlot(settings, name);
  return slot ? (slot.holder as Record<string, unknown>)[slot.key] : undefined;
}

// What is said of a refusal ---------------------------------------------------------------------------------------------------

/** How the real core's reader (serde) names what it was given, in the words of its refusals. */
function shown(value: unknown): string {
  if (value === null || (typeof value === 'number' && !Number.isFinite(value))) return 'null';
  if (typeof value === 'boolean') return `boolean \`${value}\``;
  if (typeof value === 'number') return Number.isInteger(value) ? `integer \`${value}\`` : `floating point \`${value}\``;
  if (typeof value === 'string') return `string ${JSON.stringify(value)}`;
  return Array.isArray(value) ? 'sequence' : 'map';
}

const invalidType = (value: unknown, expected: string) => `invalid type: ${shown(value)}, expected ${expected}`;

/** `a`, `a` or `b`, one of `a`, `b`, `c`: the way serde lists the words of an enum. */
function oneOf(words: string[]): string {
  const quoted = words.map((word) => `\`${word}\``);
  if (quoted.length <= 2) return quoted.join(' or ');
  return `one of ${quoted.join(', ')}`;
}

/**
 * How the core holds a whole number: an `i32` where the table's range goes below zero (the hue), else a `u32`. What it refuses of a number
 * is told with the name of the type.
 */
function wholeOf(entry: SettingsTableEntry): { name: string; least: number; most: number } {
  return (entry.min ?? 0) < 0 ? { name: 'i32', least: -2_147_483_648, most: 2_147_483_647 } : { name: 'u32', least: 0, most: 4_294_967_295 };
}

/**
 * The value as the setting holds it. The core's reader takes a map of one known word and nothing (`{"blue": null}`) for that word, as a
 * unit variant of an enum is written in JSON; no page sends one, but the same answer is given here. Any other value is as it came.
 */
function wordOf(entry: SettingsTableEntry | undefined, value: unknown): unknown {
  if (entry?.type !== 'word' || !isObject(value)) return value;
  const keys = Object.keys(value);
  return keys.length === 1 && value[keys[0]!] === null && (entry.words ?? []).includes(keys[0]!) ? keys[0] : value;
}

/** What the real core says to a value that is not one the setting takes, or null when it is one. A number outside the range is one: it is brought inside. */
function refusal(entry: SettingsTableEntry | undefined, old: unknown, value: unknown): string | null {
  switch (entry?.type) {
    case 'yes':
      return typeof value === 'boolean' ? null : invalidType(value, 'a boolean');
    case 'clock':
      // The clock may follow Windows: a yes, a no, or nothing (`Option<bool>`).
      return value === null || typeof value === 'boolean' ? null : invalidType(value, 'a boolean');
    case 'whole': {
      const { name, least, most } = wholeOf(entry);
      if (typeof value !== 'number' || !Number.isFinite(value) || !Number.isInteger(value)) return invalidType(value, name);
      return value >= least && value <= most ? null : `invalid value: ${shown(value)}, expected ${name}`;
    }
    case 'number':
      return typeof value === 'number' && Number.isFinite(value) ? null : invalidType(value, 'f64');
    case 'word': {
      const words = entry.words ?? [];
      if (typeof value === 'string') return words.includes(value) ? null : `unknown variant \`${value}\`, expected ${oneOf(words)}`;
      if (isObject(value)) {
        // A map of one known word and nothing has been taken for that word (`wordOf`); what is left is not one.
        const keys = Object.keys(value);
        if (keys.length !== 1) return 'invalid value: map, expected map with a single key';
        return words.includes(keys[0]!) ? invalidType(value, 'string') : `unknown variant \`${keys[0]}\`, expected ${oneOf(words)}`;
      }
      return invalidType(value, 'string or map');
    }
    case 'chord':
    case 'text':
      return typeof value === 'string' ? null : invalidType(value, 'a string');
    case 'list':
    case 'pins': {
      if (!Array.isArray(value)) return invalidType(value, 'a sequence');
      const bad = value.find((item) => typeof item !== 'string');
      return bad === undefined ? null : invalidType(bad, 'a string');
    }
    default:
      // A place in a list, which is the kind of what stands there now (the real core goes by the type of the field).
      if (typeof old === 'string') return typeof value === 'string' ? null : invalidType(value, 'a string');
      if (typeof old === 'boolean') return typeof value === 'boolean' ? null : invalidType(value, 'a boolean');
      return null;
  }
}

// The address of the person's own web engine -------------------------------------------------------------------------------------

export { MOST_WEB_ADDRESS, webAddressFits };

/** What `apply` says when it refuses a web address: a code, for the page to word. */
export const REFUSED_WEB_ADDRESS = 'web-address';

// Tidying --------------------------------------------------------------------------------------------------------------------

/**
 * `value` brought to a multiple of `step` the way the core does it (`sanitize`): a step of a whole number or more by dividing, a fraction of
 * one by multiplying with how many there are in one, and halves away from zero, which `Math.round` does not do for a number below zero.
 */
export function steppedTo(value: number, step: number): number {
  const part = Math.abs(value);
  const kept = step >= 1 ? Math.round(part / step) * step : Math.round(part * Math.round(1 / step)) / Math.round(1 / step);
  // `+ 0` makes a zero that came out of a number below zero the plain one.
  return Math.sign(value) * kept + 0;
}

/** What the core does to settings after every change (`settings::sanitize`): numbers inside their range and on their step, lists of words cleaned, shortcuts trimmed. */
export function tidy(settings: Settings): void {
  for (const entry of settingsTable) {
    const slot = settingSlot(settings, entry.name);
    if (!slot) continue;
    const holder = slot.holder as Record<string, unknown>;
    const held = holder[slot.key];
    if ((entry.type === 'whole' || entry.type === 'number') && typeof held === 'number' && entry.min !== undefined && entry.max !== undefined) {
      // A count that may be nothing keeps its 0, which stands for "as many as fit".
      const inside = entry.zero === true && held === 0 ? 0 : Math.min(entry.max, Math.max(entry.min, held));
      holder[slot.key] = entry.step === undefined ? inside : steppedTo(inside, entry.step);
    } else if (entry.type === 'text' && typeof held === 'string') {
      // Never kept as it stands: an address that is not a good one is none. `applySetting` refuses it first, so only a loaded file comes here.
      const trimmed = held.trim();
      holder[slot.key] = webAddressFits(trimmed) ? trimmed : '';
    } else if (entry.type === 'list' && Array.isArray(held)) {
      // Known words, each once, in the person's order; may be empty.
      const known = entry.words ?? [];
      holder[slot.key] = held.filter((word, at) => typeof word === 'string' && known.includes(word) && held.indexOf(word) === at);
    } else if (entry.type === 'chord' && typeof held === 'string') {
      holder[slot.key] = held.trim();
    }
  }
}

// One change --------------------------------------------------------------------------------------------------------------------

/**
 * Changes the setting `path` of `settings` the way `settings::apply` does, and tidies them. Throws with the real core's sentence when the path
 * names no setting or a group, the value is not one the setting takes, or the shortcut cannot be taken; then nothing has changed.
 */
export function applySetting(settings: Settings, path: string, value: unknown): void {
  const copy = structuredClone(settings);
  const slot = settingSlot(copy, path);
  if (!slot) throw new Error(`no setting named ${path}`);
  const holder = slot.holder as Record<string, unknown>;
  const old = holder[slot.key];
  if (isObject(old)) throw new Error(`${path} is a group of settings, not one setting`);
  const entry = entryOf(slot.name);
  const taken = wordOf(entry, value);
  const problem = refusal(entry, old, taken);
  if (problem) throw new Error(`${path}: ${problem}`);
  holder[slot.key] = structuredClone(taken);
  const unusable = shortcutRefusal(slot.name, taken);
  if (unusable) throw new Error(unusable);
  // Judged as the shortcut is: on the result, and refused with a code when tidying would alter it, so that "done" is never the answer to a change
  // that was not made. Spaces around it are only trimmed.
  if (entry?.type === 'text' && taken !== old && !webAddressFits(String(taken).trim())) throw new Error(REFUSED_WEB_ADDRESS);
  tidy(copy);
  Object.assign(settings, copy);
}

/** Whether the dock's list of apps differs: it changes through `pin_app` and `move_dock_app`, which check what they are asked to pin. */
export const pinsDiffer = (before: Settings, after: Settings): boolean => !same(before.dock.pins, after.dock.pins);

/** The sentence for a change of the dock's pins by way of the settings. */
export const PINS_REFUSED = 'pins change through pin_app';
/** The sentence for a page that writes `general.inPlace` = yes: only Keep, after the trial, does (`IN_PLACE_REFUSED` in `commands.rs`). */
export const IN_PLACE_REFUSED = "general.inPlace is switched on by keeping the taskbar's trial (start_taskbar_trial), not by a setting";
/** Whether a change switches the kept taskbar of a start with `--beside` on, judged on the result as the core does (`takes_place`). Off is always the person's. */
export const takesPlace = (before: Settings, after: Settings): boolean => !before.general.inPlace && after.general.inPlace;
/** The sentence for a change of what starts at sign-in by way of a batch: one setting at a time, after Windows has been asked. */
export const SIGN_IN_REFUSED = 'general.startAtLogin changes through set_setting';
/** The code for a change to the pictures of a folder while none has been chosen (`settings_file::NO_FOLDER`). */
export const NO_FOLDER = 'wallpaper:no-folder';

/** Refuses a change from `before` to `after` that switches to the pictures of a folder where none was chosen (`settings_file::without_folder`). */
export function withoutFolder(before: Settings, after: Settings, hasFolder: () => boolean): void {
  if (before.wallpaper.source !== 'folder' && after.wallpaper.source === 'folder' && !hasFolder()) throw new Error(NO_FOLDER);
}

/**
 * What a batch of changes comes to, or why the first change that cannot be made is refused (`trial_of` in `commands.rs`): each is judged as
 * a single change is, with its sentence, on what the ones before it have made. The dock's pins and what starts at sign-in are refused, all or
 * nothing. `settings` is not changed.
 */
export function judgeBatch(settings: Settings, changes: unknown): Settings {
  if (!Array.isArray(changes) || changes.length === 0 || changes.length > MOST_CHANGES) {
    throw new Error(`a change names 1 to ${MOST_CHANGES} settings, not ${Array.isArray(changes) ? changes.length : 0}`);
  }
  const trial = structuredClone(settings);
  for (const change of changes as unknown[]) {
    if (!isObject(change) || typeof change.path !== 'string' || !('value' in change)) throw new Error('every change needs a path and a value');
    const held = structuredClone(trial);
    applySetting(trial, change.path, change.value);
    if (pinsDiffer(held, trial)) throw new Error(PINS_REFUSED);
    if (held.general.startAtLogin !== trial.general.startAtLogin) throw new Error(SIGN_IN_REFUSED);
    if (takesPlace(held, trial)) throw new Error(IN_PLACE_REFUSED);
  }
  return trial;
}

// Reset and taking it back ---------------------------------------------------------------------------------------------------

/**
 * Puts the settings in `names` at their usual values (`journal::reset`): all or nothing, a name that the table does not have or that a reset
 * leaves alone refuses the whole. Answers the new settings and what each setting that really changed was and became, in the order of `names`.
 */
export function resetSettings(settings: Settings, names: unknown): { settings: Settings; steps: Journal['steps'] } {
  if (!Array.isArray(names) || names.length === 0 || names.length > MOST_RESETS || !names.every((name) => typeof name === 'string')) {
    throw new Error(`a reset names 1 to ${MOST_RESETS} settings, not ${Array.isArray(names) ? names.length : 0}`);
  }
  for (const name of names as string[]) {
    const entry = entryOf(name);
    if (!entry) throw new Error(`no setting named ${name}`);
    if (entry.reset === false) throw new Error(`${name} is not put back by a reset`);
  }
  const trial = structuredClone(settings);
  const steps: Journal['steps'] = [];
  for (const name of new Set(names as string[])) {
    const was = valueOf(trial, name);
    const usually = entryOf(name)!.default;
    if (same(was, usually)) continue;
    applySetting(trial, name, usually);
    steps.push({ name, was: structuredClone(was), became: structuredClone(valueOf(trial, name) ?? null) });
  }
  return { settings: trial, steps };
}

/** The word that a page says in `change_settings`'s `undo` (`journal::What::of_word`): a style, and nothing else; no page asks for a reset or a file. */
export function whatOfWord(word: unknown): JournalWhat | null {
  if (word === undefined || word === null) return null;
  if (word === 'style') return 'style';
  throw new Error('undo is style, or it is not said');
}

/**
 * Keeps in the journal what a change of `names` made of the settings, so that it can be taken back (`journal::record`): `before` is the settings as
 * they were and `after` as the change made them. A name that the table does not have, or that a reset leaves alone, is not kept; a change that made
 * nothing different leaves `held` as it was. Styles tried one after the other keep the first earlier value of each setting, so that taking them
 * back goes to before the first; anything else takes the place of the journal that was. Answers the journal that is held afterwards.
 */
export function record(before: Settings, after: Settings, what: JournalWhat, names: string[], held: Journal | null): Journal | null {
  const made: Journal['steps'] = [...new Set(names)]
    .filter((name) => entryOf(name) !== undefined && entryOf(name)!.reset !== false)
    .flatMap((name) => {
      const [was, became] = [valueOf(before, name), valueOf(after, name)];
      return was === undefined || became === undefined ? [] : [{ name, was: structuredClone(was), became: structuredClone(became) }];
    });
  if (made.every((step) => same(step.was, step.became))) return held;
  const steps = what === 'style' && held?.what === 'style' ? structuredClone(held.steps) : [];
  for (const step of made) {
    const there = steps.find((one) => one.name === step.name);
    if (there) there.became = step.became;
    else steps.push(step);
  }
  // A setting that is back at what it was before the first style has nothing to be taken back.
  const left = steps.filter((step) => !same(step.was, step.became));
  return left.length > 0 ? { what, steps: left } : null;
}

/** Puts back what a reset changed, for each setting that still has the value the reset gave it (`journal::undo`); one changed since stays. */
export function undoSettings(settings: Settings, journal: Journal): Settings {
  const next = structuredClone(settings);
  for (const step of journal.steps) {
    if (!same(valueOf(next, step.name), step.became)) continue;
    try {
      applySetting(next, step.name, step.was);
    } catch {
      // A value that the settings refuse now is left out: the rest still goes back.
    }
  }
  return next;
}

// A settings file -----------------------------------------------------------------------------------------------------------

/** What the file says about itself, the version that is written and read, and the most that it may be: as in `settings_file.rs`. */
const FILE_KIND = 'settings';
const FILE_VERSION = 1;
export const MOST_FILE_BYTES = 4 * 1024 * 1024;

/**
 * The text of a settings file for `settings`: every setting that may travel, nothing else (`settings_file::file_text`). What the table marks
 * `carry: false` stays out: the dock's apps, what starts at sign-in, the taskbar, the address of one's own engine, what Search has learned, and all of the
 * wallpaper (the picture on the desktop is this computer's: a file made on another one, or sent by a friend, must not change it). A group of which nothing
 * travels is not written as an empty one.
 */
export function fileText(settings: Settings): string {
  const tree = structuredClone(settings) as unknown as Record<string, unknown>;
  for (const entry of settingsTable.filter((line) => line.carry === false)) {
    const slot = settingSlot(tree, entry.name);
    if (slot) delete (slot.holder as Record<string, unknown>)[slot.key];
  }
  for (const [group, value] of Object.entries(tree)) if (isObject(value) && Object.keys(value).length === 0) delete tree[group];
  return JSON.stringify({ wowos: FILE_KIND, version: FILE_VERSION, settings: tree }, null, 2);
}

/**
 * The settings that a file holds, or why it is not read (`settings_file::parse`), as the code that the real core answers with: `file:too-large`,
 * `file:not-ours` (not JSON, not a settings file of ours, or with no settings in it) and `file:newer` (of a later version).
 */
export function parseFile(text: string): Record<string, unknown> {
  if (new TextEncoder().encode(text).length > MOST_FILE_BYTES) throw new Error('file:too-large');
  let file: unknown;
  try {
    file = JSON.parse(text);
  } catch {
    throw new Error('file:not-ours');
  }
  if (!isObject(file) || file.wowos !== FILE_KIND) throw new Error('file:not-ours');
  if (typeof file.version !== 'number' || !Number.isInteger(file.version) || file.version < 0) throw new Error('file:not-ours');
  if (file.version > FILE_VERSION) throw new Error('file:newer');
  if (!isObject(file.settings)) throw new Error('file:not-ours');
  return file.settings;
}

/** How many values there are in a tree that are not themselves a group. */
const leavesOf = (value: unknown): number => (isObject(value) ? Object.values(value).reduce<number>((sum, inner) => sum + leavesOf(inner), 0) : 1);

/**
 * Takes into the settings what `file` holds, name by name (`settings_file::take`): a name goes through the same refusals as one change, and one that
 * is refused leaves the rest alone. Only names of the table that travel are taken, in its order (none of the wallpaper's: a file does not change what
 * is on the desktop). Answers the settings after it, the names taken, and how many values of the file were not.
 */
export function takeFile(current: Settings, file: Record<string, unknown>): { settings: Settings; names: string[]; left: number } {
  const settings = structuredClone(current);
  const names: string[] = [];
  for (const entry of settingsTable.filter((line) => line.carry !== false)) {
    const slot = settingSlot(file, entry.name);
    const value = slot ? (slot.holder as Record<string, unknown>)[slot.key] : undefined;
    if (value === undefined || isObject(value)) continue;
    const next = structuredClone(settings);
    try {
      applySetting(next, entry.name, value);
      if (pinsDiffer(settings, next)) continue;
    } catch {
      continue;
    }
    Object.assign(settings, next);
    names.push(entry.name);
  }
  return { settings, names, left: Math.max(0, leavesOf(file) - names.length) };
}
