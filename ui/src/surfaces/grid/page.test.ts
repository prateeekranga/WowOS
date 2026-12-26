// What the App Grid's page promises, read from its source: a page cannot be drawn in these tests. How it behaves is tried in the browser
// (`npm run dev`), and the sums behind it have tests of their own (`lib/grid`).

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import steps from '../../../../crates/wowos-shell/src/glass_steps.json';
import { en } from '../../lib/strings/en';

const read = (name: string) => readFileSync(fileURLToPath(new URL(name, import.meta.url)), 'utf8');
const files = { 'Grid.svelte': read('Grid.svelte'), 'Board.svelte': read('Board.svelte'), 'Picture.svelte': read('Picture.svelte'), 'menus.ts': read('menus.ts') };
const grid = files['Grid.svelte'];
const script = /<script[^>]*>([\s\S]*?)<\/script>/.exec(grid)?.[1] ?? '';
const style = (/<style>([\s\S]*)<\/style>/.exec(grid)?.[1] ?? '').replace(/\/\*[\s\S]*?\*\//g, '');
/** The source of a function of the page. */
const body = (name: string) => new RegExp(`function ${name}\\([\\s\\S]*?\\n  \\}\\n`).exec(script)?.[0] ?? '';

describe('the App Grid', () => {
  it('has a word for everything it says or shows', () => {
    const used = Object.values(files).flatMap((source) => [...source.matchAll(/\bt\(\s*'([^']+)'/g)].map((m) => m[1]!));
    expect(used.length).toBeGreaterThan(20);
    for (const key of used) expect(Object.keys(en), key).toContain(key);
  });

  it('gives no list the id of the root of the page, which cuts off what is outside of it (`app.css`)', () => {
    const ids = [...files['Board.svelte'].matchAll(/\bid="([^"]+)"/g)].map((m) => m[1]);
    expect(ids).toEqual(['{id}-list', '{id}-{indexOf(p, i)}']);
    // The field says which list it is for, and which of it is picked.
    expect(grid).toContain("`${folder ? 'folder' : 'app'}-list`");
    expect(grid).toContain("`${folder ? 'folder' : 'app'}-${selected}`");
  });

  it('leaves with Escape what was begun last, one thing at a time: what is held, a menu, the text, the folder, the grid', () => {
    const keys = body('onKey');
    expect(keys.indexOf('composing(e) || menu || e.target === title')).toBeGreaterThan(0);
    expect(keys.indexOf('letGo()')).toBeGreaterThan(keys.indexOf('if (held)'));
    expect(keys.indexOf("query = ''")).toBeGreaterThan(keys.indexOf('letGo()'));
    expect(keys.indexOf('else away()')).toBeGreaterThan(keys.indexOf("query = ''"));
    expect(script).toContain('const away = () => (folder ? closeFolder() : dismiss());');
  });

  it('leaves the order of the grid alone when the dock takes what is held', () => {
    const drop = body('drop');
    const dock = drop.slice(drop.indexOf('if (held.dock)'), drop.indexOf('const taker'));
    expect(dock).toContain("invoke('move_dock_app', { id: tile.key, before })");
    expect(dock).toContain('return land(');
    expect(dock).not.toContain('change(');
    expect(body('look')).toContain('spot: held.from, dock: { place,');
  });

  it('hands every change of the order to the core, and takes no list from it while something is held', () => {
    expect([...script.matchAll(/invoke\('arrange_apps'/g)]).toHaveLength(1);
    expect(body('keep')).toContain("invoke('arrange_apps', { items: toKeep(next, names) })");
    expect(body('loadApps')).toContain('if (held) afterwards = take;');
  });

  it('has colours of its own in the high contrast themes for what is over the dock, a folder and a menu', () => {
    const forced = /@media \(forced-colors: active\) \{([\s\S]*?\n {2}\})/.exec(style)?.[1] ?? '';
    for (const part of ['.words', '.plate', '.menu-box', '.mark', '.title:focus']) expect(forced, part).toContain(part);
    // Nothing shines through a folder there.
    expect(forced).toMatch(/\.all\.behind \{\s*opacity: 0;/);
  });

  it('draws the dots of the pages in the colour of a contrast theme in all three states, so that the page that shows is seen in a light one too', () => {
    const css = (/<style>([\s\S]*)<\/style>/.exec(files['Board.svelte'])?.[1] ?? '').replace(/\/\*[\s\S]*?\*\//g, '');
    const [usual, forced] = [css.slice(0, css.indexOf('@media (forced-colors: active)')), css.slice(css.indexOf('@media (forced-colors: active)'))];
    // Every state that has a colour of its own above is named again below.
    const states = [...usual.matchAll(/(\.dot[\w.:]*::before) \{[^}]*background:/g)].map((one) => one[1]!);
    expect(states).toEqual(['.dot::before', '.dot:hover::before', '.dot.current::before']);
    const rule = /([^{}]*)\{\s*forced-color-adjust: none;\s*background: CanvasText;\s*\}/.exec(forced)![1]!;
    for (const state of states) expect(rule.split(',').map((one) => one.trim()), state).toContain(state);
  });

  it('says what was done from its menu: who does not see the icons move hears it', () => {
    const choose = body('choose');
    /** What belongs to one line of the menu. */
    const part = (verb: string) => {
      const from = choose.indexOf(`verb === '${verb}'`);
      expect(from, verb).toBeGreaterThan(0);
      const to = choose.indexOf("verb === '", from + 8);
      return choose.slice(from, to < 0 ? undefined : to);
    };
    expect(part('keep')).toContain("t(pinned ? 'grid.kept' : 'grid.notKept', { name: tile.name })");
    // Only once the core has done it.
    expect(part('keep')).toMatch(/invoke\('pin_app', \{ id: tile\.key, pinned \}\)\s*\.then\(\(\) => say\.now\(/);
    expect(part('ungroup')).toContain("say.now(t('grid.ungrouped', { name: tile.name }))");
    expect(part('take-out')).toContain("say.now(t('grid.moved.out', { name: tile.name, folder: from }))");
    expect(part('add')).toContain("say.now(t('grid.moved.into', { name: tile.name, folder: into.name }))");
    expect(part('sort')).toContain("say.now(t('grid.sorted'))");
    // These say it in what they call.
    expect(part('undo')).toContain('undo()');
    expect(part('move')).toContain('shift(');
    expect(body('undo')).toContain("say.now(t('grid.undone'))");
    expect(body('shift')).toContain("say.now(t('grid.moved'");
    expect(body('setHidden')).toContain("say.now(t(hidden ? 'grid.hidden' : 'grid.unhidden'");
  });

  it('goes on with the keyboard from the app that was the last in a folder, when that has gone with it', () => {
    const choose = body('choose');
    const out = choose.slice(choose.indexOf("verb === 'take-out'"), choose.indexOf("verb === 'hide'"));
    // Whether something was picked, and what the folder was called, is read before the change.
    expect(out.indexOf('selected >= 0')).toBeLessThan(out.indexOf('change('));
    expect(out.indexOf('folder?.name')).toBeLessThan(out.indexOf('change('));
    expect(out).toMatch(/closeFolder\(\);\s*if \(picked\) pick\(board\.tiles\.findIndex\(\(other\) => other\.key === tile\.key\)\);/);
  });

  it('lets the letters of a name say which way it runs, on an icon and in the field for the name of a folder', () => {
    expect(files['Board.svelte']).toMatch(/<span class="name" dir="auto"/);
    expect(grid).toMatch(/class="title"[^>]*\sdir="auto"/);
  });

  it('hides and shows an app through the core alone, one place for both, and keeps the pages that the core cannot know', () => {
    expect([...script.matchAll(/invoke\('grid_hide'/g)]).toHaveLength(1);
    expect(body('hideApp')).toContain("invoke('grid_hide', { id, hidden })");
    // It can be undone, and a text that finds it finds it hidden or not.
    expect(body('setHidden')).toContain('remember();');
    expect(script).toContain('const shownNames = $derived(namesOf(apps.filter((app) => !app.hidden)));');
    expect(script).toContain('tilesOf(held && !held.landing ? put(entries, held.tile.key, held.spot) : entries, shownNames)');
    // The order is made with all apps, so that a hidden one is kept at its place.
    expect(script).toContain('const names = $derived(namesOf(apps));');
    expect(script).not.toMatch(/arrange_apps[^\n]*shownNames/);
  });

  it('keeps where it was left, as the app that was first in view, only for the apps of the person', () => {
    expect([...script.matchAll(/invoke\('grid_at'/g)]).toHaveLength(1);
    expect(body('noteWhere')).toMatch(/if \(visible && arranges\) \{\s*void bridge\(\)\s*\.invoke\('grid_at'/);
    // It says so when it begins to fade, because it can be asked for again before its window has gone, and when its window goes without a goodbye.
    const does = (name: string) => script.slice(script.indexOf(`        ${name}() {`)).split('\n        },')[0]!;
    expect(does('leave')).toMatch(/noteWhere\(\);\s*leaving = true;/);
    expect(does('hide')).toMatch(/if \(!leaving\) noteWhere\(\);\s*visible = false;/);
    expect(script).toContain('firstInView(tiles, page, shape.perPage)');
    // It waits for the apps only as long as the person would not notice.
    expect(script).toMatch(/const APPS_WAIT = \d{2,3};/);
  });

  it('is dimmed behind the icons by the number that the core cut the picture for (`glass_steps.json`)', () => {
    const rgba = (top: number, bottom: number) => [`rgb(12 14 20 / ${top})`, `rgb(12 14 20 / ${bottom})`];
    for (const word of ['less', 'more'] as const) {
      const rule = new RegExp(`\\.grid\\[data-darkness='${word}'\\] \\{([^}]*)\\}`).exec(style)?.[1] ?? '';
      const [top, bottom] = rgba(steps.grid[word].top, steps.grid[word].bottom);
      expect(rule, word).toContain(`--grid-overlay-top: ${top};`);
      expect(rule, word).toContain(`--grid-overlay-bottom: ${bottom};`);
    }
    // The usual one is the token of `app.css`, which All Windows has too.
    const tokens = readFileSync(fileURLToPath(new URL('../../app.css', import.meta.url)), 'utf8');
    const [top, bottom] = rgba(steps.grid.usual.top, steps.grid.usual.bottom);
    expect(tokens).toContain(`--grid-overlay-top: ${top};`);
    expect(tokens).toContain(`--grid-overlay-bottom: ${bottom};`);
  });

  it('has a sheet of glass in the middle for a window, which is not the grid itself, and leaves it when the pointer is outside of it only', () => {
    expect(grid).toMatch(/class=\{\['sheet'/);
    expect(grid).toContain('<Glass ');
    expect(body('onSheet')).toContain('sheet.x');
    expect([...script.matchAll(/!onSheet\(e\)/g)]).toHaveLength(2);
    // Nothing is made for a grid over the whole display, and the pictures are made before it is first shown.
    expect(script).toContain('lens.prewarm(');
    const forced = /@media \(forced-colors: active\) \{([\s\S]*?\n {2}\})/.exec(style)?.[1] ?? '';
    expect(forced).toContain('.sheet.liquid');
  });

  it('fetches the piece of liquid glass only for a sheet in a window that has it, and loads no glass for a grid over the whole display', () => {
    // No static import of the piece or of its lenses: a static one is in the page of every grid, 21 KB of script and 2 KB of style that are never drawn.
    expect(script).not.toMatch(/import (?!type)[^;]*lib\/glass\/(Liquid|lens)/);
    expect(script).toContain("import type Liquid from '../../lib/glass/Liquid.svelte'");
    expect(body('loadGlass')).toContain("import('../../lib/glass/Liquid.svelte')");
    expect(body('loadGlass')).toContain("import('../../lib/glass/lens')");
    // Once, at the start when the settings say window and liquid, and when a showing turns out to be liquid; the sheet is there before the window is.
    expect(script).toContain("s?.settings.appGrid.frame === 'window' && s.settings.appearance.material === 'liquid') void loadGlass()");
    expect(script).toMatch(/\$effect\(\(\) => \{\s*if \(liquid\) void loadGlass\(\);/);
    expect(script).toMatch(/if \(liquid\) \{\s*await loadGlass\(\);\s*await tick\(\);\s*await sheetGlass\?\.ready\(100\);/);
    expect(grid).toMatch(/\{#if Glass\}\s*<Glass /);
  });

  it('shows the names that were turned off when the icon is pointed at or picked, and has them for a screen reader always', () => {
    const board = files['Board.svelte'];
    expect(board).toContain("class={['board', { bare: !shape.names }]}");
    expect(board).toMatch(/\.bare \.name \{\s*opacity: 0;/);
    expect(board).toContain('.bare .place:hover .name');
    expect(board).toContain('.bare .place.selected .name');
    // Hidden with opacity, not with display: it is still in the tree that a screen reader reads.
    expect(board.slice(board.indexOf('.bare .name'), board.indexOf('.bare .name') + 120)).not.toContain('display');
  });
});
