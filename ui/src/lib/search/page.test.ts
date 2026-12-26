// What the pages built on the search for files promise, read from their source: every visible or spoken word is a string key, a name from
// another program is drawn isolated, and the Search window keeps its promises. A page cannot be drawn in these tests, so these are the
// promises that a change must not drop without a test saying which one. The promises of the dock are in `surfaces/dock/page.test.ts`, those of
// the Settings window in `surfaces/settings/settings.test.ts`.

import { describe, expect, it } from 'vitest';
import { en } from '../strings/en';
import { component, svelteFilesBelow } from '../settings/source';
import { SEARCH_PAD } from './box';

/** Every page of every surface: a surface that is added, or a file that is moved, is read without anyone having to remember this list. */
const surfaces = svelteFilesBelow('surfaces');
const search = component('surfaces/search/Search.svelte');
const script = (page: { script: string }) => page.script;
const style = (page: { style: string }) => page.style;
const markup = (page: { markup: string }) => page.markup;

/** The words of three letters or more that a page draws or says without a string key: text between tags, and the attributes read aloud. */
function ownWords(source: string): string[] {
  // Every expression in braces (they hold the keys, and arrows with a `>` in them) becomes one mark, innermost first.
  let drawn = source;
  for (let before = ''; before !== drawn; ) {
    before = drawn;
    drawn = drawn.replace(/\{[^{}]*\}/g, '\u0001');
  }
  const text = [...drawn.matchAll(/>([^<>]*)(?=<)/g)].map((m) => m[1]!.trim());
  const attributes = [...drawn.matchAll(/\s(?:aria-label|aria-description|title|placeholder|alt)="([^"]*)"/g)].map((m) => m[1]!);
  return [...text, ...attributes].filter((s) => /[A-Za-z]{3,}/.test(s));
}

describe('the words of the pages', () => {
  it('finds a word that is not a string key, so that the test below can fail', () => {
    expect(ownWords('<div class="note">Files</div>')).toEqual(['Files']);
    expect(ownWords('<div role="option" aria-label="Show in folder">{t(key)}</div>')).toEqual(['Show in folder']);
    expect(ownWords('<span title="Path">{t(key)} {name}</span>')).toEqual(['Path']);
    expect(ownWords('<p>{count} results</p>').map((s) => s.replace(/\u0001/g, '').trim())).toEqual(['results']);
    expect(ownWords('<div class="note" aria-hidden="true">{t(key)}</div><span>{a} | {b}</span>')).toEqual([]);
    expect(ownWords('<div onclick={(e) => run(e, { a: 1 })} aria-label={t(key)}>{t(key, { n: 1 })}</div>')).toEqual([]);
  });

  it('reads every file below surfaces/, and the ones that matter are among them', () => {
    // A file that is moved or renamed must fail here, and a folder that went missing must not leave nothing to check.
    for (const name of ['search/Search.svelte', 'dock/Dock.svelte', 'bar/Bar.svelte', 'settings/Settings.svelte', 'grid/Grid.svelte', 'stage/Stage.svelte']) {
      expect(surfaces).toContain(`surfaces/${name}`);
    }
    for (const path of apart) expect(surfaces).toContain(path);
    expect(surfaces.length).toBeGreaterThan(30);
  });

  // The browser preview is the one file that draws words of its own: the names on the frames of its stand-in desktop. It is not part of the
  // program that is installed, and no person reads it as an interface.
  const apart = ['surfaces/stage/Stage.svelte'];

  for (const path of surfaces.filter((one) => !apart.includes(one))) {
    it(`${path} has no English text of its own in what it draws`, () => {
      expect(ownWords(markup(component(path)))).toEqual([]);
    });
  }

  it('has a sentence for every note the finder can give, and for each way of opening that fails', () => {
    for (const note of ['unavailable', 'slow', 'failed', 'busy'] as const) expect(en[`search.files.note.${note}`].length).toBeGreaterThan(10);
    expect(en['search.files.gone'].length).toBeGreaterThan(10);
    expect(en['search.files.failed'].length).toBeGreaterThan(10);
  });
});

describe('Search', () => {
  const page = search;
  const code = script(page);
  const drawn = markup(page);

  it('draws the name and the folder of a file isolated, so that nothing in them can turn the text round them', () => {
    expect(drawn).toMatch(/class="title" dir="auto"><bdi>\{titleOf\(result\)\}<\/bdi>/);
    expect(drawn).toMatch(/class="place" dir="auto"><bdi>\{plain\(result\.file\.place\)\}<\/bdi>/);
  });

  it('gives a file option its own spoken name, its keys, and the full path as the tooltip', () => {
    expect(drawn).toContain("aria-label={result.kind === 'file' ? spokenOf(result) : undefined}");
    // Only where Ctrl+Enter does something else than Enter, and the same for the hint at the right of the row.
    expect(drawn).toContain("aria-keyshortcuts={result.file ? (canReveal(result.file) ? 'Control+Enter Control+Space' : 'Control+Space') : undefined}");
    expect(drawn).toContain('i === chosen && canReveal(result.file)');
    expect(drawn).toContain('title={result.file ? plain(result.file.path) : undefined}');
  });

  it('keeps the heading and the line about the search out of the list a screen reader walks, and says them in the status line', () => {
    expect(drawn).toMatch(/class="heading" aria-hidden="true"/);
    expect(drawn).toMatch(/class="note" aria-hidden="true"/);
    expect(code).toContain('noteWords');
  });

  it('chooses by the key of the row, and lets the pointer choose only when it moved', () => {
    expect(drawn).toContain('aria-activedescendant={results[chosen] ?');
    expect(code).toContain('chosenIndex(results, pick, query)');
    expect(drawn).toContain('pointerMoved(lastPointer, e.clientX, e.clientY)');
  });

  it('runs a row on a click only through the check that the row had not just come there, and leaves the keyboard in the field', () => {
    expect(drawn).toContain('onclick={(e) => onClick(e, result, i)}');
    expect(code).toMatch(/if \(meant\(i, shift, e\.timeStamp\)\) \{\s*keepSecondClick\(e\);\s*void run\(result\);\s*\} else \{/);
    expect(drawn).toMatch(/onmousedown=\{\(e\) => \{\s*(?:\/\/[^\n]*\n\s*)?e\.preventDefault\(\);/);
  });

  it('has the preview go along with the chosen file, and go first on Escape', () => {
    expect(code).toMatch(/if \(run\?\.do === 'file'\) look\.follow\(run\.set, run\.row\);\s*else look\.close\(\);/);
    const escape = /e\.key === 'Escape'\) \{[\s\S]*?\n    \}/.exec(code)![0];
    expect(escape).toMatch(/if \(look\.open\) look\.close\(\);\s*else if \(query !== ''\) query = '';\s*else dismiss\(\);/);
    // Beside a preview the pointer chooses no row by moving, and the small button is not one more thing in the list of a screen reader.
    expect(drawn).toContain('!look.open && pointerMoved(');
    expect(drawn).toMatch(/class="eye"\s+tabindex="-1"\s+aria-hidden="true"/);
    expect(drawn).toContain('role="status">{look.said}<');
  });

  it('takes an answer only through the check of its request number and its text, and asks no sooner than the pause', () => {
    expect(code).toContain("b.listen<unknown>('search://files'");
    expect(code).toContain('answered(feed, payload, query)');
    expect(code).toContain('ASK_DELAY');
  });

  it('reads the setting so that a core that does not send it yet means on', () => {
    expect(code).toContain('settings.search.files !== false');
  });

  it('asks the core to show a file in its folder for Ctrl+Enter, and for nothing else', () => {
    expect(code).toMatch(/run\(results\[chosen\], e\.ctrlKey\)/);
  });

  it('says what Ctrl+Enter does only where there is room for it beside the name: a narrow list has the kind of the file there, as every other row', () => {
    expect(markup(page)).toMatch(/<span class="hint">\{t\('search\.files\.revealHint'\)\}<\/span>\{\/if\}\s*<bdi>\{kindWords\(result\.file\)\}<\/bdi>/);
    // The list is what is measured, and one of the two is shown.
    expect(style(page)).toMatch(/\.results \{[^}]*container-type: inline-size;/);
    expect(style(page)).toMatch(/\.hint \+ bdi \{\s*display: none;\s*\}\s*@container \(max-width: 520px\) \{\s*\.hint \{\s*display: none;\s*\}\s*\.hint \+ bdi \{\s*display: inline;\s*\}\s*\}/);
    // The keys are said to a screen reader in either case.
    expect(markup(page)).toContain("aria-keyshortcuts={result.file ? (canReveal(result.file) ? 'Control+Enter Control+Space' : 'Control+Space') : undefined}");
  });

  it('has a colour of its own for a chosen file row in the high contrast theme', () => {
    const forced = /@media \(forced-colors: active\)[^{]*\{([\s\S]*?\n {2}\})/.exec(style(page))?.[1] ?? '';
    expect(forced).toContain('.row.chosen');
  });
});

describe('Search by its settings', () => {
  const code = script(search);
  const drawn = markup(search);
  const css = style(search);
  const pane = component('surfaces/search/Pane.svelte');

  it('takes its size, rows and type from the settings through variables, with the usual ones standing where the page always drew', () => {
    for (const name of ['--field', '--row', '--list', '--beside', '--input', '--title', '--aside', '--kind', '--sum', '--picture', '--symbol']) expect(drawn).toContain(`style:${name}=`);
    // A number of the old page left in the style would make one size the only one.
    expect(css).not.toMatch(/height:\s*(?:56|44)px/);
    expect(css).not.toMatch(/max-height:[^;]*452px/);
    expect(code).toContain('rowsInView - SPARE_ROWS');
  });

  it('cuts the list to whole rows where the display ends or the dock lies, from what the core says of the dock, and shows what was asked for where nothing is in the way', () => {
    expect(code).toContain('listHeight({ rows: rowsInView, row: size.row, field: size.field, windowHeight: innerHeight.current ?? null, dockTop: dockTopOf(dock) }, line)');
    expect(code).toContain('dock = info.dock ?? null;');
    expect(drawn).toContain('style:--list="{listHigh}px"');
    expect(css).toMatch(/\.results\s*\{[^}]*max-height: min\(var\(--list\), calc\(100vh - var\(--field\) - var\(--pad\) \* 2\)\)/);
    expect(css).toMatch(/\.body\.preview\s*\{[^}]*height: min\(var\(--list\), calc\(100vh - var\(--field\) - var\(--pad\) \* 2\)\)/);
  });

  it('keeps the room round the box that the core cuts the window with, as a number that the test of the shadow reads', () => {
    expect(Number(/const PAD = (\d+);/.exec(code)?.[1])).toBe(SEARCH_PAD);
  });

  it('hands the switches of the kinds, what is used and the wallpaper to the search, and nothing else of the settings', () => {
    expect(code).toContain('kinds: { windows: search.windows, pages: search.pages, actions: search.actions, answers: search.answers, web: search.web }');
    expect(code).toContain('used: learning ? used : []');
    expect(code).toContain("drawn: s.settings.wallpaper.source === 'drawn'");
  });

  it('tells the core what was run only while learning is on, only by its key, before the row is run, and never what was typed', () => {
    expect(code).toMatch(/function learn\(result: Result\) \{\s*const what = learning \? whatOf\(result\) : null;\s*if \(what !== null\) bridge\(\)\.invoke\('note_used', \{ what \}\)/);
    expect(code).toMatch(/const how = result\.run;\s*learn\(result\);\s*try \{/);
    expect(code).not.toMatch(/note_used[^)]*query/);
  });

  it('asks for the look at a file only for the chosen file row with the pane there, rests before it asks, and forgets all when put away', () => {
    expect(code).toMatch(/const next = row && how\?\.do === 'file' \? \{ key: row\.key, set: how\.set, row: how\.row \} : null;\s*untrack\(\(\) => peeker\.follow\(next\)\);/);
    expect(code).toContain("bridge().invoke<Peek>('peek_file', { set, row })");
    expect(code.match(/peeker\.clear\(\)/g)?.length).toBe(3);
    // A look that was asked for another row is not drawn for this one.
    expect(code).toContain('peeker.at === row.key ? peeker.look');
  });

  it('draws the pane only for the look that asks for it, beside the list, and a line to say what to do while no row is chosen', () => {
    expect(drawn).toContain('{#if beside}');
    expect(drawn).toContain('<Beside {view} ratio={pixelRatio.current || 1} />');
    expect(drawn).toContain("{t('search.pane.empty')}");
    expect(css).toMatch(/\.body\.preview\s*\{[^}]*grid-template-columns: minmax\(0, 1fr\) var\(--beside\)/);
  });

  it('says No results, when nothing answers and the web row is off, only once the files have answered, and keeps its place meanwhile so that the box does not jump', () => {
    expect(code).toContain('const bare = $derived(query.trim() !== \'\' && results.length === 0);');
    expect(code).toContain('const waiting = $derived(awaiting(feed, query, filesOn));');
    expect(drawn).toMatch(/\{:else if bare\}\s*<div class="none" aria-hidden="true">\s*\{#if !waiting\}\s*\{t\('search\.empty'\)\}/);
    expect(css).toMatch(/\.none\s*\{[^}]*min-height:/);
    // A command that the core refused is no answer to wait for.
    expect(code).toMatch(/console\.warn\('find_files', error\);\s*feed = refused\(feed, request\.ask\);/);
  });

  it('has the pane as a region with a name, not a live one, drawing words and names from outside isolated, with a block for contrast themes', () => {
    expect(markup(pane)).toContain("role=\"region\" aria-label={t('search.pane.label')}");
    expect(markup(pane)).not.toMatch(/aria-live|role="status"/);
    expect(markup(pane)).toMatch(/class="name" dir="auto"><bdi>\{view\.title\}<\/bdi>/);
    expect(style(pane)).toMatch(/@media \(forced-colors: active\)/);
  });

  it('puts a heading over what is opened often, which a screen reader does not walk, and says the count in the status line', () => {
    expect(drawn).toMatch(/\{#if i === 0 && oftenShown\}\s*<div class="heading" aria-hidden="true">\{t\('search\.often\.heading'\)\}<\/div>/);
    expect(code).toContain("'search.often.count.one'");
  });

  it('leaves closing Search to the core for a row that opens Settings, which takes its place, and loads the index of settings once and without waiting', () => {
    expect(code).toContain("how.id !== 'open-settings' && how.id !== 'open-grid' && !how.id.startsWith('settings:')");
    expect(code).toMatch(/if \(indexAsked \|\| query\.trim\(\)\.length < LEAST_TEXT\) return;\s*indexAsked = true;/);
    expect(code).toContain('settings: finder ? finder(query, s, about) : []');
    // The index is asked for in a chunk of its own: no static import of the Settings window's code or texts.
    expect(code).not.toMatch(/from '[./]*\/(?:lib\/)?settings\//);
    expect(code).not.toContain('strings/settings');
  });
});
