// What the dock promises, read from its source: a page cannot be drawn in these tests, so these are the promises that a change must not drop
// without a test saying which one. (They were held in `lib/search/page.test.ts` together with the other pages; the file is read as a whole
// by `component`, which throws for a path that is not there, so a moved file fails here and does not pass by checking nothing.)

import { describe, expect, it } from 'vitest';
import { component, sourceOf } from '../../lib/settings/source';

const page = component('surfaces/dock/Dock.svelte');
const code = page.script;
/** The panel the icons stand on and the mark of an open app are files of their own, which Settings draws too (`art/DockSample.svelte`). */
const shelf = component('surfaces/dock/Shelf.svelte');
const mark = component('surfaces/dock/Mark.svelte');

describe('Dock', () => {
  it('says where an app went after Move Left or Move Right, through a status line that is always on the page', () => {
    expect(page.markup).toMatch(/<div class="sr-only" role="status">\{status\}<\/div>/);
    expect(code).toContain('movedText(');
  });

  it('listens for an app that could not be started, and cleans up when it goes', () => {
    expect(code).toContain("bridge().listen<unknown>('dock://start-failed'");
  });

  it('follows what is dragged here from another program, answers the core, and cleans up when it goes', () => {
    expect(code).toContain("bridge().listen<unknown>('dock://files', onFiles)");
    expect(code).toContain("bridge().listen<unknown>('dock://files-takes'");
    expect(code).toContain("bridge().invoke('files_aim'");
    // The name is put in by the core, which knows it; Windows sets it apart from the other words.
    expect(code).toContain("t('dock.openWith', { name: '%1' })");
  });

  it('asks for a folder that is moved or taken out by its own commands, and not by those for the pins', () => {
    expect(code).toContain("folder ? 'move_dock_folder' : 'move_dock_app'");
    expect(code).toMatch(/folder\s*\? \['remove_dock_folder', \{ id: d\.id \}\]\s*: \['pin_app', \{ id: d\.id, pinned: false \}\]/);
  });

  it('draws the magnification that stays inside the screen, and keeps the window as high as the one that was asked for', () => {
    expect(code).toContain('const wished = $derived(dockGeometry({ ...cfg, size }, edge, LEAST_FITTED));');
    expect(code).toContain('{ ...wished, maxScale: fittingScale(separators, wished, lengthOf(win)) }');
  });

  it('says of the icons that open a panel that they do: the folders that list their newest files, and the date', () => {
    expect(page.markup).toContain("aria-haspopup={listsFiles(item) || item.kind === 'today' ? 'dialog' : undefined}");
  });

  it('opens menus and the newest files beside the icons as they will be, and not as they are while they still grow', () => {
    expect(code).toContain('openNewest(item.id, besideIcon(index))');
    expect(code).toMatch(/index >= 0 \? besideIcon\(index\) :/);
    expect(code).toMatch(/const grown = \(\) => layoutDock\(separators, geo, engaged \? pointer : null, 1\)\.slots;/);
  });
});

describe('Dock keeps still for a person who asked for less movement', () => {
  it('asks lib/taste, which knows both what Windows says and what WowOS was asked, and not the browser itself', () => {
    expect(code).toContain("import { still as keepStill } from '../../lib/taste.svelte'");
    expect(code).toContain('keepStill()');
    expect(code).not.toContain('prefersReducedMotion');
  });

  it('does not play the shake, the launch bounce or the call for attention, for the media query and for the mark of the root alike', () => {
    expect(page.style).toMatch(/prefers-reduced-motion[\s\S]*\.shake[\s\S]*animation: none/);
    expect(page.style).toMatch(/:global\(html\[data-still\]\) \.lift\.shake[\s\S]*animation: none/);
  });
});

describe('the menu of the dock', () => {
  it('opens the Dock page of Settings from Dock Settings, by the action that names it', () => {
    const menus = sourceOf('surfaces/dock/menus.ts');
    expect(menus).toMatch(/case 'dock-settings'[\s\S]*?run_action[\s\S]*?id: 'settings:dock'/);
  });
});

/** The text of the function that begins with `head` in a script, up to the closing brace that stands at the same indent as its first line. */
function bodyOf(script: string, head: string): string {
  const at = script.indexOf(head);
  expect(at, `${head} is in the script`).toBeGreaterThanOrEqual(0);
  const lineStart = script.lastIndexOf('\n', at) + 1;
  const indent = script.slice(lineStart, at).match(/^\s*/)![0];
  const end = script.indexOf(`\n${indent}}`, at);
  return script.slice(at, end + 1 + indent.length + 1);
}

/** The rules of the stylesheet inside `@media not (forced-colors: active)` blocks, as one text. */
function notForced(css: string): string {
  const out: string[] = [];
  for (const start of css.matchAll(/@media not \(forced-colors: active\)\s*\{/g)) {
    let depth = 1;
    let i = start.index + start[0].length;
    for (; i < css.length && depth > 0; i++) depth += css[i] === '{' ? 1 : css[i] === '}' ? -1 : 0;
    out.push(css.slice(start.index + start[0].length, i - 1));
  }
  return out.join('\n');
}

describe('the dock draws what the strip says and nothing else', () => {
  it('holds the strip that came until its picture is decoded, and draws the one it holds', () => {
    expect(code).toContain("import { holdStrip, lookOf, tintStyle } from '../../lib/glass/strip'");
    expect(code).toMatch(/const stripHold = holdStrip\(firstStrip, \(strip\) => \(shown = strip\)\)/);
    expect(code).toContain('$effect(() => stripHold.give(glass))');
    expect(code).toContain('$effect(() => () => stripHold.stop())');
    expect(code).toContain("const look = $derived(lookOf(shown, 'shelf'))");
    expect(page.markup).not.toMatch(/glass\.(image|scheme|material|step|solid)/);
  });

  it('carries the scheme, the material, the step and the tints of that one strip on its root', () => {
    expect(page.markup).toContain('data-scheme={look.pane.scheme}');
    expect(page.markup).toContain('data-material={look.pane.material}');
    expect(page.markup).toContain('data-glass={look.pane.step}');
    expect(page.markup).toContain('style={tintStyle(look.pane)}');
    expect(page.markup).toContain("style:--strip={look.image && !look.sheet ? `url(\"${look.image}\")` : 'none'}");
  });

  it('draws the shelf with the part that Settings draws too, and has the sheet of liquid glass as the only thing in it, put where the shelf is by hand', () => {
    expect(page.markup).toContain('<Shelf kind={cfg.shelf} {edge} {look} radius={geo.radius} frame={{ width, height }} {settled} bind:el={shelf} bind:this={sheet} />');
    expect(shelf.markup).toContain("class={['shelf', { upright, settled, blurred, solid: look.solid, sheet: look.sheet }]}");
    expect(shelf.markup).toContain('bind:this={el}');
    expect(shelf.markup).toMatch(
      /<Liquid pane=\{look\.pane\} surface="shelf" image=\{look\.image\} \{radius\} \{frame\} manual bind:this=\{liquid\} \/>/,
    );
    // A sample on a page of Settings has no strip and no window: it blurs what is behind it itself, and draws no sheet.
    expect(shelf.markup).toContain("{#if kind !== 'none' && !blurred}");
  });

  it('puts the sheet in place from `drawShelf`, which every drawing of the dock goes through, also the drag', () => {
    expect(bodyOf(code, 'function drawShelf(')).toContain('laySheet(from, length);');
    expect(bodyOf(code, 'function draw()')).toContain('drawShelf(layout, snap);');
    expect(bodyOf(code, 'function drawDrag(')).toContain('drawShelf(rest, snap);');
  });

  it('asks for no layout, makes no filter and decodes no picture while the icons move: numbers from the style just written', () => {
    const lay = bodyOf(code, 'function laySheet(');
    expect(lay).toContain('const box = shelfBox(win, from, length, geo.edge, geo.shelfHeight);');
    expect(lay).toContain('sheet.size(box.width, box.height);');
    expect(lay).toContain('sheet.place(box.x, box.y);');
    // While the dock is settled a CSS transition may be moving the shelf, and the box is read once instead.
    expect(lay).toContain('if (settled || sliding) return sheet.measure();');
    const loop = [bodyOf(code, 'function frame('), bodyOf(code, 'function draw()'), bodyOf(code, 'function drawShelf('), lay, bodyOf(code, 'function drawDrag(')].join('\n');
    expect(loop).not.toMatch(/getBoundingClientRect|offsetWidth|offsetHeight|getComputedStyle|new Image|decode\(|createElement|toDataURL|lens\(/);
  });

  it('reads the box of the shelf, and does not work it out, for as long as the dock slides, whatever else moves it at that time', () => {
    const effect = /\$effect\(\(\) => \{\s*void away;[\s\S]*?\n  \}\);/.exec(code)![0];
    expect(effect).toContain('sliding = true;');
    expect(effect).toContain('slidingTimer = setTimeout(() => (sliding = false), SLIDE_MS);');
    // Longer than the slow one of the two slides, so that the flag never ends under a transition that still runs.
    expect(code).toContain('const SLIDE_MS = 400;');
    expect(page.style).toMatch(/transition: inset 0\.3s/);
  });

  it('draws the shelf of liquid glass with the sheet, and no picture, shadow or pinned background of its own', () => {
    const rules = notForced(shelf.style);
    expect(rules).toMatch(/\.shelf\.sheet\s*\{\s*isolation: isolate;\s*background-image: none;\s*box-shadow: none;\s*backdrop-filter: none;\s*\}/);
    // The pinned picture of the frosted shelf is still there as it was.
    expect(shelf.style).toMatch(/background-attachment: scroll, scroll, fixed;/);
    expect(shelf.style).toMatch(/\.shelf\s*\{[^}]*var\(--glass-tint\), var\(--glass-tint\)[^}]*var\(--strip\)/);
  });
});

describe('the three shapes of the shelf', () => {
  it('is told which of them it is by the root, so that the rules for the icons and the line between them can follow it', () => {
    expect(page.markup).toContain('data-shelf={cfg.shelf}');
    expect(shelf.markup).toContain('data-shelf={kind}');
  });

  it('rounds only the two corners away from the screen’s edge when it is joined to it, whichever edge that is, and reaches one pixel past it', () => {
    expect(shelf.style).toMatch(/\.shelf\[data-shelf='edge'\]\s*\{\s*border-radius: var\(--radius\) var\(--radius\) 0 0;\s*bottom: -1px;/);
    expect(shelf.style).toMatch(/\.shelf\[data-shelf='edge'\]\.upright\s*\{\s*border-radius: 0 var\(--radius\) var\(--radius\) 0;/);
    expect(shelf.style).toMatch(/\.shelf\[data-shelf='edge'\]\[data-edge='right'\]\s*\{\s*border-radius: var\(--radius\) 0 0 var\(--radius\);/);
  });

  it('lets the sheet of liquid glass reach under the edge of the screen at the foot, where the window cuts it off, so that no light runs along the foot', () => {
    expect(shelf.script).toContain('const FOOT = Math.ceil(EDGES.shelf.bevel) + 2;');
    expect(shelf.script).toContain("kind === 'edge' && look.sheet ? FOOT : 0");
    expect(shelf.style).toMatch(/\.under\.foot\s*\{[^}]*inset: 0 0 calc\(-1 \* var\(--foot\)\) 0;/);
  });

  it('has no shelf at all with None, but still a pill of the theme’s own in a contrast theme, where the marks need a ground', () => {
    expect(notForced(shelf.style)).toMatch(/\.shelf\[data-shelf='none'\]\s*\{\s*display: none;/);
    expect(shelf.forced).toMatch(/\.shelf,\s*\.shelf\.solid\s*\{[^}]*background-color: Canvas;[^}]*outline: 1px solid CanvasText;/);
  });

  it('tells the core the same region to take the mouse in all three, so that clicks, magnification and the dock’s menu work as before', () => {
    expect(bodyOf(code, 'function report(')).not.toContain('shelf');
  });
});

describe('the name label and the marks of the dock', () => {
  it('has a ground of its own for the name, the same at every strength, because windows are behind it and no picture', () => {
    const label = /\.label\s*\{[^}]*\}/.exec(page.style)![0];
    expect(label).toContain('background: var(--label-tint);');
    expect(label).not.toContain('--panel-tint');
    expect(page.style).not.toContain('--panel-tint');
  });

  it('gives the mark of a running app and the line between the icons the fine ring of a mark, in the colour that is a token, the accent’s own aside', () => {
    expect(mark.style).toMatch(/i\s*\{[^}]*box-shadow: 0 0 0 1px var\(--ring\);/);
    expect(mark.markup).toContain('style:--ring={ringFor(colour, scheme)}');
    expect(page.style).toMatch(/\.gapline span\s*\{[^}]*box-shadow:\s*0 0 0 1px var\(--mark-ring\),\s*1px 0 0 rgb\(0 0 0 \/ 0\.12\);/);
    expect(page.style).toMatch(/\.upright \.gapline span\s*\{[^}]*box-shadow:\s*0 0 0 1px var\(--mark-ring\),\s*0 1px 0 rgb\(0 0 0 \/ 0\.12\);/);
    for (const ring of page.style.matchAll(/0 0 0 1px ([^,;\s]+)/g)) expect(ring[1]).toBe('var(--mark-ring)');
    for (const ring of mark.style.matchAll(/0 0 0 1px ([^,;\s]+)/g)) expect(ring[1]).toBe('var(--ring)');
  });

  it('draws the mark of a dock with no shelf whole and with one wider ring of its own, wherever an ancestor says there is no shelf', () => {
    expect(mark.markup).toContain('style:--ring-bare={BARE_MARK_RING[colour][scheme]}');
    const bare = notForced(mark.style);
    expect(bare).toMatch(/:global\(\[data-shelf='none'\]\) \.marks\.on\s*\{\s*opacity: 1;/);
    expect(bare).toMatch(/:global\(\[data-shelf='none'\]\) \.marks i\s*\{\s*box-shadow: 0 0 0 1\.5px var\(--ring-bare\);\s*\}/);
    // Several dots keep apart, or the ring of one would touch the next.
    expect(bare).toMatch(/:global\(\[data-shelf='none'\]\) \.marks\s*\{\s*gap: 5px;/);
  });

  it('has the ring on any ground when there is no shelf, by the token of its root, and a quieter colour for the line between the icons', () => {
    expect(page.markup).toContain('style:--mark-ring={bareRing(cfg.shelf, look.pane.scheme)}');
    expect(notForced(page.style)).toMatch(/\.dock\[data-shelf='none'\] \.gapline span\s*\{\s*background: var\(--fg-dim\);/);
  });

  it('draws every mark in the text colour of a contrast theme, without a ring', () => {
    expect(mark.forced).toMatch(/i,\s*\.accent i\s*\{[^}]*background: CanvasText;[^}]*box-shadow: none;/);
  });

  it('keeps the words that the program reads from this file where they were', () => {
    expect(code).toContain('const NOTICE_MS = 5000;');
    expect(page.style).toMatch(/\.dock\.away \{\s*inset: var\(--drop\) 0 calc\(-1 \* var\(--drop\)\) 0;[\s\S]*?inset 0\.24s/);
  });
});

describe('the tile of the date and the clicks', () => {
  it('draws the tile itself, in the day of the computer’s clock, looking at it once a minute and only while the tile is there', () => {
    expect(page.markup).toContain('<Today {day} />');
    expect(code).toContain("cfg.items.today === 'off' ? undefined : watchDay((now) => (day = now))");
    expect(code).toContain('shownItems(s.dock, cfg, day.full)');
  });

  it('opens the Today panel beside the tile, and sends no id for it to the core when something is dragged over it', () => {
    expect(code).toContain("openPanel({ kind: 'today' }, besideIcon(index))");
    expect(bodyOf(code, 'function tellAim(')).toMatch(/today/);
  });

  it('lets the middle button start a new window or close the window, as chosen, only where it was pressed and let go, and not while an icon is held', () => {
    expect(page.markup).toContain('onauxclick={onAuxClick}');
    const aux = bodyOf(code, 'function onAuxClick(');
    expect(aux).toContain("e.button !== 1 || cfg.middleClick === 'none' || drag || held || menuOpen");
    expect(aux).toMatch(/launch_app/);
    expect(aux).toMatch(/quit_app/);
    expect(aux).toMatch(/force: false/);
    // The browser would scroll or paste with the middle button.
    expect(bodyOf(code, 'function onMouseDown(')).toContain('preventDefault');
  });

  it('shows the list of windows for an app with two or more when that is the choice, and brings the app forward otherwise', () => {
    expect(code).toContain("cfg.severalWindows === 'choose'");
    expect(code).toContain("'show_windows'");
    expect(code).toContain('firstClickOf(');
  });
});
