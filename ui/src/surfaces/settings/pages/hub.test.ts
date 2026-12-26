// The page Control Hub, drawn with `svelte/server` (no screen, no `$effect`): the four cards and what they stand for, the two lists and what they say about
// this computer, the list that is off while its part is, and the button that opens the real hub. What the cards look like, and what a drag and a click do,
// is seen in a browser; the drawings themselves are held by `lib/hub-picture.test.ts`.

import { render } from 'svelte/server';
import { afterEach, describe, expect, it } from 'vitest';
import { LOOKS } from '../../../lib/hub';
import { PICTURE } from '../../../lib/hub-picture';
import { initialState } from '../../../lib/mock/data';
import { findPlaces } from '../../../lib/settings/find';
import { wayTo } from '../../../lib/settings/go';
import { PAGES, pageFile } from '../../../lib/settings/pages';
import { placeOf, placesOn } from '../../../lib/settings/places';
import { component, svelteFilesBelow } from '../../../lib/settings/source';
import { shell } from '../../../lib/state.svelte';
import { t } from '../../../lib/strings';
import type { HubLook, ShellState } from '../../../lib/types';
import Hub from './Hub.svelte';

afterEach(() => {
  shell.s = null;
});

function page(change: (s: ShellState) => void = () => {}): string {
  const s = initialState();
  change(s);
  shell.s = s;
  return render(Hub, { props: { s, info: null } }).body;
}

const page_ = component('surfaces/settings/pages/Hub.svelte');
const LOOKS_IN_ORDER: HubLook[] = ['tiles', 'list', 'board', 'rings'];

/** The text of a piece of markup, without its tags. */
const plain = (html: string) => html.replace(/<!--[\s\S]*?-->/g, '').replace(/<[^>]*>/g, '').replace(/\s+/g, ' ').trim();

/** The cards: their names, whether each is the chosen one, and the picture in each. */
function cards(html: string): { label: string; checked: boolean; picture: string }[] {
  // The row of the four looks only: the page has other rows of radio buttons below it (where the calendar opens).
  const row = html.slice(html.indexOf('data-at="hub.look"'), html.indexOf('data-at="hub.modules"'));
  return [...row.matchAll(/<button[^>]*role="radio"([^>]*)>([\s\S]*?)<\/button>/g)].map((m) => ({
    label: /aria-label="([^"]*)"/.exec(m[1]!)?.[1] ?? '',
    checked: /aria-checked="true"/.test(m[1]!),
    picture: /<svg[^>]*viewBox="0 0 100 70"[\s\S]*?<\/svg>/.exec(m[2]!)?.[0] ?? '',
  }));
}

/** The lines of one of the two lists: the name of each and what it says under it, in the order they stand. */
function lines(html: string, at: string): { word: string; text: string; on: boolean }[] {
  const row = new RegExp(`data-at="${at}"[\\s\\S]*?<p class="status`).exec(html)?.[0] ?? '';
  return [...row.matchAll(/<li[^>]*data-word="([^"]+)"[^>]*data-on="(true|false)"[^>]*>([\s\S]*?)<\/li>/g)].map((m) => ({ word: m[1]!, on: m[2] === 'true', text: plain(m[3]!) }));
}

describe('the page', () => {
  it('has the five rows, in the order of the page', () => {
    // The foot of a page (Reset This Page) has its own place, `hub.reset`, which the window makes for every page; it is not a row of this page.
    const rows = ['hub.look', 'hub.modules', 'hub.switches', 'hub.today', 'hub.open'];
    expect(placesOn('hub').filter((name) => !name.endsWith('.reset'))).toEqual(rows);
    const body = page();
    const at = rows.map((name) => body.indexOf(`data-at="${name}"`));
    expect(at.every((place) => place > 0)).toBe(true);
    expect(at).toEqual([...at].sort((a, b) => a - b));
  });

  it('is found by the words a person would use', () => {
    const s = initialState();
    for (const [words, name] of [
      ['control center', 'hub.look'],
      ['quick settings', 'hub.look'],
      ['tiles', 'hub.look'],
      ['sliders', 'hub.modules'],
      ['processor', 'hub.modules'],
      ['cpu', 'hub.modules'],
      ['ram', 'hub.modules'],
      ['brightness', 'hub.modules'],
      ['volume', 'hub.modules'],
      ['night light', 'hub.switches'],
      ['do not disturb', 'hub.switches'],
    ] as const) {
      const found = findPlaces(words, s, null).map((one) => one.name);
      expect(found, words).toContain(name);
      expect(found.filter((one) => placeOf(one)?.page === 'hub').length, words).toBeGreaterThan(0);
    }
  });
});

describe('the way into the page', () => {
  // The tabs of the window: a page that is written and has a place (`Settings.svelte`).
  const written = svelteFilesBelow('surfaces/settings/pages');
  const tabs = PAGES.filter((one) => written.includes(`surfaces/settings/pages/${pageFile(one.id)}`) && placesOn(one.id).length > 0).map((one) => one.id);

  it('is a tab, which the word `hub` and the name of a row on it lead to, as `settings:hub` and `?section=hub` say', () => {
    expect(tabs).toContain('hub');
    expect(wayTo('hub', initialState(), null, tabs)).toEqual({ page: 'hub', light: null });
    expect(wayTo('hub.modules', initialState(), null, tabs)).toEqual({ page: 'hub', light: { row: 'hub.modules' } });
  });

  it('is what the empty Control Hub sends a person to with Choose what to show', () => {
    expect(component('surfaces/panel/Hub.svelte').markup).toContain("hub.act('settings:hub')");
  });
});

describe('the cards', () => {
  it('are the four looks in the order of the table, each named, with the chosen one checked', () => {
    const shown = cards(page());
    expect(shown.map((card) => card.label.split(':')[0])).toEqual(['Tiles', 'List', 'Board', 'Rings']);
    expect(shown.map((card) => card.checked)).toEqual([true, false, false, false]);
    for (const look of LOOKS_IN_ORDER) {
      const chosen = cards(page((s) => (s.settings.hub.look = look)));
      expect(chosen.findIndex((card) => card.checked), look).toBe(LOOKS_IN_ORDER.indexOf(look));
    }
  });

  it('say what each look is to a screen reader, which does not read the picture', () => {
    for (const card of cards(page())) expect(card.label.length).toBeGreaterThan(20);
  });

  it('have a picture each, with no word in it: text is bars', () => {
    for (const card of cards(page())) {
      expect(card.picture).toContain('viewBox="0 0 100 70"');
      expect(plain(card.picture)).toBe('');
    }
  });

  it('are drawn at one scale, which is never more than a fifth', () => {
    const scales = (html: string) => [...html.matchAll(/transform="translate\([\d.]+ [\d.]+\) scale\(([\d.]+)\)"/g)].map((m) => Number(m[1]));
    for (const change of [(_: ShellState) => {}, (s: ShellState) => (s.settings.hub.modules = ['display']), (s: ShellState) => (s.settings.hub.modules = [...s.settings.hub.modules, 'readings'])]) {
      const all = scales(page(change));
      expect(all).toHaveLength(4);
      expect(new Set(all).size).toBe(1);
      expect(all[0]!).toBeLessThanOrEqual(0.2);
    }
    // Fewer parts, a larger scale: it is the tallest of the four that sets it.
    expect(scales(page((s) => (s.settings.hub.modules = ['display'])))[0]!).toBeGreaterThan(scales(page())[0]!);
    expect(scales(page((s) => (s.settings.hub.modules = [...s.settings.hub.modules, 'readings'])))[0]!).toBeLessThan(scales(page())[0]!);
  });

  it('hang in the middle under the menu bar, each as wide as its look is at that scale', () => {
    const panels = [...page().matchAll(/transform="translate\(([\d.]+) ([\d.]+)\) scale\(([\d.]+)\)"/g)].map((m) => ({ x: Number(m[1]), y: Number(m[2]), scale: Number(m[3]) }));
    expect(panels).toHaveLength(4);
    panels.forEach(({ x, y, scale }, i) => {
      expect(x * 2 + LOOKS[LOOKS_IN_ORDER[i]!].width * scale, LOOKS_IN_ORDER[i]).toBeCloseTo(100, 6);
      // Under the strip of the bar, with a gap, and the same place for all four.
      expect(y).toBeCloseTo(PICTURE.bar + PICTURE.gap, 6);
    });
  });

  it('follow what is switched on below: a part taken away is taken out of every picture', () => {
    const drawn = (html: string) => cards(html).map((card) => (card.picture.match(/<(rect|circle)\b/g) ?? []).length);
    const all = drawn(page());
    const fewer = drawn(page((s) => (s.settings.hub.modules = ['display'])));
    for (const [at, count] of all.entries()) expect(fewer[at]!, LOOKS_IN_ORDER[at]).toBeLessThan(count);
  });

  it('have the two tabs above their parts while the calendar is a tab in the hub, and not while it has a panel of its own', () => {
    const drawn = (today: 'apart' | 'tab') => cards(page((s) => (s.settings.hub.today = today))).map((card) => (card.picture.match(/<(rect|circle)\b/g) ?? []).length);
    const [apart, tab] = [drawn('apart'), drawn('tab')];
    expect(tab).toHaveLength(4);
    for (const [at, count] of tab.entries()) expect(count, LOOKS_IN_ORDER[at]).toBeGreaterThan(apart[at]!);
  });

  it('follow the kind of glass that is chosen on the page Appearance, and its strength', () => {
    const liquid = cards(page((s) => ((s.settings.appearance.material = 'liquid'), (s.settings.appearance.glass = 'standard'))))[0]!.picture;
    const frosted = cards(page((s) => ((s.settings.appearance.material = 'frosted'), (s.settings.appearance.glass = 'standard'))))[0]!.picture;
    const solid = cards(page((s) => (s.settings.appearance.glass = 'solid')))[0]!.picture;
    expect(liquid).toMatch(/class="rim[ "]/);
    expect(frosted).toMatch(/class="hair[ "]/);
    expect(frosted).not.toMatch(/class="rim[ "]/);
    expect(solid).toMatch(/class="panel-solid[ "]/);
    expect(solid).not.toContain('<filter');
  });

  it('follow the scheme of the text: light text on dark glass', () => {
    const schemes = (html: string) => [...html.matchAll(/data-scheme="(dark|light)"/g)].map((m) => m[1]);
    expect(new Set(schemes(page((s) => (s.settings.appearance.text = 'light'))))).toEqual(new Set(['dark']));
    expect(new Set(schemes(page((s) => (s.settings.appearance.text = 'dark'))))).toEqual(new Set(['light']));
  });
});

describe('the list of what is shown', () => {
  it('has the seven parts with their names and symbols, the ones that are on first in the order of the setting', () => {
    const shown = lines(page(), 'hub.modules');
    expect(shown.map((line) => line.word)).toEqual(['connections', 'switches', 'display', 'sound', 'playing', 'battery', 'readings']);
    expect(shown.map((line) => line.on)).toEqual([true, true, true, true, true, true, false]);
    expect(shown.map((line) => line.text)).toEqual([
      'Wi-Fi and Bluetooth',
      'Quick switches',
      'Display',
      'Sound',
      'Now playing',
      'Battery',
      'Processor and memory',
    ]);
    const order = lines(page((s) => (s.settings.hub.modules = ['battery', 'sound', 'connections'])), 'hub.modules');
    expect(order.map((line) => line.word).slice(0, 3)).toEqual(['battery', 'sound', 'connections']);
  });

  it('says `Not on this computer` of a part that this computer has no use for, and still lets it be switched on', () => {
    const none = lines(
      page((s) => {
        s.status.brightness = null;
        s.status.battery.present = false;
      }),
      'hub.modules',
    );
    expect(none.filter((line) => line.text.includes(t('settings.hubLacks'))).map((line) => line.word)).toEqual(['display', 'battery']);
    expect(plain(page())).not.toContain(t('settings.hubLacks'));
    // Switched off, it is there to be switched on for the day: nothing is disabled for it.
    const off = page((s) => {
      s.status.brightness = null;
      s.settings.hub.modules = s.settings.hub.modules.filter((word) => word !== 'display');
    });
    expect(lines(off, 'hub.modules').find((line) => line.word === 'display')).toMatchObject({ on: false });
    expect(page_.markup).not.toMatch(/<Arrange at="hub\.modules"[^>]*disabled/);
  });

  it('says why Quick switches has nothing to show, when none of them is switched on, and not when some are', () => {
    const empty = lines(page((s) => (s.settings.hub.switches = [])), 'hub.modules');
    expect(empty.find((line) => line.word === 'switches')?.text).toContain(t('settings.hubNoQuick'));
    expect(lines(page(), 'hub.modules').find((line) => line.word === 'switches')?.text).not.toContain(t('settings.hubNoQuick'));
  });
});

describe('the list of quick switches', () => {
  it('has the seven with their names, and says of the last three that they open Windows Settings', () => {
    const shown = lines(page(), 'hub.switches');
    expect(shown.map((line) => line.word)).toEqual(['dark', 'awake', 'lock', 'desktop', 'nightLight', 'quiet', 'hotspot']);
    expect(shown.map((line) => line.on)).toEqual([true, true, false, false, false, false, false]);
    expect(shown.map((line) => line.text.replace(t('hub.opensSettings'), '').trim())).toEqual([
      'Dark Mode',
      'Keep Awake',
      'Lock',
      'Show Desktop',
      'Night Light',
      'Do Not Disturb',
      'Mobile Hotspot',
    ]);
    expect(shown.filter((line) => line.text.includes(t('hub.opensSettings'))).map((line) => line.word)).toEqual(['nightLight', 'quiet', 'hotspot']);
  });

  const fieldset = (html: string) => /<fieldset[^>]*class="[^"]*\bquick\b[^"]*"[^>]*>/.exec(html)?.[0] ?? '';

  it('is there to use while the part Quick switches is on', () => {
    const body = page();
    expect(fieldset(body)).not.toBe('');
    expect(fieldset(body)).not.toContain('disabled');
    expect(plain(body)).toContain(t('settings.hubQuick.note'));
    expect(plain(body)).not.toContain(t('settings.hubQuick.off'));
  });

  it('is off while the part Quick switches is off, and says why where its note stands', () => {
    const body = page((s) => (s.settings.hub.modules = s.settings.hub.modules.filter((word) => word !== 'switches')));
    expect(fieldset(body)).toContain('disabled');
    expect(plain(body)).toContain('Turn on Quick switches above to use these.');
    // The list is still drawn, with its names and its switches, so that it can be seen what would be there.
    expect(lines(body, 'hub.switches')).toHaveLength(7);
  });

  it('is no group of its own for a screen reader, which meets the list with its name', () => {
    expect(fieldset(page())).toContain('role="none"');
  });

  it('keeps its note as easy to read as any other while the list is off: only the list is dimmed', () => {
    expect(page_.style).toMatch(/\.quick:disabled :global\(\.lines\)\s*\{[^}]*opacity:\s*0\.5/);
    expect(page_.style).not.toMatch(/\.quick:disabled\s*\{[^}]*opacity/);
    // A contrast theme draws no dimming; it says it in its own colour.
    expect(page_.forced).toMatch(/GrayText/);
  });
});

describe('the button', () => {
  it('is the last row, named by its own words, and opens the real hub under itself', () => {
    const body = page();
    expect(body).toContain('id="row-hub-open-do"');
    expect(/<button[^>]*id="row-hub-open-do"[^>]*>([^<]*)</.exec(body)?.[1]).toBe('Open Control Hub');
    // Its words say it all: nothing else is read with it.
    expect(/<button[^>]*id="row-hub-open-do"[^>]*aria-labelledby/.test(body)).toBe(false);
    expect(page_.script).toContain("openPanel({ kind: 'hub' }, anchorOf(button, 'below', 'start'))");
    expect(page_.script).toContain("document.getElementById(doId('hub.open'))");
  });

  it('asks the core for nothing itself: it goes through the panel helper, and a failure is told to the log and not left unhandled', () => {
    expect(page_.script).not.toContain('invoke(');
    expect(page_.script).toMatch(/catch \(error\) \{\s*console\.warn\('hub: the Control Hub did not open'/);
  });
});
