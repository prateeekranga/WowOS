// What the Settings window promises, pinned by reading the files it is made of (the frame, the parts, the pages and the drawings): there is
// no screen in these tests, and some promises are about what a stylesheet or a piece of markup says. What a row does with a state is tried
// by drawing it in `parts/parts.test.ts` and `lib/settings/places.test.ts`. A change that drops a promise fails here and says which. A file
// that moved fails too: `component` throws for a path that is not there, and the list below is checked against the folder.

import { describe, expect, it } from 'vitest';
import { t } from '../../lib/strings';
import '../../lib/strings/settings';
import { settingsEn } from '../../lib/strings/en/settings';
import { placeOf } from '../../lib/settings/places';
import { component, svelteFilesBelow } from '../../lib/settings/source';

const dir = 'surfaces/settings';
const names = {
  frame: ['Settings', 'Welcome'],
  parts: ['Row', 'Group', 'Aside', 'Toggle', 'Segments', 'Select', 'Slide', 'TextField', 'OpenButton', 'Cards', 'Swatches', 'Arrange', 'Find', 'Found', 'Foot', 'InPlace', 'TaskbarNote'],
  pages: ['General', 'Appearance', 'Wallpaper', 'Bar', 'Dock', 'Search', 'Grid', 'Hub', 'Corners', 'Shortcuts', 'About'],
  art: ['CornerMap', 'Mini', 'MiniFilters', 'WallNow', 'WallPicture', 'WallSave', 'HubPicture', 'DockSample', 'GridPicture', 'BarPicture', 'SearchPicture'],
};
const paths = [
  ...names.frame.map((name) => `${dir}/${name}.svelte`),
  ...names.parts.map((name) => `${dir}/parts/${name}.svelte`),
  ...names.pages.map((name) => `${dir}/pages/${name}.svelte`),
  ...names.art.map((name) => `${dir}/art/${name}.svelte`),
];
const files = Object.fromEntries(paths.map((path) => [path.slice(dir.length + 1), component(path)]));
const file = (name: string) => files[name]!;
const frame = file('Settings.svelte');
const everything = Object.entries(files);

describe('the files of the window', () => {
  it('are all there, and no file of the folder is left out of these tests', () => {
    const there = svelteFilesBelow(dir);
    for (const path of paths) expect(there).toContain(path);
    expect(there.filter((path) => !paths.includes(path))).toEqual([]);
  });

  it('have a page for every tab that is drawn, by the name of its id', () => {
    for (const name of names.pages) expect(file(`pages/${name}.svelte`).markup.length).toBeGreaterThan(20);
  });
});

describe('a control that has the keyboard is never behind something', () => {
  it('draws no box that stays where it is while the page scrolls (sticky or fixed) in the frame, a page, a part or a picture', () => {
    for (const [name, one] of everything) expect(one.style, name).not.toMatch(/position:\s*(sticky|fixed)/);
  });

  it('has no scroll box inside the scroll box of the page, which would hide a focused control at its own edge', () => {
    // The welcome is no page: it stands in place of the tabs and the page, so its scroll box is the only one there is.
    expect(frame.markup).toMatch(/\{#if welcome && Welcome\}\s*\{#if s\}<Welcome [^>]*\/>\{\/if\}\s*\{:else\}/);
    for (const [name, one] of everything) {
      if (name === 'Settings.svelte' || name === 'Welcome.svelte') continue;
      expect(one.style, name).not.toMatch(/overflow(-y)?:\s*(auto|scroll)/);
    }
  });
});

describe('the index of the find field', () => {
  it('is fetched when the field first gets the keyboard, and is not imported by the frame at the start of the window', () => {
    expect(frame.script).not.toMatch(/^\s*import\s[^;]*settings\/find'/m);
    expect(frame.script).toMatch(/import\('\.\.\/\.\.\/lib\/settings\/find'\)/);
    expect(frame.markup).toMatch(/onfocus=\{learnFinder\}/);
    expect(file('parts/Find.svelte').markup).toMatch(/\{onfocus\}/);
  });
});

describe('forced colours (Windows contrast themes)', () => {
  // The frame and the parts that draw something of their own have a block in system colours.
  const own = [
    'Settings.svelte',
    'Welcome.svelte',
    'art/CornerMap.svelte',
    ...['Segments', 'Select', 'TextField', 'OpenButton', 'Cards', 'Swatches', 'Arrange', 'Find', 'Found', 'Foot', 'InPlace'].map((name) => `parts/${name}.svelte`),
  ];

  for (const name of own) {
    it(`${name} has a block of its own, in system colours`, () => {
      const block = file(name).forced;
      expect(block.length).toBeGreaterThan(100);
      expect(block).toMatch(/Highlight/);
      expect(block).toMatch(/CanvasText|ButtonText/);
    });
  }

  it('every file that draws a shadow or a fill has a block, since a contrast theme drops both', () => {
    for (const [name, one] of everything) {
      if (/box-shadow|background/.test(one.style)) expect(one.forced, name).not.toBe('');
    }
  });

  it('is never switched off for a whole page', () => {
    // Inherited: on html, body or a root it would undo the adjustment for everything below.
    for (const [name, one] of everything) {
      expect(one.style, name).not.toMatch(/(^|\n)\s*(html|body|:root|\.window|main|section)\s*\{[^}]*forced-color-adjust/);
    }
  });

  it('keeps the keyboard ring of a button that has its own outline', () => {
    // An outline written for the edge of a control beats the shared ring, so each has to restate it.
    expect(file('parts/OpenButton.svelte').forced).toMatch(/\.push:focus-visible\s*\{[^}]*3px solid Highlight/);
    expect(file('parts/InPlace.svelte').forced).toMatch(/\.push:focus-visible\s*\{[^}]*3px solid Highlight/);
    expect(frame.forced).toMatch(/\.tab:focus-visible\s*\{[^}]*3px solid Highlight/);
  });

  it('keeps the colours of what is the thing chosen: a picture, a sample of colour, the Windows accent', () => {
    expect(file('parts/Cards.svelte').forced).toMatch(/\.picture\s*\{[^}]*forced-color-adjust:\s*none/);
    expect(file('parts/Swatches.svelte').forced).toMatch(/\.disc\s*\{[^}]*forced-color-adjust:\s*none/);
    expect(file('pages/Appearance.svelte').forced).toMatch(/\.swatch\s*\{[^}]*forced-color-adjust:\s*none/);
    expect(file('pages/Wallpaper.svelte').forced).toMatch(/\.pie\s*\{[^}]*forced-color-adjust:\s*none/);
    expect(file('art/WallPicture.svelte').forced).toMatch(/forced-color-adjust:\s*none/);
    expect(file('art/HubPicture.svelte').forced).toMatch(/svg\s*\{[^}]*forced-color-adjust:\s*none/);
  });

  it('keeps a list that is switched off readable: full strength, and the names in GrayText', () => {
    expect(file('pages/Appearance.svelte').forced).toMatch(/\.steps:disabled\s*\{[^}]*opacity:\s*1/);
    expect(file('pages/Appearance.svelte').forced).toMatch(/\.steps:disabled :global\(\.name\)\s*\{[^}]*GrayText/);
    expect(file('pages/Hub.svelte').forced).toMatch(/\.quick:disabled :global\(\.lines\)\s*\{[^}]*opacity:\s*1/);
    expect(file('pages/Hub.svelte').forced).toMatch(/\.quick:disabled :global\(\.name\),[^{]*\{[^}]*GrayText/);
  });

  it('keeps a row that is dimmed readable too: the control at full strength and in GrayText, and the reason under the title in the usual colour', () => {
    expect(file('parts/Row.svelte').forced).toMatch(/\.dimmable:disabled\s*\{[^}]*opacity:\s*1[^}]*GrayText/);
    expect(file('parts/Row.svelte').style).not.toMatch(/\.note[^{]*\{[^}]*opacity/);
  });

  it('keeps the keyboard ring of a list and of a line of text, which have an outline of their own', () => {
    for (const name of ['parts/Select.svelte', 'parts/TextField.svelte']) expect(file(name).forced, name).toMatch(/:focus-visible[^{]*\{[^}]*3px solid Highlight/);
  });

  it('draws the line between two rows as a border, which a contrast theme keeps', () => {
    expect(file('parts/Group.svelte').forced).toMatch(/\.row \+ \.row\)\s*\{[^}]*border-top:\s*1px solid CanvasText/);
  });
});

describe('the ring that keeps a control visible in the light scheme', () => {
  it('is drawn from --control-edge, outside the shape, by every part that has an edge', () => {
    for (const name of ['parts/Segments.svelte', 'parts/Select.svelte', 'parts/TextField.svelte', 'parts/Cards.svelte', 'parts/Swatches.svelte', 'parts/Find.svelte']) {
      expect(file(name).style, name).toMatch(/0 0 0 1px var\(--control-edge\)/);
    }
  });

  it('is not a colour written into a file of the window, which would also show in the dark scheme', () => {
    for (const [name, one] of everything) expect(one.style, name).not.toMatch(/--control-edge\s*:/);
  });
});

describe('the accent of Settings', () => {
  it('is the one of the program, from app.css: no file of the window sets its own', () => {
    for (const [name, one] of everything) {
      expect(one.style, name).not.toMatch(/--accent(-fg)?\s*:/);
      expect(one.text, name).not.toMatch(/style:--accent|readableOn/);
    }
  });

  it('is followed by the current tab, its badge and the marks of the chosen card, sample and line', () => {
    expect(frame.style).toMatch(/\.tab\.current\s*\{[^}]*color:\s*var\(--accent-fg\)/);
    expect(frame.style).toMatch(/\.tab\.current \.badge\s*\{[^}]*var\(--accent-fg\)/);
    expect(file('parts/Cards.svelte').style).toMatch(/\.tick\s*\{[^}]*stroke:\s*var\(--accent-fg\)/);
    // On a sample too, whose own colour may be as pale as gold or several at once, and over what the page draws in it.
    expect(file('parts/Swatches.svelte').style).toMatch(/\.tick\s*\{[^}]*position:\s*relative[^}]*background:\s*var\(--accent\)[^}]*stroke:\s*var\(--accent-fg\)/);
    expect(file('parts/Swatches.svelte').style).toMatch(/\.swatch\.on \.disc\s*\{[^}]*var\(--accent\)/);
  });

  it('is not what the keyboard ring is drawn in, which could be as pale as gold', () => {
    expect(frame.style).toMatch(/\.window\s*\{[^}]*--focus:\s*var\(--fg\)/);
  });

  it('leaves the disc of the row Accent color showing the colour Windows has, which is not the one in force once WowOS has its own', () => {
    expect(file('pages/Appearance.svelte').markup).toContain('style:background={s.appearance.windowsAccent}');
    expect(file('pages/Appearance.svelte').markup).not.toContain('style:background={s.appearance.accent}');
  });
});

describe('Settings keeps its promises to assistive technology', () => {
  it('names the buttons that only say Open or Change by their row', () => {
    expect(file('parts/OpenButton.svelte').markup).toContain('aria-labelledby={byItself ? undefined : `${doId(at)} ${rowId(at)}`}');
    const all = Object.values(files)
      .map((one) => one.markup)
      .join('\n');
    for (const at of ['general.windowsSettings', 'windows.accent', 'windows.visualEffects', 'about.welcome', 'about.logs']) {
      expect(all).toContain(`<OpenButton at="${at}"`);
    }
  });

  it('keeps its status containers on the page whether or not they hold anything', () => {
    const where: Record<string, string> = {
      'taskbar-status': 'parts/TaskbarNote.svelte',
      'shortcut-status': 'pages/Search.svelte',
      'overview-status': 'pages/Shortcuts.svelte',
    };
    for (const [id, name] of Object.entries(where)) {
      expect(file(name).markup).toMatch(new RegExp(`<div id="${id}" role="status">\\s*\\{#if`));
    }
  });

  it('gives each radio group one tab stop and arrow keys', () => {
    for (const name of ['parts/Segments.svelte', 'parts/Cards.svelte', 'parts/Swatches.svelte']) {
      expect(file(name).markup, name).toMatch(/tabindex=\{stop === i \? 0 : -1\}/);
      expect(file(name).markup, name).toMatch(/onkeydown=\{(focusOnly \? arrowsFocus : )?arrows\}/);
      expect(file(name).script, name).toMatch(/tabStop\(/);
      expect(file(name).markup, name).not.toMatch(/role="radio"[^>]*tabindex="0"/);
    }
  });

  it('lets the arrow keys of the cards of the styles only move the focus, for a style is a step of twenty settings and a key must not take it', () => {
    expect(file('pages/Appearance.svelte').markup).toMatch(/<Cards[^>]*row="appearance\.styles"[^>]*\bfocusOnly\b/);
    expect(file('parts/Cards.svelte').script).toContain('arrowsFocus');
  });

  it('draws the picture or the sample of a choice hidden from screen readers, which read its name', () => {
    expect(file('parts/Cards.svelte').markup).toMatch(/<span class="picture" aria-hidden="true">/);
    expect(file('parts/Swatches.svelte').markup).toMatch(/aria-hidden="true"/);
  });

  it('has a grip that is a button with its own name, and a status line that is always on the page', () => {
    const arrange = file('parts/Arrange.svelte').markup;
    expect(arrange).toMatch(/<button\s+class="grip"/);
    expect(arrange).toMatch(/aria-label=\{t\('settings\.arrange\.move'/);
    expect(arrange).toContain('<p class="status" role="status">{status}</p>');
    expect(file('parts/Arrange.svelte').script).toMatch(/e\.key === 'ArrowUp'[\s\S]*e\.key === 'ArrowDown'/);
  });

  it('takes away what the status line of a list said when the core refuses the change, since the list is back as it was', () => {
    expect(file('parts/Arrange.svelte').script).toMatch(/const made = await set\(at, next\);[\s\S]*if \(!made\) status = ''/);
  });

  it('takes the focus to the heading after a page is chosen, and not when the window opens', () => {
    expect(frame.markup).toMatch(/<h1 tabindex="-1" bind:this=\{heading\}>/);
    expect(frame.script).toMatch(/function choose\(id: PageId\)[\s\S]*heading\?\.focus/);
    // The page the window was opened on, or told to show, must not steal the focus.
    expect(frame.script).not.toMatch(/settings:\/\/section[\s\S]{0,120}heading/);
  });

  it('names the list of each corner, which stand on the page without words', () => {
    expect(file('art/CornerMap.svelte').markup).toMatch(/aria-label=\{titleOf\(`corners\.\$\{corner\}`\)\}/);
    expect(file('art/CornerMap.svelte').markup).toMatch(/<div class="screen" aria-hidden="true">/);
  });

  it('shows the save failure as an alert, and reports a bar or dock size only when the thumb is let go', () => {
    expect(frame.markup).toMatch(/info\?\.saveFailed\}<p class="problem" role="alert">/);
    expect(file('pages/Bar.svelte').markup).toContain('<Slide at="bar.height" live={false}');
    expect(file('pages/Dock.svelte').markup).toContain('<Slide at="dock.size" live={false}');
    // The largest size only changes the dock's own window: it keeps following the thumb.
    expect(file('pages/Dock.svelte').markup).not.toMatch(/<Slide at="dock\.magnifyScale"[^>]*live=\{false\}/);
  });

  it('says what a failed save means in words that promise nothing the program does not do (U-1)', () => {
    expect(settingsEn['settings.saveFailed']).toContain('could not be saved yet');
    expect(settingsEn['settings.saveFailed']).toContain('keeps trying');
    expect(settingsEn['settings.saveFailed']).toContain('when WowOS closes');
  });
});

describe('Settings reflows', () => {
  it('moves the tabs above the page in a narrow window and lets a row drop its control below its words', () => {
    expect(frame.style).toMatch(/@media \(max-width: 620px\)\s*\{[\s\S]*\.window\s*\{\s*flex-direction: column/);
    expect(file('parts/Row.svelte').style).toMatch(/@media \(max-width: 620px\)\s*\{[\s\S]*\.row\s*\{\s*flex-wrap: wrap/);
  });

  it('lets the tabs drop their icons in a much narrower one', () => {
    expect(frame.style).toMatch(/@media \(max-width: 480px\)\s*\{[\s\S]*\.badge\s*\{\s*display: none/);
  });

  it('lets cards and samples go to the next line when there is no room, with a card at least 112 px wide in a box of 10 to 7', () => {
    expect(file('parts/Cards.svelte').style).toMatch(/grid-template-columns:\s*repeat\(auto-fill,\s*minmax\(112px,\s*1fr\)\)/);
    expect(file('parts/Cards.svelte').style).toMatch(/aspect-ratio:\s*var\(--shape, 10 \/ 7\)/);
    expect(file('parts/Swatches.svelte').style).toMatch(/grid-template-columns:\s*repeat\(auto-fill,/);
  });

  it('lets a Segments row of many words go on to a second line, and never breaks a word of it over two lines in its 24 px', () => {
    const style = file('parts/Segments.svelte').style;
    expect(style).toMatch(/\.segments\s*\{[^}]*flex-wrap:\s*wrap/);
    expect(style).toMatch(/\.segments button\s*\{[^}]*white-space:\s*nowrap/);
    expect(style).toMatch(/\.segments button\s*\{[^}]*flex:\s*none/);
  });
});

describe('what the keyboard does in the window', () => {
  it('closes it with Escape (once the find field is empty) and Ctrl+W, unless something has used the key, by asking `keyDoes`', () => {
    expect(frame.markup).toContain('<svelte:window onkeydown={onKeys} />');
    expect(frame.script).toContain("import { keyDoes } from '../../lib/settings/close';");
    expect(frame.script).toContain("keyDoes(e, query !== '', asking)");
    expect(frame.script).toMatch(/does === 'close'\) \{\s*void bridge\(\)\.invoke\('close_surface', \{ name: 'settings' \}\);/);
  });

  it('answers the question of the taskbar\'s trial with Escape, as Put It Back, while it is up, and asks the core and not the page to do it', () => {
    expect(frame.script).toMatch(/const asking = \$derived\(!searching && current === 'general' && \(info\?\.trialLeft \?\? null\) !== null\);/);
    expect(frame.script).toMatch(/does === 'putBack'\) \{\s*e\.preventDefault\(\);\s*void endTrial\(\);/);
    // Only the page that has the row shows the question; the window knows that page by its name.
    expect(placeOf('general.inPlace')?.page).toBe('general');
  });

  it('counts the seconds of that question from when the core said them, so that a page opened again does not begin at 20 anew', () => {
    expect(file('parts/InPlace.svelte').script).toContain('const end = endOf(session.learnedAt, left);');
  });

  it('takes Ctrl+F to the find field from anywhere in the window, and Escape in the field empties it and keeps the keyboard there', () => {
    expect(frame.script).toMatch(/does === 'find'\) \{\s*e\.preventDefault\(\);\s*field\?\.focus\(\);\s*field\?\.select\(\);/);
    expect(frame.script).toMatch(/does === 'clear'\) \{\s*e\.preventDefault\(\);\s*query = '';\s*field\?\.focus\(\);/);
  });

  it('moves through the results with the arrow keys and opens one with Enter, while the keyboard stays in the field, as in Search', () => {
    expect(frame.script).toMatch(/e\.key === 'ArrowDown'[\s\S]*step\(rows, pick, query, 1\)[\s\S]*e\.key === 'ArrowUp'[\s\S]*step\(rows, pick, query, -1\)[\s\S]*e\.key === 'Enter'/);
    expect(frame.script).toContain('if (composing(e)) return;');
    expect(file('parts/Find.svelte').markup).toMatch(/role="combobox"[\s\S]*aria-activedescendant=\{active\}/);
    expect(file('parts/Found.svelte').markup).toMatch(/role="listbox" aria-label=\{t\('search\.results'\)\}/);
    expect(file('parts/Found.svelte').markup).toMatch(/role="option"[\s\S]*aria-selected=\{i === chosen\}/);
  });

  it('puts a line that is being pulled back with Escape, in the capture phase and using the key up, so that the window stays open', () => {
    const arrange = file('parts/Arrange.svelte').markup;
    expect(arrange).toMatch(/<svelte:window\s+onkeydowncapture=\{\(e\) => \{\s*if \(!drag \|\| e\.key !== 'Escape'\) return;\s*e\.preventDefault\(\);\s*release\(false\);/);
  });

  it('chooses the word of the segment, the card or the sample that was clicked, and no other text', () => {
    expect(file('parts/Segments.svelte').markup).toContain('void set(at, choice.value)');
    expect(file('parts/Cards.svelte').markup).toContain('onclick={() => pick(card.value)}');
    expect(file('parts/Swatches.svelte').markup).toContain('onclick={() => pick(swatch.value)}');
    expect(file('parts/Cards.svelte').script).toContain('void set(at, word)');
    expect(file('parts/Swatches.svelte').script).toContain('void set(at, word)');
  });
});

describe('the find field', () => {
  it('is a search landmark with a name, and a combobox that tells a screen reader what is listed and which line is chosen', () => {
    const markup = file('parts/Find.svelte').markup;
    expect(markup).toContain(`role="search" aria-label={t('settings.find')}`);
    expect(markup).toMatch(/aria-expanded=\{listed\}/);
    expect(markup).toMatch(/aria-controls=\{listed \? 'found' : undefined\}/);
    expect(file('parts/Found.svelte').markup).toContain('id="found" role="listbox"');
  });

  it('says that there are results, and how many, or that there are none, in a status line that is on the page before anything is put into it', () => {
    expect(frame.markup).toMatch(/<div class="sr-only" role="status">\{status\}<\/div>\s*\{#if !s \|\| !Page\}/);
    expect(frame.script).toContain('matchesText(found.length, best ? t(best.place.title) : undefined, searchWords)');
    // The words are Search's: the same text for the same thing, and no second table of them.
    expect(t('settings.find')).toBe('Find a setting');
    expect(t('search.results')).toBe('Results');
    expect(t('search.empty')).toBe('No results');
  });

  it('says in one line what to try when nothing was found, and does not leave the page empty', () => {
    expect(file('parts/Found.svelte').markup).toContain(`<p class="nothing">{t('settings.find.nothing')}</p>`);
    expect(t('settings.find.nothing')).toMatch(/^Nothing matches that\. Try /);
  });

  it('is not a tab stop in its list of results or its clear button, which the arrow keys and Escape make unnecessary', () => {
    expect(file('parts/Found.svelte').markup).toMatch(/role="option"\s+tabindex="-1"/);
    expect(file('parts/Find.svelte').markup).toMatch(/class="clear"\s+tabindex="-1"/);
  });

  it('keeps what the pointer rests on from taking the choice away from the keys, and a press from taking the keyboard from the field', () => {
    expect(file('parts/Found.svelte').markup).toContain('pointerMoved(last, e.clientX, e.clientY)');
    expect(file('parts/Found.svelte').markup).toContain('onmousedown={(e) => e.preventDefault()}');
  });

  it('shows no tab as the current one while results stand in the place of the page', () => {
    expect(frame.script).toContain('const shown = $derived(searching ? null : current);');
    expect(frame.markup).toContain(`aria-current={shown === tab.id ? 'page' : undefined}`);
  });
});

describe('a link to a row', () => {
  it('brings the row to the middle, lights it, and puts the keyboard on its control without letting the page jump', () => {
    const source = component('lib/settings/reveal.ts').text;
    expect(source).toMatch(/scrollIntoView\(\{ block: 'center', behavior: calm \? 'auto' : 'smooth' \}\)/);
    expect(source).toMatch(/focus\(\{ preventScroll: true \}\)/);
    expect(source).toContain('export const LIGHT_MS = 2000;');
  });

  it('goes without gliding while the person wants fewer animations, and takes the mark away at once then', () => {
    expect(frame.script).toContain('reveal(main, heading, way.light, still())');
    expect(file('parts/Row.svelte').style).toMatch(/\.row::before\s*\{[^}]*transition: opacity 0\.5s ease/);
  });

  it('is waited for until the state, and the answer of get_info, are there, but not for ever, and is only shown once', () => {
    expect(frame.script).toMatch(/if \(pending === null \|\| !s \|\| !\(info \|\| infoLate\)\) return;\s*const word = pending;\s*pending = null;/);
    expect(frame.script).toContain('setTimeout(() => (infoLate = true), 800)');
  });

  it('is told to the window by the core while it is open, by the address when it is made, and by a result of the find field', () => {
    expect(frame.script).toContain("b.listen<string>('settings://section', hear)");
    expect(frame.script).toMatch(/function hear\(word: string\)[\s\S]*welcome = null;\s*pending = word;/);
    expect(frame.script).toContain("new URLSearchParams(location.search).get('section')");
    expect(frame.markup).toContain('onopen={(name) => (pending = name)}');
  });

  it('marks a row with the attribute data-lit, which every kind of row draws: the card rows, a list of corners, the heading, and in a contrast theme an outline', () => {
    expect(file('parts/Row.svelte').style).toMatch(/\.row:global\(\[data-lit\]\)::before\s*\{[^}]*opacity: 0\.18/);
    expect(file('parts/Row.svelte').forced).toMatch(/\.row:global\(\[data-lit\]\)\s*\{[^}]*outline: 2px solid Highlight/);
    expect(file('art/CornerMap.svelte').style).toMatch(/select:global\(\[data-lit\]\)/);
    expect(file('art/CornerMap.svelte').forced).toMatch(/select:global\(\[data-lit\]\)\s*\{[^}]*outline: 3px solid Highlight/);
    expect(frame.style).toMatch(/h1:global\(\[data-lit\]\)\s*\{[^}]*box-shadow/);
    expect(frame.forced).toMatch(/h1:global\(\[data-lit\]\)\s*\{[^}]*outline: 2px solid Highlight/);
  });

  it('does not square off the corners of a card with the mark of its first and last row', () => {
    const style = file('parts/Row.svelte').style;
    expect(style).toMatch(/\.row:first-child::before\s*\{\s*border-radius: 10px 10px 0 0/);
    expect(style).toMatch(/\.row:last-child::before\s*\{\s*border-radius: 0 0 10px 10px/);
  });
});

describe('the foot of a page', () => {
  it('has the Reset button, off while everything is as it comes, named by its words and described by what it also does', () => {
    const markup = file('parts/Foot.svelte').markup;
    expect(markup).toMatch(/<button class="push reset"[^>]*disabled=\{settled\}/);
    expect(markup).toContain(`aria-describedby={putsBack ? 'reset-note' : undefined}`);
  });

  it('has a line for Undo that is on the page before anything is put into it, and that says what was reset', () => {
    const markup = file('parts/Foot.svelte').markup;
    expect(markup).toMatch(/<p class="undo" role="status">\s*\{#if taken && !aside\}\s*<span>\{t\(wasReset\(taken\.names, taken\.what\)\)\}<\/span>/);
  });

  it('takes back what the Dock page was asked for by hand (Custom) with the settings of the page, and on no other page', () => {
    const script = file('parts/Foot.svelte').script;
    expect(script).toContain("asked.custom && names.includes('dock.magnify')");
    expect(script).toMatch(/const settled = \$derived\(asItComes\(names, s\.settings\) && !asksCustom\);/);
    expect(script).toMatch(/async function go\(\)[\s\S]*?if \(asksCustom\) asked\.custom = false;[\s\S]*?await reset\(names\)/);
  });

  it('sends the names of its page, and none of those that a reset leaves alone', () => {
    expect(file('parts/Foot.svelte').script).toContain('namesOn(page)');
    expect(file('parts/Foot.svelte').script).toContain('await reset(names)');
  });

  it('puts the keyboard on Undo once the line is there, and back on Reset once Undo has been pressed, for a moment only', () => {
    const script = file('parts/Foot.svelte').script;
    expect(script).toMatch(/const buttons = \{ undo: undoButton, reset: settled \? undefined : resetButton \};\s*const target = next === null \? undefined : buttons\[next\];/);
    expect(script).toContain('setTimeout(() => (next = null), 1500)');
  });

  it('is drawn under the page, and under no page when results stand in its place', () => {
    expect(frame.markup).toMatch(
      /\{:else if searching\}\s*(?:<!--[\s\S]*?-->\s*)?\{#if finder\}\s*<Found[\s\S]*?\/>\s*\{\/if\}\s*\{:else\}\s*<Page \{s\} \{info\} \/>\s*<Foot page=\{current\} \{s\} \{info\} \/>/,
    );
  });
});

describe('the tabs of a window that is too low for them', () => {
  it('scroll in their own column under the field, and keep their height instead of being squeezed', () => {
    expect(frame.style).toMatch(/nav\s*\{[^}]*overflow-y: auto/);
    expect(frame.style).toMatch(/nav\s*\{[^}]*min-height: 0/);
    expect(frame.style).toMatch(/\.tab\s*\{[^}]*flex: none/);
  });

  it('wrap above the page in a narrow window and scroll there when they would take more than half of it, with the field kept in view', () => {
    expect(frame.style).toMatch(/@media \(max-width: 620px\)\s*\{[\s\S]*\.side\s*\{[^}]*max-height: 50%/);
    expect(frame.style).toMatch(/@media \(max-width: 620px\)\s*\{[\s\S]*nav\s*\{[^}]*flex-wrap: wrap/);
  });
});

describe('every row can be found by name', () => {
  it('carries data-at, which is what a link into Settings scrolls to', () => {
    expect(file('parts/Row.svelte').markup).toContain('data-at={at}');
  });
});

describe('the clock', () => {
  it('is drawn with the choice of the person, or with what Windows says while there is none, in the bar and in Settings', () => {
    expect(component('surfaces/bar/Bar.svelte').markup).toContain('hour24Of(cfg.clock24h, s.appearance.region)');
    expect(file('pages/Bar.svelte').markup).toContain('hour24Of(s.settings.bar.clock24h, s.appearance.region)');
  });
});
