// The page Search, drawn with `svelte/server` (no screen, no `$effect`): the small picture of the box with its line, the two cards of the look, the rows in the order
// of their places, and the button for the folders that Windows searches. How the box looks and how a card is chosen is seen in a browser; the sums of the picture are
// held by `lib/search/picture.test.ts`.

import { render } from 'svelte/server';
import { afterEach, describe, expect, it } from 'vitest';
import { initialState } from '../../../lib/mock/data';
import { findPlaces } from '../../../lib/settings/find';
import { placesOn } from '../../../lib/settings/places';
import { component } from '../../../lib/settings/source';
import { shell } from '../../../lib/state.svelte';
import { t } from '../../../lib/strings';
import type { AppInfo, ShellState } from '../../../lib/types';
import Search from './Search.svelte';

afterEach(() => {
  shell.s = null;
});

const info: AppInfo = {
  version: '1.0.0',
  safe: false,
  mode: 'full',
  taskbar: 'hidden',
  shortcut: 'on',
  overviewShortcut: 'on',
  appShortcut: 'on',
  winKey: true,
  undo: null,
};

function page(change: (s: ShellState) => void = () => {}): string {
  const s = initialState();
  change(s);
  shell.s = s;
  return render(Search, { props: { s, info } }).body;
}

const source = component('surfaces/settings/pages/Search.svelte');
const picture = component('surfaces/settings/art/SearchPicture.svelte');

describe('the page', () => {
  it('has the box in small on top, with a line that says how many results show at once, and says it for a screen reader in one place only', () => {
    const body = page();
    expect(body.indexOf('<figure')).toBeGreaterThan(-1);
    expect(body.indexOf('<figure')).toBeLessThan(body.indexOf('data-at="search.look"'));
    expect(body).toContain(t('settings.searchCaption', { count: 10 }));
    // The drawings are for the eyes: the card names and the line under the picture say what they show.
    for (const drawing of body.match(/<svg[^>]*>/g) ?? []) expect(drawing).toContain('aria-hidden="true"');
  });

  it('says in the line that a preview is beside the list, when the look has one, and the number of rows that was set', () => {
    expect(plain(page((s) => (s.settings.search.look = 'preview')))).toContain(t('settings.searchCaption.preview', { count: 10 }));
    expect(plain(page((s) => (s.settings.search.rows = 7)))).toContain(t('settings.searchCaption', { count: 7 }));
  });

  it('has the two looks as cards, each with a picture, the one that is set chosen', () => {
    for (const look of ['list', 'preview'] as const) {
      const body = page((s) => (s.settings.search.look = look));
      const row = body.slice(body.indexOf('data-at="search.look"'), body.indexOf('data-at="search.size"'));
      const cards = [...row.matchAll(/<button[^>]*role="radio"([^>]*)>([\s\S]*?)<\/button>/g)];
      expect(cards.map((card) => /aria-checked="true"/.test(card[1]!))).toEqual([look === 'list', look === 'preview']);
      for (const card of cards) expect(card[2]).toContain('<svg');
      expect(plain(row)).toContain(t('settings.searchLook.list'));
      expect(plain(row)).toContain(t('settings.searchLook.preview'));
    }
  });

  it('has the rows in the order of their places, with the folders that are searched under the files and above the web', () => {
    const rows = placesOn('search').filter((name) => !name.endsWith('.reset'));
    const body = page((s) => {
      s.settings.search.webEngine = 'own';
    });
    const at = rows.map((name) => body.indexOf(`data-at="${name}"`));
    expect(at.every((place) => place >= 0)).toBe(true);
    // The order the page draws is the order of the rows that stand beside each other in the table, except that the cards, the size, the place and
    // the rows come first (the picture is of them) and the shortcut after.
    const inOrder = (names: string[]) => names.map((name) => body.indexOf(`data-at="${name}"`)).every((place, i, all) => i === 0 || place > all[i - 1]!);
    expect(inOrder(['search.look', 'search.size', 'search.place', 'search.rows', 'search.shortcut', 'search.windows'])).toBe(true);
    expect(inOrder(['search.files', 'search.folders', 'search.web', 'search.webEngine', 'search.webAddress', 'search.learn', 'search.forget', 'search.start'])).toBe(true);
  });

  it('has a button for the folders that opens the page of Windows where it keeps them', () => {
    const body = page();
    const row = body.slice(body.indexOf('data-at="search.folders"'), body.indexOf('data-at="search.web"'));
    expect(row).toContain(t('settings.searchFolders'));
    expect(row).toContain(`>${t('settings.searchFolders.button')}</button>`);
    // The page of Windows is not ours: the core lets only this kind of address through, and the page is told no path.
    expect(source.markup).toContain("run={() => openPage('ms-settings:search')}");
  });

  it('is found by its own words, and by the words of the page for what it does', () => {
    const names = (text: string) => findPlaces(text, initialState(), info).map((found) => found.name);
    expect(names('folders that are searched')[0]).toBe('search.folders');
    expect(names('indexed locations')).toContain('search.folders');
  });

  it('draws the small box from the sums of Search, and keeps its colours in a contrast theme', () => {
    expect(picture.script).toContain("from '../../../lib/search/picture'");
    expect(picture.script).toContain('pictureOf(');
    expect(picture.forced).toMatch(/forced-color-adjust: none/);
    // The box stands in the page and needs no opaque backing of its own, so the page has no contrast rule for it.
    expect(source.forced).toBe('');
  });
});

/** The text of a piece of markup, without its tags. */
function plain(html: string): string {
  return html.replace(/<!--[\s\S]*?-->/g, '').replace(/<[^>]*>/g, '').replace(/\s+/g, ' ').trim();
}
