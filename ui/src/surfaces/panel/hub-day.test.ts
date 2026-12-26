// The day as a tab of the Control Hub (`hub.today` is `tab`): two tabs above the page in every look, the calendar of the Today panel on the second
// page, and nothing of it for a person who has the calendar in a panel of its own. The hub is drawn with `svelte/server` (no screen, no `$effect`),
// in each look by a page that was loaded with it; what is not drawn is read from the source. What a turn does is in `lib/hub-state.test.ts`, how the
// panel's window follows is in `hub.test.ts`, and how it looks is seen in a browser.

import { describe, expect, it, vi } from 'vitest';
import { component, svelteFilesBelow } from '../../lib/settings/source';
import { t } from '../../lib/strings';
import type { HubLook } from '../../lib/types';

/** Draws the hub for a person who has the day apart or as a tab, on the page that it is asked for. */
type Draw = (today: 'apart' | 'tab', page?: 'today') => string;

// Loaded here and not in a test: a page is compiled first, which is no part of what a test times. Each look has a page of its own, since a look whose
// file has not come yet is drawn as Tiles.
const hubs: [HubLook, Draw][] = [];
for (const look of ['tiles', 'list', 'board', 'rings'] as const) {
  vi.resetModules();
  const { shell } = await import('../../lib/state.svelte');
  const { initialState } = await import('../../lib/mock/data');
  const { render } = await import('svelte/server');
  const state = initialState();
  state.settings.hub.look = look;
  shell.s = state;
  const { default: Hub } = await import('./Hub.svelte');
  hubs.push([
    look,
    (today, page) => {
      state.settings.hub.today = today;
      shell.s = state;
      // What marks the blocks of the page for the browser is no part of what is drawn.
      return render(Hub, { props: { clear: null, token: 1, page } }).body.replace(/<!--[\s\S]*?-->/g, '');
    },
  ]);
}

const file = (name: string) => component(`surfaces/panel/${name}.svelte`);
const [frame, tabs, calendar, today] = [file('Hub'), file('Tabs'), file('Calendar'), file('Today')];

const attribute = (tag: string, name: string) => new RegExp(`\\s${name}="([^"]*)"`).exec(tag)?.[1];
/** The two tabs of a drawn hub, as a screen reader and the keyboard have them. */
const tabsOf = (html: string) =>
  [...html.matchAll(/<button([^>]*\srole="tab"[^>]*)>([^<]*)<\/button>/g)].map((m) => ({
    id: attribute(m[1]!, 'id'),
    name: m[2]!.trim(),
    selected: attribute(m[1]!, 'aria-selected'),
    stop: attribute(m[1]!, 'tabindex'),
    controls: attribute(m[1]!, 'aria-controls'),
  }));
/** The tag of the page that belongs to the tab that is chosen. */
const pageOf = (html: string) => /<div[^>]*\srole="tabpanel"[^>]*>/.exec(html)?.[0] ?? '';
const nameOf = (html: string) => attribute(/<div[^>]*\srole="dialog"[^>]*>/.exec(html)?.[0] ?? '', 'aria-label');

describe('the hub with the day as a tab', () => {
  it('has two tabs in every look, one stop for Tab, which is the tab of the page that shows', () => {
    for (const [look, draw] of hubs) {
      const [controls, day] = [draw('tab'), draw('tab', 'today')];
      // The look that was asked for is the one that is drawn, or this would be Tiles four times.
      expect(attribute(controls, 'data-look'), look).toBe(look);
      expect(tabsOf(controls), look).toEqual([
        { id: 'hub-tab-main', name: 'Controls', selected: 'true', stop: '0', controls: 'hub-page' },
        { id: 'hub-tab-today', name: 'Today', selected: 'false', stop: '-1', controls: undefined },
      ]);
      expect(tabsOf(day), look).toEqual([
        { id: 'hub-tab-main', name: 'Controls', selected: 'false', stop: '-1', controls: undefined },
        { id: 'hub-tab-today', name: 'Today', selected: 'true', stop: '0', controls: 'hub-page' },
      ]);
      for (const html of [controls, day]) {
        expect(html.match(/role="tablist"[^>]*aria-label="Pages"/g), look).toHaveLength(1);
        expect(html.indexOf('role="tablist"'), look).toBeLessThan(html.indexOf('role="tabpanel"'));
      }
    }
  });

  it('names the page after its tab, and the panel after the page', () => {
    for (const [look, draw] of hubs) {
      for (const [html, tab, name] of [
        [draw('tab'), 'hub-tab-main', t('status.hub')],
        [draw('tab', 'today'), 'hub-tab-today', t('status.today')],
      ] as const) {
        expect(attribute(pageOf(html), 'id'), look).toBe('hub-page');
        expect(attribute(pageOf(html), 'aria-labelledby'), look).toBe(tab);
        expect(html.match(/id="hub-page"/g), look).toHaveLength(1);
        expect(nameOf(html), look).toBe(name);
      }
    }
  });

  it('has the controls on the first page and the calendar on the second, and the way to its page in Settings beside the tabs on both', () => {
    for (const [look, draw] of hubs) {
      const [controls, day] = [draw('tab'), draw('tab', 'today')];
      expect([controls.includes('role="switch"'), controls.includes('role="table"')], look).toEqual([true, false]);
      expect([day.includes('role="switch"'), day.includes('role="table"')], look).toEqual([false, true]);
      for (const html of [controls, day]) expect(html.split(`aria-label="${t('hub.settings')}"`), look).toHaveLength(2);
    }
    expect(tabs.markup).toContain("onclick={() => hub.act('settings:hub')}");
  });

  it('draws the look below the tabs as it is without them: a look knows nothing of them', () => {
    /** What is on the page of the controls. */
    const inside = (html: string) => {
      const at = html.search(/<div class="page[ "]/);
      return html.slice(html.indexOf('>', at) + 1);
    };
    for (const [look, draw] of hubs) {
      expect(inside(draw('tab')).length, look).toBeGreaterThan(1000);
      expect(inside(draw('tab')), look).toBe(inside(draw('apart')));
    }
    for (const name of ['Tiles', 'List', 'Board', 'Rings']) {
      expect(file(`hub/${name}`).text, name).not.toMatch(/hub\.(page|tabbed|show|goOn)\b|Tabs\b|Calendar\b/);
    }
  });

  it('is what it was for a person who has the calendar in a panel of its own, also when the day was asked for', () => {
    for (const [look, draw] of hubs) {
      const apart = draw('apart');
      expect(draw('apart', 'today'), look).toBe(apart);
      for (const part of ['tablist', 'role="tab', 'hub-page', 'hub-tab', 'role="table"', t('hub.settings')]) expect(apart, `${look}: ${part}`).not.toContain(part);
      expect(nameOf(apart), look).toBe(t('status.hub'));
    }
  });
});

describe('the tabs', () => {
  it('turn with the left and the right arrow at once and take the keyboard along, with Home and End for the first and the last', () => {
    expect(tabs.script).toMatch(/e\.key === 'ArrowLeft' \|\| e\.key === 'ArrowRight' \? radioAfter\(e\.key, at, tabs\.length\) : null/);
    expect(tabs.script).toMatch(/const next = e\.key === 'Home' \? 0 : e\.key === 'End' \? tabs\.length - 1 : beside;/);
    expect(tabs.script).toMatch(/hub\.show\(tabs\[next\]!\.page\);\s*buttons\[next\]\?\.focus\(\{ preventScroll: true \}\);/);
    // A key that is held together with another one is not for the tabs.
    expect(tabs.script).toMatch(/if \(e\.altKey \|\| e\.ctrlKey \|\| e\.metaKey \|\| e\.shiftKey\) return;/);
    expect(tabs.markup).toContain('onclick={() => hub.show(tab.page)}');
  });

  it('leave it to the class of the hub to reach the core', () => {
    expect(tabs.text).not.toMatch(/invoke\(|bridge\(/);
    expect(calendar.text).not.toMatch(/invoke\(|bridge\(/);
  });

  it('are as high as the hub reckons with, which is allowed to be higher by that much', () => {
    const high = /const TABS_HIGH = (\d+);/.exec(frame.text)![1];
    expect(tabs.style).toMatch(new RegExp(`\\.choice \\{[^}]*\\bheight: ${high}px;`));
    expect(tabs.style).toMatch(new RegExp(`\\.settings \\{[^}]*\\bheight: ${high}px;`));
    expect(tabs.style).toMatch(/\.tabs \{[^}]*padding: var\(--look-padding\) var\(--look-padding\) 0;/);
    expect(frame.text).toContain('const most = $derived(HIGHEST + (tabs ? TABS_HIGH + frame.padding : 0));');
  });

  it('are not above the page about sound, which has a way back instead', () => {
    expect(frame.text).toContain("const tabs = $derived(hub.tabbed && hub.page !== 'sound');");
  });

  it('say in a contrast theme which one is chosen and where the keyboard is, in the colours of the theme', () => {
    expect(tabs.forced).toMatch(/\.thumb \{[^}]*background: Highlight;/);
    expect(tabs.forced).toMatch(/\.tab\[aria-selected='true'\] \{[^}]*color: HighlightText;/);
    expect(tabs.forced).toMatch(/\.tab:focus-visible,\s*\.settings:focus-visible \{\s*outline: 3px solid Highlight;/);
  });
});

describe('the calendar', () => {
  it('is the same in the panel of its own and in the hub, where it is a piece of glass if the tiles are', () => {
    expect(today.markup).toMatch(/<div class="today" role="dialog" aria-label=\{t\('status\.today'\)\} tabindex="-1" [^>]*>\s*<Calendar \/>\s*<\/div>/);
    // List has no tiles: a piece there would be a sheet on the panel that nothing else in it has.
    expect(frame.text).toContain("<Calendar liquid={liquid && look !== 'list'} />");
    expect(calendar.markup).toContain('{@attach liquid ? piece() : undefined}');
  });

  it('is changed for the hub by rules that only hold there, so that the panel of its own stays as it was', () => {
    // In the hub: a rule below its frame (`data-look`), or one for a container, which the page of the hub is and the panel is not.
    const own = calendar.style.slice(0, calendar.style.indexOf(':global([data-look'));
    expect(own).toMatch(/\.intro \{\s*padding: 0 6px 14px;\s*\}/);
    expect(own).toMatch(/\.calendar \{\s*padding: 10px 8px 8px;\s*border-radius: 15px;\s*background: var\(--tile\);\s*\}/);
    expect(own).not.toMatch(/@container/);
    expect(today.style).toMatch(/\.today \{\s*width: 292px;\s*padding: 16px 14px 14px;\s*overflow-y: auto;/);
    expect(frame.text).toMatch(/\.page\.day \{[^}]*container-type: inline-size;/);
    expect(file('Panel').style).not.toMatch(/container-type/);
  });
});

describe('the calendar for a person with only the keyboard, or with very large text', () => {
  it('hands the keyboard to the button beside its own Today button before that goes away, and not to nothing', () => {
    const home = /function thisMonth\(\) \{([\s\S]*?)\n {2}\}/.exec(calendar.script)![1]!;
    expect(home.indexOf('previous?.focus();')).toBeGreaterThanOrEqual(0);
    expect(home.indexOf('previous?.focus();')).toBeLessThan(home.indexOf('shown ='));
    expect(calendar.markup).toMatch(/<button class="home" onclick=\{thisMonth\}>/);
    expect(calendar.markup).toMatch(/aria-label=\{t\('today\.previousMonth'\)\} bind:this=\{previous\}/);
  });

  it('is no higher in the panel of its own than the room beside what opened it, and scrolls there', () => {
    expect(today.markup).toContain('style:max-height={clear ? `${clear}px` : undefined}');
    expect(file('Panel').markup).toContain('<Today clear={current.clear} />');
  });
});

describe('the class names of the calendar and of the tabs', () => {
  /** The classes that the global rules of a file are for. They hold for whatever stands in the hub. */
  function globals(css: string): string[] {
    const inside = [...css.matchAll(/:global\s*\{/g)].map((start) => {
      let depth = 1;
      let i = start.index + start[0].length;
      for (; i < css.length && depth > 0; i++) depth += css[i] === '{' ? 1 : css[i] === '}' ? -1 : 0;
      return css.slice(start.index + start[0].length, i - 1);
    });
    const selectors = inside.flatMap((rules) => [...rules.matchAll(/([^{};]+)\{/g)].map((m) => m[1]!));
    const single = [...css.matchAll(/:global\(([^()]*)\)/g)].map((m) => m[1]!);
    return [...selectors, ...single].flatMap((selector) => [...selector.matchAll(/\.([a-zA-Z][\w-]*)/g)].map((m) => m[1]!));
  }

  /** The classes that a file gives its elements: `class="a b"` and `class={['a', { b: … }]}`. */
  function classesOf(markup: string): string[] {
    const plain = [...markup.matchAll(/\sclass="([^"{}]*)"/g)].flatMap((m) => m[1]!.split(/\s+/));
    const lists = [...markup.matchAll(/\sclass=\{\[([^\]]*)\]\}/g)].map((m) => m[1]!);
    const listed = lists.flatMap((list) => [...list.matchAll(/'([\w-]+)'|[{,]\s*([a-zA-Z][\w-]*)\s*:/g)].map((m) => m[1] ?? m[2]!));
    return [...plain, ...listed].filter((name) => name !== '');
  }

  it('are none that the hub or a look has a global rule for, which would hold for them too', () => {
    const files = ['surfaces/panel/Hub.svelte', 'surfaces/panel/Sound.svelte', ...svelteFilesBelow('surfaces/panel/hub')];
    const theirs = new Map(files.flatMap((path) => globals(component(path).style).map((name) => [name, path] as const)));
    // Some that are there, so that this test notices when the rules are written in another way.
    for (const name of ['tile', 'pill', 'row', 'toggle', 'key', 'dial', 'out']) expect(theirs.has(name), name).toBe(true);
    for (const [one, some] of [
      [calendar, ['calendar', 'day', 'beside', 'current']],
      [tabs, ['tabs', 'thumb', 'tab']],
    ] as const) {
      const own = classesOf(one.markup);
      expect(own, one.path).toEqual(expect.arrayContaining([...some]));
      for (const name of own) expect(theirs.get(name), `${one.path} has an element of class "${name}"`).toBeUndefined();
    }
  });
});
