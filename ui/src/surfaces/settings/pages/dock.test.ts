// The page Dock, drawn with `svelte/server` (no screen, no `$effect`): the order of its rows, the one row of Magnification and the one row of the mark
// of open apps (each stands for settings of the table, `lib/settings/magnify.svelte.ts` and `mark.ts`), the sliders that only Custom has, and the
// group of WowOS's own icons. How it moves and looks is seen in a browser.

import { render } from 'svelte/server';
import { afterEach, describe, expect, it } from 'vitest';
import { initialState } from '../../../lib/mock/data';
import { findPlaces } from '../../../lib/settings/find';
import { asked } from '../../../lib/settings/magnify.svelte';
import { component } from '../../../lib/settings/source';
import { shell } from '../../../lib/state.svelte';
import { t } from '../../../lib/strings';
import type { AppInfo, ShellState } from '../../../lib/types';
import Dock from './Dock.svelte';

afterEach(() => {
  shell.s = null;
  asked.custom = false;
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
  return render(Dock, { props: { s, info } }).body;
}

const rows = (html: string) => [...html.matchAll(/data-at="([^"]+)"/g)].map((m) => m[1]);
const text = (html: string) => html.replace(/<!--[\s\S]*?-->/g, '').replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ').trim();
/** The words of a row of radio buttons by the label of its group, and which of them is checked. */
function words(html: string, group: string): { names: string[]; checked: string[] } {
  const start = html.indexOf(`aria-label="${group}"`);
  expect(start, group).toBeGreaterThan(-1);
  const end = html.indexOf('</div>', start);
  const buttons = [...html.slice(start, end).matchAll(/<button[^>]*role="radio"[^>]*>([\s\S]*?)<\/button>/g)];
  const names = buttons.map((b) => text(b[1]!));
  return { names, checked: buttons.filter((b) => b[0].includes('aria-checked="true"')).map((b) => text(b[1]!)) };
}

describe('the order of the page', () => {
  it('goes from what a person changes first to what they change last: the look, where, how big, whether it hides, the fine tuning, the marks, the icons, the clicks', () => {
    expect(rows(page())).toEqual([
      'dock.look',
      'dock.position',
      'dock.size',
      'dock.magnify',
      'dock.autoHide',
      'dock.showDelay',
      'dock.hideDelay',
      'dock.shelf',
      'dock.edgeGap',
      'dock.roundness',
      'dock.spacing',
      'dock.mark',
      'dock.markColor',
      'dock.items.files',
      'dock.items.grid',
      'dock.items.today',
      'dock.items.downloads',
      'dock.items.bin',
      'dock.minimizeOnClick',
      'dock.severalWindows',
      'dock.middleClick',
      'dock.previews',
      'dock.folders',
      'dock.newestFiles',
      'dock.glass',
    ]);
  });

  it('has the row of the display only where there are several, right after the place of the dock', () => {
    const several = rows(page((s) => (s.displays = [...s.displays, { ...s.displays[0]!, id: 'second', primary: false }])));
    expect(several.slice(1, 3)).toEqual(['dock.position', 'dock.display']);
    expect(rows(page())).not.toContain('dock.display');
  });

  it('has no row for the switch of the marks: it is part of the row of the mark', () => {
    expect(page()).not.toContain('data-at="dock.showRunningDots"');
    expect(page()).not.toContain('Show running');
  });

  it('puts the dock in small directly above the fine tuning of the panel, and not in the first rows nor beside the page where it would follow it down', () => {
    const html = page();
    const at = html.indexOf('class="sample');
    expect(at).toBeGreaterThan(html.indexOf('data-at="dock.hideDelay"'));
    expect(at).toBeLessThan(html.indexOf('data-at="dock.shelf"'));
    expect(component('surfaces/settings/pages/Dock.svelte').style).not.toMatch(/sticky|fixed/);
  });
});

describe('the row of Magnification', () => {
  const title = () => t('dock.magnify');

  it('has the four words, with Large chosen for a dock that nobody has touched', () => {
    const row = words(page(), title());
    expect(row.names).toEqual(['Off', 'Subtle', 'Large', 'Custom']);
    expect(row.checked).toEqual(['Large']);
  });

  it('says Off while it is off, and Subtle for the numbers of Subtle', () => {
    expect(words(page((s) => (s.settings.dock.magnify = false)), title()).checked).toEqual(['Off']);
    const subtle = words(
      page((s) => {
        s.settings.dock.magnifyScale = 1.3;
        s.settings.dock.magnifyReach = 2;
      }),
      title(),
    );
    expect(subtle.checked).toEqual(['Subtle']);
  });

  it('has no slider with a preset, for what it stands for is already said', () => {
    for (const html of [page(), page((s) => (s.settings.dock.magnify = false))]) {
      expect(rows(html)).not.toContain('dock.magnifyScale');
      expect(rows(html)).not.toContain('dock.magnifyReach');
    }
  });

  it('has the two sliders right below it with Custom, which numbers that are no preset\'s say, and which was asked for', () => {
    for (const html of [
      page((s) => (s.settings.dock.magnifyScale = 1.5)),
      page((s) => (s.settings.dock.magnifyReach = 3)),
      (asked.custom = true) && page(),
    ]) {
      const all = rows(html);
      expect(all.slice(all.indexOf('dock.magnify'), all.indexOf('dock.magnify') + 3)).toEqual(['dock.magnify', 'dock.magnifyScale', 'dock.magnifyReach']);
      expect(words(html, title()).checked).toEqual(['Custom']);
    }
  });

  it('is what Find leads to for the words of the two sliders, while they are not there', () => {
    const names = findPlaces('largest size', initialState(), info).map((found) => found.name);
    expect(names[0]).toBe('dock.magnify');
  });
});

describe('the row of the mark of open apps', () => {
  const title = () => t('settings.dockMark');

  it('has None, Dot, Dash and a dot for each window, with Dot chosen for a dock nobody has touched', () => {
    const row = words(page(), title());
    expect(row.names).toEqual(['None', 'Dot', 'Dash', 'A dot for each window']);
    expect(row.checked).toEqual(['Dot']);
  });

  it('says None while the dock marks nothing, and the way itself otherwise', () => {
    expect(words(page((s) => (s.settings.dock.showRunningDots = false)), title()).checked).toEqual(['None']);
    expect(words(page((s) => (s.settings.dock.mark = 'dash')), title()).checked).toEqual(['Dash']);
    expect(words(page((s) => (s.settings.dock.mark = 'windows')), title()).checked).toEqual(['A dot for each window']);
  });

  it('dims the colour of the mark with the way out while nothing is marked, and not otherwise', () => {
    const none = page((s) => (s.settings.dock.showRunningDots = false));
    expect(text(none)).toContain('Choose Dot, Dash or A dot for each window in “Mark open apps” above.');
    expect(text(page())).not.toContain('Choose Dot, Dash or A dot for each window');
  });
});

describe('the group of WowOS\'s own icons', () => {
  it('has a name that a screen reader reads as a heading, above one row for each of the five icons, each a list to choose from', () => {
    const html = page();
    expect(html).toMatch(/<h2 class="caption[^"]*">WowOS’s own icons<\/h2>/);
    const from = html.indexOf('WowOS’s own icons');
    const group = html.slice(from, html.indexOf('data-at="dock.minimizeOnClick"'));
    expect(rows(group)).toEqual(['dock.items.files', 'dock.items.grid', 'dock.items.today', 'dock.items.downloads', 'dock.items.bin']);
    expect(group.match(/<select\b/g)).toHaveLength(5);
  });
});

describe('the rows that are away for a reason', () => {
  it('say how to get them back: the roundness with no panel, the gap on the edge, the waits of a dock that never hides', () => {
    const none = text(page((s) => (s.settings.dock.shelf = 'none')));
    expect(none).toContain('Choose Floating or On the edge to round it.');
    const edge = text(page((s) => (s.settings.dock.shelf = 'edge')));
    expect(edge).toContain('Choose Floating in “Dock panel” to set it.');
    expect(text(page((s) => (s.settings.dock.autoHide = 'never')))).toContain('Choose When covered or Always above to use this.');
  });
});

describe('the dock in small', () => {
  const ground = (html: string) => /<div class="ground[^"]*" data-wall="(\w+)" data-scheme="(\w+)"/.exec(html)!;

  it('has the glass the core gave the real dock while the text colour is Automatic, whatever the theme of Windows and the wallpaper say', () => {
    for (const scheme of ['dark', 'light'] as const) {
      for (const source of ['windows', 'drawn'] as const) {
        const html = page((s) => {
          s.appearance.theme = scheme === 'dark' ? 'light' : 'dark';
          s.settings.wallpaper.source = source;
          s.settings.wallpaper.scheme = 'theme';
          s.glass.dock.scheme = scheme;
        });
        expect(ground(html).slice(1), `${scheme} ${source}`).toEqual([scheme === 'dark' ? 'night' : 'day', scheme]);
      }
    }
  });

  it('lies over the picture that WowOS draws, or over one of the theme of Windows, when the person chose the colour of the text', () => {
    const wall = (source: 'windows' | 'drawn', scheme: 'light' | 'dark') =>
      ground(
        page((s) => {
          s.appearance.theme = 'light';
          s.settings.appearance.text = 'light';
          s.settings.wallpaper.source = source;
          s.settings.wallpaper.scheme = scheme;
        }),
      )[1];
    expect(wall('drawn', 'dark')).toBe('night');
    expect(wall('drawn', 'light')).toBe('day');
    expect(wall('windows', 'dark')).toBe('day');
  });

  it('keeps the colour of the text the person chose, whatever the picture is', () => {
    const chosen = page((s) => {
      s.appearance.theme = 'light';
      s.settings.appearance.text = 'light';
    });
    expect(ground(chosen)[2]).toBe('dark');
  });

  it('draws the sun of its wallpaper as a circle of its own size, for a percentage of a box four times as wide as it is high would flatten it', () => {
    const style = component('surfaces/settings/art/DockSample.svelte').style;
    expect(style).toMatch(/radial-gradient\(circle var\(--sun\) at/);
    expect(style).not.toMatch(/radial-gradient\(ellipse 12%/);
  });

  it('says that it lies at the bottom whatever side the dock is on, for it is a picture of the shelf and not of the screen', () => {
    expect(component('surfaces/settings/art/DockSample.svelte').script).toMatch(/lies at the bottom, whatever\s+\/\/ side the dock is on/);
  });
});
