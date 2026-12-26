// What the welcome is made of, kept apart from the page (`surfaces/settings/Welcome.svelte`) so that it can be tried without a screen: how many
// steps there are, the step that an address asks for, when a press comes too soon, and the five lines of the third step with the keys that are really
// the person's now.

import { chordText } from '../chord';
import type { StringKey } from '../strings';
import type { AppInfo, ShellState, ShortcutState } from '../types';
import type { GlyphName } from '../ui/Glyph.svelte';
import type { PageProps } from './pages';

/**
 * The word that asks for the welcome where a page or a row is asked for (`?section=welcome`, `settings://section`,
 * `run_action settings:welcome`).
 */
export const WELCOME = 'welcome';

/** What the window gives the welcome: what it gives a page, and what to do when the person is done with it (Skip, Done, Escape). */
export interface WelcomeProps extends PageProps {
  onleave: () => void;
}

/** The steps, in order: what WowOS is, the look, where things are, and what to switch on. */
export const STEPS = [1, 2, 3, 4] as const;
export type Step = (typeof STEPS)[number];
export const LAST: Step = 4;

/** The heading of each step, which also says where the person is for a screen reader ("Step 2 of 4: Choose a look"). */
export const TITLES: Readonly<Record<Step, StringKey>> = {
  1: 'welcome.title.1',
  2: 'welcome.title.2',
  3: 'welcome.title.3',
  4: 'welcome.title.4',
};

/**
 * The step that the address of the page asks for (`&step=3`, which the stand-in in a browser takes; a window of the program never has one): the
 * first for anything else.
 */
export function stepFrom(search: string): Step {
  const asked = Number(new URLSearchParams(search).get('step'));
  return STEPS.find((step) => step === asked) ?? 1;
}

/** The step after this one, and the one before it: neither goes past the ends. */
export const after = (step: Step): Step => (step < LAST ? ((step + 1) as Step) : step);
export const before = (step: Step): Step => (step > 1 ? ((step - 1) as Step) : step);

/**
 * How long a step that has only just come takes no press of Back, Continue and Done, in milliseconds. Continue and Done stand at the same place, and
 * many people press everything twice: the second press would skip a step that nobody has seen, or end the welcome as its last step comes. It is as
 * long as a double click takes with most people, and too short for somebody who reads the heading to notice.
 */
export const STANDS = 400;

/**
 * Whether a press counts for nothing: the step came less than `STANDS` ago, or it is the second click of a double click, which may take a little
 * longer than that (half a second, as Windows comes). `clicks` is the event's `detail`: which click in a row it is, as the browser counts them. It is
 * 0 for a key that presses the button.
 */
export const tooSoon = (came: number, now: number, clicks = 0): boolean => now - came < STANDS || clicks > 1;

/** The keys of a shortcut, one name for each key to be drawn as a key: `Win+Ctrl+Up` is Win, Ctrl and an arrow. */
export function keysOf(chord: string): string[] {
  return chordText(chord)
    .split('+')
    .map((key) => key.trim())
    .filter((key) => key !== '');
}

/**
 * The keys of a shortcut that is the person's now. The core says `on` while it holds the shortcut; `taken` (Windows has given it to another program),
 * `invalid`, `off`, and a shortcut of none, say nothing: a key that does not open it is not shown, and neither is one that has not been heard of yet.
 */
function ownKeys(chord: string, state: ShortcutState | undefined): string[] {
  return state === 'on' ? keysOf(chord) : [];
}

/** One of the five lines of the third step. */
export interface Way {
  id: 'search' | 'grid' | 'preview' | 'windows' | 'hub';
  glyph: GlyphName;
  name: StringKey;
  /** What it is for, in one short sentence. */
  what: StringKey;
  /** The keys that open it, one name for each key. Empty when it has none, and when the key is not the person's (see `ownKeys`). */
  keys: string[];
  /** Where to click, which is said while there is no key to show. Null for Quick Preview, which is only a key, and for what the person has taken out. */
  where: StringKey | null;
}

/** The five lines, with the keys as the settings and the core have them now, and the places as the bar and the dock have them. */
export function waysOf(s: ShellState, info: AppInfo | null): Way[] {
  const { bar, dock } = s.settings;
  const search = ownKeys(s.settings.search.shortcut, info?.shortcut);
  return [
    {
      id: 'search',
      glyph: 'search',
      name: 'settings.search',
      what: 'welcome.search.what',
      // The Windows key by itself opens it too while the taskbar is away: said where the shortcut is another program's.
      keys: search.length === 0 && info?.winKey ? ['Win'] : search,
      where: bar.items.includes('search') ? 'welcome.inBar' : null,
    },
    {
      id: 'grid',
      glyph: 'grid',
      name: 'grid.title',
      what: 'welcome.grid.what',
      keys: [],
      where: dock.items.grid === 'off' ? 'welcome.inMenu' : 'welcome.inDock',
    },
    {
      id: 'preview',
      glyph: 'eye',
      name: 'welcome.preview',
      what: s.settings.general.quickPreview ? 'welcome.preview.what' : 'welcome.preview.off',
      keys: s.settings.general.quickPreview ? ['Space'] : [],
      where: null,
    },
    {
      id: 'windows',
      glyph: 'windows',
      name: 'overview.title',
      what: 'welcome.windows.what',
      keys: ownKeys(s.settings.overview.shortcut, info?.overviewShortcut),
      where: 'welcome.inMenu',
    },
    {
      id: 'hub',
      glyph: 'hub',
      name: 'status.hub',
      what: 'welcome.hub.what',
      keys: [],
      where: bar.items.includes('hub') ? 'welcome.inBar' : null,
    },
  ];
}
