// What each part draws for a state, tried by drawing it with `svelte/server` (no screen, no `$effect`): its words and its value come from the
// place and the table, one radio of a group has the tab stop, a picture is hidden from screen readers. How a part moves, looks and is used by
// pointer and keyboard is seen in a browser; the text promises about styles are in `../settings.test.ts`.

import { createRawSnippet, type Component } from 'svelte';
import { render } from 'svelte/server';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState } from '../../../lib/mock/data';
import { session } from '../../../lib/settings/change.svelte';
import { findPlaces } from '../../../lib/settings/find';
import { asked } from '../../../lib/settings/magnify.svelte';
import type { Place } from '../../../lib/settings/place';
import { shell } from '../../../lib/state.svelte';
import type { AppInfo, ShellState } from '../../../lib/types';

// The Control Hub brings its places with its page. Two lists are all that Arrange needs one of, so they are stood in for here.
vi.mock('../../../lib/settings/places', async (original) => {
  const real = await original<typeof import('../../../lib/settings/places')>();
  const fake: Record<string, Place> = {
    'hub.modules': { page: 'hub', title: 'settings.dockSize', note: 'settings.minimizeOnClick.note' },
    'hub.switches': { page: 'hub', title: 'settings.dockSize' },
  };
  return { ...real, placeOf: (name: string) => fake[name] ?? real.placeOf(name) };
});

import Arrange from './Arrange.svelte';
import Cards from './Cards.svelte';
import Find from './Find.svelte';
import Found from './Found.svelte';
import Foot from './Foot.svelte';
import InPlace from './InPlace.svelte';
import OpenButton from './OpenButton.svelte';
import Row from './Row.svelte';
import Segments from './Segments.svelte';
import Select from './Select.svelte';
import Slide from './Slide.svelte';
import Swatches from './Swatches.svelte';
import TextField from './TextField.svelte';
import Toggle from './Toggle.svelte';
import { countChoices, valueFrom } from './at';

/** The page of a part drawn for a state, as text. */
function draw<P extends Record<string, unknown>>(part: Component<P>, props: P, s: ShellState = initialState()): string {
  shell.s = s;
  return render(part as unknown as Component<Record<string, unknown>>, { props }).body;
}

const text = (html: string) => html.replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ').trim();
/** The opening tags that have the given attribute (a pattern: `class="picture` also finds the class the stylesheet added), as their text. */
const tags = (html: string, attribute: string) => [...html.matchAll(new RegExp(`<[a-z]+[^>]*\\s${attribute}[^>]*>`, 'g'))].map((m) => m[0]);
const radios = (html: string) => tags(html, 'role="radio"');
const picture = createRawSnippet<[string]>((word) => ({ render: () => `<i data-drawn="${word()}"></i>` }));

let s: ShellState;
beforeEach(() => {
  s = initialState();
});
afterEach(() => {
  shell.s = null;
});

describe('Row', () => {
  const words = createRawSnippet(() => ({ render: () => '<b class="control"></b>' }));

  it('draws the title and the note of its place, carries its name, and holds the control', () => {
    const html = draw(Row, { at: 'dock.autoHide', children: words }, s);
    expect(html).toContain('data-at="dock.autoHide"');
    expect(text(html)).toContain('Hide the dock');
    expect(html).toMatch(/class="note[ "]/);
    expect(html).toContain('class="control"');
  });

  it('gives a note that follows the state of the window', () => {
    s.settings.dock.position = 'left';
    const left = text(draw(Row, { at: 'dock.autoHide', children: words }, s));
    s.settings.dock.position = 'bottom';
    const bottom = text(draw(Row, { at: 'dock.autoHide', children: words }, s));
    expect(left).not.toBe(bottom);
  });

  it('is dimmed while its place gives a reason, says the reason in place of the note, and switches its control off', () => {
    s.settings.dock.shelf = 'edge';
    const off = draw(Row, { at: 'dock.edgeGap', children: words }, s);
    expect(off).toMatch(/<fieldset[^>]*disabled/);
    expect(off).toMatch(/class="row[^"]* off[ "]/);
    expect(text(off)).toContain('The panel is on the edge of the screen, so there is no distance to set.');
    expect(text(off)).not.toContain('How far the dock floats');
    s.settings.dock.shelf = 'free';
    const on = draw(Row, { at: 'dock.edgeGap', children: words }, s);
    expect(on).not.toMatch(/<fieldset[^>]*disabled/);
    expect(text(on)).toContain('How far the dock floats from the edge of the screen.');
    expect(on).not.toMatch(/class="row[^"]* off[ "]/);
  });

  it('has no frame round its control when its place never gives a reason', () => {
    expect(draw(Row, { at: 'dock.autoHide', children: words }, s)).not.toContain('<fieldset');
  });

  it('draws a line that is no row of the index by its title, without a name', () => {
    const html = draw(Row, { title: 'settings.dockSize', children: words }, s);
    expect(html).not.toContain('data-at');
    expect(text(html)).toContain('Icon size');
  });

  it('draws what stands `instead` of the note where the note was, and the note when nothing does', () => {
    const asks = createRawSnippet(() => ({ render: () => '<i class="question">Keep?</i>' }));
    const instead = draw(Row, { at: 'dock.autoHide', instead: asks, children: words }, s);
    expect(instead).toContain('class="question"');
    expect(instead).not.toMatch(/class="note[ "]/);
    expect(instead).not.toContain('id="row-dock-autoHide-note"');
    expect(draw(Row, { at: 'dock.autoHide', children: words }, s)).not.toContain('class="question"');
  });

  it('draws nothing for a name that has no place and gives no title', () => {
    expect(draw(Row, { at: 'nothing.here', children: words }, s)).not.toContain('control');
  });

  it('puts the control below the words when it is wide', () => {
    expect(draw(Row, { at: 'dock.size', wide: true, children: words }, s)).toMatch(/class="[^"]*\bwide\b/);
    expect(draw(Row, { at: 'dock.size', children: words }, s)).not.toMatch(/class="[^"]*\bwide\b/);
  });
});

describe('Toggle', () => {
  it('shows what the setting holds, as a switch named by its row', () => {
    s.settings.dock.magnify = true;
    const on = draw(Toggle, { at: 'dock.magnify' }, s);
    expect(on).toMatch(/role="switch"[^>]*aria-checked="true"/);
    expect(on).toContain('aria-label="Magnification"');
    s.settings.dock.magnify = false;
    expect(draw(Toggle, { at: 'dock.magnify' }, s)).toMatch(/role="switch"[^>]*aria-checked="false"/);
  });

  it('shows what it is told when that is not what the setting holds', () => {
    s.settings.bar.clock24h = null;
    expect(draw(Toggle, { at: 'bar.clock24h', checked: true }, s)).toMatch(/aria-checked="true"/);
  });

  it('shows on while the setting holds the first of two words it stands for', () => {
    s.settings.bar.displays = 'all';
    expect(draw(Toggle, { at: 'bar.displays', on: 'all', off: 'main' }, s)).toMatch(/role="switch"[^>]*aria-checked="true"/);
    s.settings.bar.displays = 'main';
    expect(draw(Toggle, { at: 'bar.displays', on: 'all', off: 'main' }, s)).toMatch(/role="switch"[^>]*aria-checked="false"/);
  });

  it('is described by the note of its row, and by what a page adds', () => {
    const html = draw(Toggle, { at: 'dock.magnify', describedby: 'more' }, s);
    expect(html).toContain('aria-describedby="row-dock-magnify-note more"');
  });
});

describe('InPlace', () => {
  const info = (over: Partial<AppInfo> = {}): AppInfo => ({
    version: '1.0.0',
    safe: false,
    mode: 'beside',
    taskbar: 'shown',
    shortcut: 'on',
    overviewShortcut: 'on',
    appShortcut: 'on',
    winKey: true,
    undo: null,
    ...over,
  });
  const drawn = (i: AppInfo | null) => draw(InPlace, { info: i, status: 'taskbar-status' }, s);
  const switchOf = (html: string) => tags(html, 'role="switch"')[0]!;

  it('is off with its note while no trial runs and nothing is kept, named by its row and described by its note and the status line', () => {
    const html = drawn(info());
    expect(switchOf(html)).toContain('aria-checked="false"');
    expect(switchOf(html)).toContain('aria-label="Hide the Windows taskbar"');
    expect(switchOf(html)).toContain('aria-describedby="row-general-inPlace-note taskbar-status"');
    expect(text(html)).toContain('WowOS takes its place, and the Windows key opens Search. You try it for 20 seconds first.');
    expect(html).not.toContain('Put It Back');
  });

  it('is on from the click until the core has said what came of it, still with its note and with no question', () => {
    session.starting = true;
    try {
      const html = drawn(info());
      expect(switchOf(html)).toContain('aria-checked="true"');
      expect(text(html)).toContain('You try it for 20 seconds first.');
      expect(html).not.toContain('Put It Back');
    } finally {
      session.starting = false;
    }
  });

  it('is off before get_info has answered, and for a core that does not know of trials', () => {
    expect(switchOf(drawn(null))).toContain('aria-checked="false"');
    expect(switchOf(drawn(info({ trialLeft: undefined })))).toContain('aria-checked="false"');
  });

  it('asks, while the core says seconds are left: the switch is on, the question and both answers stand in the place of the note, and the seconds are said', () => {
    const html = drawn(info({ taskbar: 'hidden', trialLeft: 17 }));
    expect(switchOf(html)).toContain('aria-checked="true"');
    expect(text(html)).toContain('The taskbar is hidden. Keep it this way?');
    expect(text(html)).toContain('It comes back by itself in 17 seconds.');
    expect(text(html)).not.toContain('WowOS takes its place');
    const buttons = [...html.matchAll(/<button[^>]*>\s*(?:<!---->)?\s*([^<]*?)\s*<\/button>/g)].map((m) => m[1]);
    expect(buttons).toEqual(['Keep', 'Put It Back']);
    // Nothing points at the note that is not there, and the safe answer is described by the question that the status line says.
    expect(switchOf(html)).toContain('aria-describedby="taskbar-status"');
    expect(tags(html, 'aria-describedby="taskbar-status"').some((tag) => tag.startsWith('<button class="push'))).toBe(true);
    expect(html).not.toContain('row-general-inPlace-note');
  });

  it('says one second in the singular', () => {
    expect(text(drawn(info({ taskbar: 'hidden', trialLeft: 1 })))).toContain('It comes back by itself in 1 second.');
  });

  it('puts the safe answer second, which is the one that has the focus', () => {
    const html = drawn(info({ taskbar: 'hidden', trialLeft: 17 }));
    expect(html.indexOf('Keep')).toBeLessThan(html.indexOf('Put It Back'));
  });

  it('is on with its note, and asks nothing, once the taskbar is kept, even while the core still says seconds are left', () => {
    s.settings.general.inPlace = true;
    for (const trialLeft of [null, 12]) {
      const html = drawn(info({ taskbar: 'hidden', trialLeft }));
      expect(switchOf(html)).toContain('aria-checked="true"');
      expect(html).not.toContain('Put It Back');
      expect(text(html)).toContain('WowOS takes its place');
      expect(text(html)).not.toContain('20 seconds');
    }
  });
});

describe('Segments', () => {
  it('draws the words of the table with their names, the chosen one checked and the only tab stop', () => {
    s.settings.dock.position = 'bottom';
    const html = draw(Segments, { at: 'dock.position' }, s);
    const all = radios(html);
    expect(all).toHaveLength(3);
    expect(all.filter((tag) => tag.includes('aria-checked="true"'))).toHaveLength(1);
    expect(all.filter((tag) => tag.includes('tabindex="0"'))).toHaveLength(1);
    expect(all.find((tag) => tag.includes('tabindex="0"'))).toContain('aria-checked="true"');
    expect(text(html)).toMatch(/Bottom\s+Left\s+Right/);
    expect(html).toMatch(/role="radiogroup"[^>]*aria-label="Position/);
  });

  it('offers the words it is given, in the order given, and only those the table has', () => {
    const html = draw(Segments, { at: 'dock.position', words: ['right', 'left', 'top'] }, s);
    expect(text(html)).toMatch(/Right\s+Left/);
    expect(radios(html)).toHaveLength(2);
  });

  it('keeps a tab stop on the first when the setting holds a word it does not offer', () => {
    const html = draw(Segments, { at: 'dock.position', value: 'elsewhere' }, s);
    const all = radios(html);
    expect(all.filter((tag) => tag.includes('aria-checked="true"'))).toHaveLength(0);
    expect(all.map((tag) => tag.includes('tabindex="0"'))).toEqual([true, false, false]);
  });

  it('draws the options of a row that is no setting of the table, with the value it is given', () => {
    const options = [
      { value: 'a', text: 'Alpha' },
      { value: 'b', text: 'Beta' },
    ];
    const html = draw(Segments, { at: 'search.shortcut', options, value: 'b' }, s);
    expect(text(html)).toMatch(/Alpha\s+Beta/);
    expect(radios(html).map((tag) => tag.includes('aria-checked="true"'))).toEqual([false, true]);
  });
});

describe('Select', () => {
  /** The options of the list: their value, their name and whether each is the chosen one. */
  const optionsOf = (html: string) =>
    [...html.matchAll(/<option([^>]*)>([^<]*)<\/option>/g)].map((m) => ({
      value: /value="([^"]*)"/.exec(m[1]!)?.[1],
      name: m[2],
      chosen: m[1]!.includes('selected'),
    }));

  it('draws a list of the words of the table with their names, the setting\'s own chosen, and the name of its row for a screen reader', () => {
    s.settings.search.webEngine = 'duckduckgo';
    const html = draw(Select, { at: 'search.webEngine' }, s);
    expect(html).toMatch(/<select[^>]*aria-label="Search the web with"/);
    const options = optionsOf(html);
    expect(options.map((option) => option.value)).toEqual(['bing', 'google', 'duckduckgo', 'brave', 'ecosia', 'startpage', 'own']);
    expect(options.map((option) => option.name)).toEqual(['Bing', 'Google', 'DuckDuckGo', 'Brave', 'Ecosia', 'Startpage', 'Your own address']);
    expect(options.filter((option) => option.chosen).map((option) => option.value)).toEqual(['duckduckgo']);
  });

  it('is described by the note of its row', () => {
    expect(draw(Select, { at: 'search.webEngine' }, s)).toMatch(/<select[^>]*aria-describedby="row-search-webEngine-note"/);
  });

  it('offers the words it is given in the order given, and the options of a number as numbers written as text', () => {
    expect(optionsOf(draw(Select, { at: 'search.webEngine', words: ['own', 'bing', 'nobody'] }, s)).map((option) => option.value)).toEqual(['own', 'bing']);
    s.settings.appGrid.columns = 6;
    const options = optionsOf(draw(Select, { at: 'appGrid.columns', options: countChoices('appGrid.columns', 'settings.gridAutomatic') }, s));
    expect(options.map((option) => option.value)).toEqual(['0', '4', '5', '6', '7', '8', '9', '10']);
    expect(options[0]!.name).toBe('Automatic');
    expect(options.filter((option) => option.chosen).map((option) => option.value)).toEqual(['6']);
  });

  it('chooses Automatic for a setting that holds 0', () => {
    const options = optionsOf(draw(Select, { at: 'appGrid.rows', options: countChoices('appGrid.rows', 'settings.gridAutomatic') }, s));
    expect(options.filter((option) => option.chosen).map((option) => option.name)).toEqual(['Automatic']);
    expect(options.map((option) => option.value)).toEqual(['0', '2', '3', '4', '5', '6', '7']);
  });

  it('gives back a number for a setting that is a number and a word for one that is a word', () => {
    expect(valueFrom('appGrid.columns', '8')).toBe(8);
    expect(valueFrom('appGrid.columns', '0')).toBe(0);
    expect(valueFrom('dock.spacing', '1.5')).toBe(1.5);
    expect(valueFrom('search.webEngine', 'own')).toBe('own');
  });

  it('shows the value it is given and not the setting\'s, for a row that is no setting', () => {
    const options = [
      { value: 'a', text: 'Alpha' },
      { value: 'b', text: 'Beta' },
    ];
    expect(optionsOf(draw(Select, { at: 'search.shortcut', options, value: 'b' }, s)).map((option) => option.chosen)).toEqual([false, true]);
  });
});

describe('TextField', () => {
  it('draws a line of text with the name of its row, the longest length of the table, and what the setting holds', () => {
    s.settings.search.webAddress = 'https://example.org/s?q=%s';
    s.settings.search.webEngine = 'own';
    const html = draw(TextField, { at: 'search.webAddress', example: 'settings.webAddress.example' }, s);
    const field = tags(html, 'aria-label="Address of your search"')[0]!;
    expect(field).toContain('type="text"');
    expect(field).toContain('maxlength="500"');
    expect(field).toContain('value="https://example.org/s?q=%s"');
    expect(field).toContain('placeholder="https://example.com/search?q=%s"');
    expect(field).toContain('spellcheck="false"');
    expect(field).toContain('aria-describedby="row-search-webAddress-note"');
  });

  it('is empty while the setting is, and is not marked as wrong', () => {
    const field = tags(draw(TextField, { at: 'search.webAddress' }, s), 'aria-label="Address of your search"')[0]!;
    expect(field).toContain('value=""');
    expect(field).not.toContain('aria-invalid="true"');
  });
});

describe('Slide', () => {
  it('goes by the step of the table when it has one, and by a tenth or a whole number when it has none', () => {
    expect(draw(Slide, { at: 'dock.spacing' }, s)).toContain('step="0.25"');
    expect(draw(Slide, { at: 'dock.magnifyReach' }, s)).toContain('step="0.1"');
    expect(draw(Slide, { at: 'dock.magnifyScale' }, s)).toContain('step="0.1"');
    expect(draw(Slide, { at: 'bar.spacing' }, s)).toContain('step="1"');
    expect(draw(Slide, { at: 'dock.spacing', step: 0.5 }, s)).toContain('step="0.5"');
  });

  it('draws a slider with the range of the table', () => {
    const html = draw(Slide, { at: 'dock.size' }, s);
    expect(html).toMatch(/type="range"/);
    expect(html).toMatch(/min="(\d+)"/);
  });

  it('offers less than the table when the page says so', () => {
    const html = draw(Slide, { at: 'dock.magnifyScale', min: 1.1 }, s);
    expect(html).toContain('min="1.1"');
  });
});

describe('OpenButton', () => {
  it('names its button by what it says and by its row', () => {
    const html = draw(OpenButton, { at: 'general.windowsSettings', text: 'settings.open', run: () => undefined }, s);
    expect(html).toContain('aria-labelledby="row-general-windowsSettings-do row-general-windowsSettings"');
    expect(html).toContain('id="row-general-windowsSettings-do"');
  });

  it('is named by its own words alone when they say it all', () => {
    const html = draw(OpenButton, { at: 'general.quit', text: 'settings.quit', run: () => undefined, byItself: true }, s);
    expect(html).not.toContain('aria-labelledby');
  });

  it('can be turned off', () => {
    expect(draw(OpenButton, { at: 'general.quit', text: 'settings.quit', run: () => undefined, disabled: true }, s)).toMatch(/<button[^>]*disabled/);
  });
});

describe('Cards', () => {
  it('draws a card for each word of the table, with a picture hidden from screen readers and the name below', () => {
    s.settings.dock.position = 'right';
    const html = draw(Cards, { at: 'dock.position', picture }, s);
    expect(radios(html)).toHaveLength(3);
    for (const word of ['bottom', 'left', 'right']) expect(html).toContain(`data-drawn="${word}"`);
    expect(tags(html, 'class="picture[ "]')).toHaveLength(3);
    for (const tag of tags(html, 'class="picture[ "]')) expect(tag).toContain('aria-hidden="true"');
    expect(text(html)).toMatch(/Bottom\s+Left\s+Right/);
  });

  it('marks the chosen card with its tick, and gives it the one tab stop', () => {
    s.settings.dock.position = 'left';
    const html = draw(Cards, { at: 'dock.position', picture }, s);
    expect(html.match(/class="tick[ "]/g)).toHaveLength(1);
    expect(radios(html).map((tag) => tag.includes('aria-checked="true"'))).toEqual([false, true, false]);
    expect(radios(html).map((tag) => tag.includes('tabindex="0"'))).toEqual([false, true, false]);
  });

  it('lets none be chosen: a choice that stands for several settings, none of which matches, has a tab stop on its first card', () => {
    const choices = [
      { value: 'one', text: 'One' },
      { value: 'two', text: 'Two' },
    ];
    const html = draw(Cards, { title: 'settings.dockSize', choices, on: null, onpick: () => undefined, picture }, s);
    expect(html).not.toMatch(/class="tick[ "]/);
    expect(radios(html).map((tag) => tag.includes('aria-checked="true"'))).toEqual([false, false]);
    expect(radios(html).map((tag) => tag.includes('tabindex="0"'))).toEqual([true, false]);
    expect(html).toMatch(/role="radiogroup"[^>]*aria-label="Icon size/);
  });

  it('shows the choice it is told is on, for the same kind of group', () => {
    const choices = [
      { value: 'one', text: 'One' },
      { value: 'two', text: 'Two' },
    ];
    const html = draw(Cards, { title: 'settings.dockSize', choices, on: 'two', onpick: () => undefined, picture }, s);
    expect(radios(html).map((tag) => tag.includes('aria-checked="true"'))).toEqual([false, true]);
  });

  it('stands so many beside each other, in the shape it is told, and says neither when it is told nothing', () => {
    const told = tags(draw(Cards, { at: 'dock.position', picture, across: 2, shape: '16 / 10' }, s), 'role="radiogroup"')[0]!;
    expect(told).toMatch(/class="cards counted[ "]/);
    expect(told).toMatch(/--across:\s*2/);
    expect(told).toMatch(/--shape:\s*16 \/ 10/);
    const usual = tags(draw(Cards, { at: 'dock.position', picture }, s), 'role="radiogroup"')[0]!;
    expect(usual).not.toMatch(/counted|--across|--shape/);
  });

  it('gives a card the whole name that the page says, and leaves the words below it to be the name otherwise', () => {
    const html = draw(Cards, { at: 'dock.position', picture, say: (word: string) => `The dock at the ${word}` }, s);
    expect(radios(html)[1]).toContain('aria-label="The dock at the left"');
    expect(radios(draw(Cards, { at: 'dock.position', picture }, s))[1]).not.toContain('aria-label');
  });

  it('is a row by its name also when the page says which card is on, or that none is', () => {
    s.settings.dock.position = 'left';
    const checked = (on: string | null) => radios(draw(Cards, { at: 'dock.position', picture, on, onpick: () => undefined }, s)).map((tag) => tag.includes('aria-checked="true"'));
    expect(checked(null)).toEqual([false, false, false]);
    expect(checked('right')).toEqual([false, false, true]);
    expect(draw(Cards, { at: 'dock.position', picture, on: null }, s)).toContain('data-at="dock.position"');
  });
});

describe('Swatches', () => {
  const sample = createRawSnippet<[string]>((word) => ({ render: () => `<u data-sample="${word()}"></u>` }));

  it('draws a round sample for each word, in its colour from the colours it is given, and the name below', () => {
    s.settings.dock.position = 'left';
    const html = draw(Swatches, { at: 'dock.position', colours: { left: '#ff0000', bottom: '#00ff00', right: '#0000ff' } }, s);
    expect(radios(html)).toHaveLength(3);
    expect(html).toMatch(/background-color:\s*(#ff0000|rgb\(255, 0, 0\))/);
    expect(text(html)).toMatch(/Bottom\s+Left\s+Right/);
    expect(html.match(/class="tick[ "]/g)).toHaveLength(1);
  });

  it('draws a plain disc for a word with no colour, with the sample the page gives for it', () => {
    const html = draw(Swatches, { at: 'dock.position', colours: { left: '#ff0000' }, sample }, s);
    expect(html.match(/class="disc plain[ "]/g)).toHaveLength(2);
    expect(html).toContain('data-sample="bottom"');
    expect(html).not.toContain('data-sample="left"');
  });

  it('reads the colours of the table for a setting that has them', () => {
    // No setting of the table that has a place offers colours yet, so the entry is read as the page that has one will read it.
    const choices = [{ value: 'x', text: 'X' }];
    const html = draw(Swatches, { title: 'settings.dockSize', choices, on: null, onpick: () => undefined, colours: { x: '#123456' } }, s);
    expect(html).toMatch(/#123456|rgb\(18, 52, 86\)/);
  });

  it('is a radio group like the cards: one tab stop, the picture hidden, the name read', () => {
    s.settings.dock.position = 'right';
    const html = draw(Swatches, { at: 'dock.position' }, s);
    expect(radios(html).map((tag) => tag.includes('tabindex="0"'))).toEqual([false, false, true]);
    for (const tag of tags(html, 'class="disc')) expect(tag).toContain('aria-hidden="true"');
  });

  it('shows the word it is told is on, where the setting holds one that is not offered now', () => {
    s.settings.dock.position = 'right';
    const html = draw(Swatches, { at: 'dock.position', words: ['bottom', 'left'], on: 'bottom' }, s);
    expect(radios(html).map((tag) => tag.includes('aria-checked="true"'))).toEqual([true, false]);
  });
});

describe('Arrange', () => {
  it('draws the shown words first in the order of the setting, then the others in the usual order, each with a switch', () => {
    s.settings.hub.modules = ['battery', 'connections'];
    const html = draw(Arrange, { at: 'hub.modules' }, s);
    const order = [...html.matchAll(/data-word="([^"]+)"/g)].map((m) => m[1]);
    expect(order).toEqual(['battery', 'connections', 'switches', 'display', 'sound', 'playing', 'readings']);
    const switches = tags(html, 'role="switch"').map((tag) => tag.includes('aria-checked="true"'));
    expect(switches).toEqual([true, true, false, false, false, false, false]);
  });

  it('has a grip that is a button for each line, which is off for a line that is not shown', () => {
    s.settings.hub.modules = ['battery', 'connections'];
    const html = draw(Arrange, { at: 'hub.modules' }, s);
    const grips = tags(html, 'data-grip');
    expect(grips).toHaveLength(7);
    expect(grips.map((tag) => tag.includes('disabled'))).toEqual([false, false, true, true, true, true, true]);
    for (const tag of grips) expect(tag).toMatch(/aria-label="Move /);
  });

  it('keeps a status line and the hint on the page', () => {
    const html = draw(Arrange, { at: 'hub.modules' }, s);
    expect(html).toContain('role="status"');
    expect(html).toContain('Use the up and down arrow keys to move it.');
  });

  it('draws a list with no word shown, and one that holds a word the table does not know', () => {
    s.settings.hub.modules = [];
    expect(tags(draw(Arrange, { at: 'hub.modules' }, s), 'role="switch"').every((tag) => tag.includes('aria-checked="false"'))).toBe(true);
    // A file from another version can hold a word that is not one of ours, and a word twice.
    s.settings.hub.modules = ['sound', 'sound', 'nothing'] as unknown as typeof s.settings.hub.modules;
    const order = [...draw(Arrange, { at: 'hub.modules' }, s).matchAll(/data-word="([^"]+)"/g)].map((m) => m[1]);
    expect(order[0]).toBe('sound');
    expect(order).toHaveLength(7);
  });

  it('offers the words it is given', () => {
    s.settings.hub.switches = ['awake'];
    const html = draw(Arrange, { at: 'hub.switches', words: ['dark', 'awake', 'lock'] }, s);
    expect([...html.matchAll(/data-word="([^"]+)"/g)].map((m) => m[1])).toEqual(['awake', 'dark', 'lock']);
  });

  it('draws the symbols it is given, and says what is to be said of a word with its grip and its switch', () => {
    const details = (word: string) => (word === 'dark' ? 'settings.open' : null);
    const html = draw(Arrange, { at: 'hub.switches', words: ['dark', 'awake'], glyphs: { dark: 'sun' }, details }, s);
    expect(html.match(/class="glyph[ "]/g)).toHaveLength(1);
    expect(html.match(/id="row-hub-switches-dark"/g)).toHaveLength(1);
    expect(tags(html, 'data-grip="dark"')[0]).toContain('aria-describedby="row-hub-switches-dark row-hub-switches-hint"');
    expect(tags(html, 'data-grip="awake"')[0]).toContain('aria-describedby="row-hub-switches-hint"');
    expect(tags(html, 'role="switch"').filter((tag) => tag.includes('aria-describedby="row-hub-switches-dark"'))).toHaveLength(1);
  });
});

describe('Find', () => {
  const drawn = (props: { value?: string; listed?: boolean; active?: string }) => draw(Find, { onkeydown: () => undefined, listed: false, ...props } as never, s);

  it('is a search with a name, and a combobox that says nothing is listed until something is', () => {
    const html = drawn({});
    expect(html).toContain('role="search" aria-label="Find a setting"');
    const input = tags(html, 'role="combobox"')[0]!;
    expect(input).toContain('aria-label="Find a setting"');
    expect(input).toContain('placeholder="Find a setting"');
    expect(input).toContain('aria-expanded="false"');
    expect(input).not.toContain('aria-controls');
    expect(input).not.toContain('aria-activedescendant');
  });

  it('names the list it controls and the line the arrow keys have chosen once there is a list', () => {
    const input = tags(drawn({ value: 'dock', listed: true, active: 'found-2' }), 'role="combobox"')[0]!;
    expect(input).toContain('aria-expanded="true"');
    expect(input).toContain('aria-controls="found"');
    expect(input).toContain('aria-activedescendant="found-2"');
  });

  it('has a button that empties the field only while there is something in it, and is no tab stop', () => {
    expect(drawn({})).not.toContain('class="clear');
    const clear = tags(drawn({ value: 'dock' }), 'aria-label="Clear"')[0]!;
    expect(clear).toContain('tabindex="-1"');
  });

  it('keeps what was typed', () => {
    expect(tags(drawn({ value: 'dock size' }), 'role="combobox"')[0]).toContain('value="dock size"');
  });
});

describe('Found', () => {
  const info: AppInfo = { version: '1.0.0', safe: false, mode: 'full', taskbar: 'hidden', shortcut: 'on', overviewShortcut: 'on', appShortcut: 'on', winKey: true, undo: null };
  const results = (text: string) => findPlaces(text, s, info);
  const drawn = (text: string, chosen = 0) => draw(Found, { found: results(text), chosen, onpoint: () => undefined, onopen: () => undefined }, s);

  it('draws a line for each row found, best first, each with its title and its page, in a list with a name', () => {
    const found = results('clock');
    expect(found.length).toBeGreaterThanOrEqual(3);
    const html = drawn('clock');
    expect(html).toContain('id="found" role="listbox" aria-label="Results"');
    const options = tags(html, 'role="option"');
    expect(options).toHaveLength(found.length);
    options.forEach((tag, i) => expect(tag).toContain(`id="found-${i}"`));
    const where = [...html.matchAll(/class="where[ "][^>]*>([^<]*)</g)].map((m) => m[1]);
    expect(new Set(where)).toEqual(new Set(['Menu Bar']));
    expect(text(html)).toContain('Show seconds');
  });

  it('marks the line that is chosen, and only that one, and names each line by its title and its page for a screen reader', () => {
    const html = drawn('clock', 1);
    const options = tags(html, 'role="option"');
    expect(options.map((tag) => tag.includes('aria-selected="true"'))).toEqual(options.map((_, i) => i === 1));
    for (const tag of options) expect(tag).toMatch(/aria-label="[^"]+, Menu Bar"/);
  });

  it('has no tab stop in its lines, and does not read their words twice', () => {
    const html = drawn('clock');
    for (const tag of tags(html, 'role="option"')) expect(tag).toContain('tabindex="-1"');
    expect(html).toMatch(/class="words[ "][^>]*aria-hidden="true"/);
    expect(html).toMatch(/class="badge[ "][^>]*aria-hidden="true"/);
  });

  it('says in one line that nothing was found, and what to try, instead of an empty list', () => {
    const html = drawn('qwzxv plmk');
    expect(html).not.toContain('role="listbox"');
    expect(text(html)).toBe('Nothing matches that. Try fewer words, or other ones, such as “dock size” or “clock”.');
  });
});

describe('Foot', () => {
  const info = (over: Partial<AppInfo> = {}): AppInfo => ({
    version: '1.0.0',
    safe: false,
    mode: 'full',
    taskbar: 'hidden',
    shortcut: 'on',
    overviewShortcut: 'on',
    appShortcut: 'on',
    winKey: true,
    undo: null,
    ...over,
  });
  const drawn = (page: string, state: ShellState = s, i: AppInfo | null = info()) => draw(Foot, { page, s: state, info: i } as never, state);
  const resetButton = (html: string) => tags(html, 'class="push reset')[0];

  it('has a Reset button that is off while everything on the page is as it comes', () => {
    const button = resetButton(drawn('dock'))!;
    expect(button).toBeDefined();
    expect(button).toContain('disabled');
    expect(text(drawn('dock'))).toBe('Reset This Page');
  });

  it('has it on as soon as one setting of the page is something else, and not for what is on another page', () => {
    s.settings.dock.size = 60;
    expect(resetButton(drawn('dock'))).not.toContain('disabled');
    expect(resetButton(drawn('bar'))).toContain('disabled');
  });

  it('has it on for the Dock page while Custom magnification is asked for, though every value is as it comes, and for no other page', () => {
    asked.custom = true;
    try {
      expect(resetButton(drawn('dock'))).not.toContain('disabled');
      expect(resetButton(drawn('bar'))).toContain('disabled');
    } finally {
      asked.custom = false;
    }
  });

  it('has no Reset for a page that has no setting to put back, and no foot at all while there is nothing to take back', () => {
    for (const page of ['general', 'about']) {
      const html = drawn(page);
      expect(resetButton(html)).toBeUndefined();
      expect(html).not.toMatch(/class="foot shown/);
    }
  });

  it('keeps the line for Undo on the page, empty, so that what is put into it is said', () => {
    expect(drawn('dock')).toMatch(/<p class="undo[^"]*" role="status">(<!--[^>]*-->)*<\/p>/);
    expect(drawn('about')).toContain('role="status"');
  });

  it('says what was reset, with an Undo, while the core has something to take back, on every page', () => {
    const undo = { what: 'reset' as const, names: ['dock.size', 'dock.magnify'] };
    for (const page of ['dock', 'bar', 'general', 'about']) {
      const html = drawn(page, s, info({ undo }));
      expect(text(html)).toContain('Dock was reset. Undo');
      expect(html).toContain('class="foot shown');
    }
  });

  it('says it in general when the reset was of settings from more than one page, or of none that it knows', () => {
    expect(text(drawn('dock', s, info({ undo: { what: 'reset', names: ['dock.size', 'bar.height'] } })))).toContain('Settings were reset. Undo');
  });

  it('has no line for Undo before get_info has answered', () => {
    expect(text(drawn('dock', s, null))).toBe('Reset This Page');
  });

  it('says beside the button of the wallpaper that the wallpaper from before comes back, while WowOS draws one, and describes the button by it', () => {
    s.settings.wallpaper.source = 'drawn';
    const html = drawn('wallpaper');
    expect(resetButton(html)).toContain('aria-describedby="reset-note"');
    expect(html).toContain('id="reset-note"');
    expect(text(html)).toContain('Also puts back the wallpaper you had before, unless you have chosen another one since.');
  });

  it('says nothing of the wallpaper while WowOS leaves it alone, or on another page', () => {
    expect(drawn('wallpaper')).not.toContain('reset-note');
    s.settings.wallpaper.source = 'drawn';
    expect(drawn('dock')).not.toContain('reset-note');
  });
});
