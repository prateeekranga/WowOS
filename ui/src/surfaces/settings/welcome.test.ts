// The welcome, which shows once at the first start: drawn for each step with `svelte/server` (no screen, no `$effect`), and the promises that
// only the source can show (what Escape and the buttons do, how the frame shows and ends it). How it looks and moves is seen in a browser
// (`?surface=settings&section=welcome`, and `&step=3` for the third step); this holds what it says, what it leaves out and what it does.

import { readFileSync } from 'node:fs';
import { render } from 'svelte/server';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState } from '../../lib/mock/data';
import { findPlaces } from '../../lib/settings/find';
import { noteOf, placeOf } from '../../lib/settings/places';
import { component } from '../../lib/settings/source';
import { shell } from '../../lib/state.svelte';
import { t } from '../../lib/strings';
import '../../lib/strings/settings';
import { settingsEn } from '../../lib/strings/en/settings';
import type { AppInfo, ShellState, ShortcutState } from '../../lib/types';
import Welcome from './Welcome.svelte';

const welcome = component('surfaces/settings/Welcome.svelte');
const frame = component('surfaces/settings/Settings.svelte');
const about = component('surfaces/settings/pages/About.svelte');

const info = (shortcut: ShortcutState = 'on', overviewShortcut: ShortcutState = 'on'): AppInfo => ({
  version: '0.2.0',
  safe: false,
  mode: 'full',
  taskbar: 'hidden',
  shortcut,
  overviewShortcut,
  appShortcut: 'on',
  winKey: true,
  saveFailed: false,
  undo: null,
});

let s: ShellState;
beforeEach(() => {
  s = initialState();
});
afterEach(() => {
  shell.s = null;
  vi.unstubAllGlobals();
});

/** The welcome at a step, as the stand-in in a browser asks for it (`&step=3`), drawn for the state `s`. */
function step(n: number, about: AppInfo | null = info()): string {
  vi.stubGlobal('location', { search: `?surface=settings&section=welcome&step=${n}` });
  shell.s = s;
  return render(Welcome, { props: { s, info: about, onleave: () => {} } }).body;
}

const text = (html: string) => html.replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ').trim();
/** What is written in each button of the footer, in order. */
const buttons = (html: string) =>
  [.../<footer\b[^>]*>([\s\S]*)<\/footer>/.exec(html)![1]!.matchAll(/<button\b[^>]*>([^<]*)<\/button>/g)].map((m) => m[1]!.trim());
/** The keys drawn as keys, in order. */
const keycaps = (html: string) => [...html.matchAll(/<kbd\b[^>]*>([^<]*)<\/kbd>/g)].map((m) => m[1]);
/** What stands where a key would, for the places that have none to show, in order. */
const placesOf = (html: string) => [...html.matchAll(/<span class="where[ "][^>]*>([^<]*)<\/span>/g)].map((m) => m[1]);
/** The note under a row, as the page of the row words it for the state `s`. */
const noteOn = (name: string) => t(noteOf(placeOf(name)!, s)!);
/** The text of the heading of the window. */
const heading = (html: string) => /<h1\b[^>]*>([\s\S]*?)<\/h1>/.exec(html)?.[1] ?? '';
/** The `data-at` of every row on the step. */
const rows = (html: string) => [...html.matchAll(/data-at="([^"]+)"/g)].map((m) => m[1]!);

describe('the first step', () => {
  it('says what WowOS is and the way back, under a large small desktop as the person has it now', () => {
    const html = step(1);
    expect(text(html)).toContain(t('welcome.title.1'));
    expect(text(html)).toContain(t('welcome.what'));
    expect(text(html)).toContain(t('welcome.wayBack'));
    // The first thing a person sees after the taskbar has gone: where it is, and only while it is away.
    expect(text(html)).toContain(t('welcome.wayBack.taskbar'));
    for (const other of [{ ...info(), taskbar: 'shown' as const }, null]) expect(text(step(1, other))).not.toContain(t('welcome.wayBack.taskbar'));
    expect(html.match(/viewBox="0 0 100 70"/g)).toHaveLength(1);
  });

  it('has no row to choose and no list of places', () => {
    const html = step(1);
    expect(rows(html)).toEqual([]);
    expect(html).not.toMatch(/class="ways[ "]/);
  });

  it('draws the glass that is chosen, and not another: a frosted desktop for a frosted choice', () => {
    s.settings.appearance.material = 'liquid';
    const liquid = step(1);
    s.settings.appearance.material = 'frosted';
    const frosted = step(1);
    expect(liquid).not.toBe(frosted);
  });

  it('hides the picture from a screen reader, which has the words', () => {
    expect(step(1)).toMatch(/<div class="desk[ "][^>]*aria-hidden="true">/);
  });
});

describe('the second step', () => {
  it('has the three choices of the look and nothing else: the theme of Windows, the glass and the pictures of apps', () => {
    expect(rows(step(2))).toEqual(['windows.theme', 'appearance.material', 'appearance.appIcons']);
  });

  it('draws the two kinds of glass as small desktops, as the page Appearance does, and says that a choice takes effect at once', () => {
    const html = step(2);
    expect(html.match(/viewBox="0 0 100 70"/g)).toHaveLength(2);
    expect(text(html)).toContain(t('welcome.look.lead'));
  });

  it('says that the theme is Windows own, in the note of its row', () => {
    expect(text(step(2))).toContain(noteOn('windows.theme'));
  });
});

describe('the third step', () => {
  it('has the five places, each with its name and what it is for', () => {
    const html = step(3);
    expect(html.match(/<li class="way[ "]/g)).toHaveLength(5);
    const words = text(html);
    for (const key of ['settings.search', 'grid.title', 'welcome.preview', 'overview.title', 'status.hub'] as const) {
      expect(words, key).toContain(t(key));
    }
    for (const key of ['welcome.search.what', 'welcome.grid.what', 'welcome.preview.what', 'welcome.windows.what', 'welcome.hub.what'] as const) {
      expect(words, key).toContain(t(key));
    }
  });

  it('draws the keys that are the person as keys, one by one, and says in words where there is no key', () => {
    const html = step(3);
    const keys = keycaps(html);
    expect(keys).toEqual(['Alt', 'Space', 'Space', 'Win', 'Ctrl', '↑']);
    expect(placesOf(html)).toEqual([t('welcome.inDock'), t('welcome.inBar')]);
    expect(html.match(/<kbd\b/g)).toHaveLength(6);
  });

  it('says "Keys" before the keys of a place, for a screen reader, which would otherwise read "Alt Space" with the sentence before it', () => {
    expect(step(3).match(new RegExp(`<span class="sr-only">${t('welcome.keys')}</span>`, 'g'))).toHaveLength(3);
  });

  it('follows the shortcuts that the person has set', () => {
    s.settings.search.shortcut = 'Ctrl+Shift+K';
    s.settings.overview.shortcut = 'Win+Ctrl+Left';
    const keys = keycaps(step(3));
    expect(keys).toEqual(['Ctrl', 'Shift', 'K', 'Space', 'Win', 'Ctrl', '←']);
  });

  /** While the taskbar is there, the Windows key is Start's. */
  const there = (shortcut: ShortcutState, overviewShortcut: ShortcutState): AppInfo => ({ ...info(shortcut, overviewShortcut), taskbar: 'shown', winKey: false });

  it('shows the Windows key for Search where the shortcut is another program\'s and the taskbar is away', () => {
    const html = step(3, info('taken', 'on'));
    expect(keycaps(html)).toEqual(['Win', 'Space', 'Win', 'Ctrl', '↑']);
    expect(placesOf(html), 'a key is enough: no place is said for Search').toEqual([t('welcome.inDock'), t('welcome.inBar')]);
  });

  it('shows no key that another program holds, and says where to click instead', () => {
    const html = step(3, there('taken', 'on'));
    const keys = keycaps(html);
    expect(keys).toEqual(['Space', 'Win', 'Ctrl', '↑']);
    expect(html.match(/<li class="way[ "]/g)).toHaveLength(5);
    expect(text(html)).toContain(t('welcome.search.what'));
    // Search has a button in the menu bar and All Windows a line in the menu of WowOS, whatever becomes of their keys.
    expect(placesOf(html)).toEqual([t('welcome.inBar'), t('welcome.inDock'), t('welcome.inBar')]);
    expect(placesOf(step(3, there('taken', 'invalid')))).toEqual([t('welcome.inBar'), t('welcome.inDock'), t('welcome.inMenu'), t('welcome.inBar')]);
  });

  it('shows no key while the core has not said yet, nor for a shortcut that is off', () => {
    expect(keycaps(step(3, null))).toEqual(['Space']);
    expect(keycaps(step(3, there('off', 'invalid')))).toEqual(['Space']);
  });

  it('shows no Space for Quick Preview while it is off, and does not tell anybody to press it', () => {
    expect(text(step(3))).toContain(t('welcome.preview.what'));
    s.settings.general.quickPreview = false;
    const html = step(3);
    expect(keycaps(html)).toEqual(['Alt', 'Space', 'Win', 'Ctrl', '↑']);
    expect(text(html)).toContain(t('welcome.preview.off'));
    expect(text(html)).not.toContain(t('welcome.preview.what'));
    // It says under which page the switch is, by the name that the tab has.
    expect(t('welcome.preview.off')).toContain(t('settings.shortcuts'));
    expect(placeOf('general.quickPreview')?.page).toBe('shortcuts');
  });

  it('is a list, whose symbols are only to be seen', () => {
    const html = step(3);
    expect(html).toMatch(/<ul class="ways[ "][^>]*\brole="list"/);
    expect(html.match(/<span class="badge[ "][^>]*><svg[^>]*aria-hidden="true"/g)).toHaveLength(5);
  });
});

describe('the fourth step', () => {
  it('has the switches that are worth deciding now, with the notes of their own pages', () => {
    const html = step(4);
    expect(rows(html)).toEqual(['general.startAtLogin', 'overview.appSwitcher', 'general.hideTaskbar']);
    expect(text(html)).toContain(noteOn('general.startAtLogin'));
    expect(text(html)).toContain(noteOn('overview.appSwitcher'));
    expect(html.match(/role="switch"/g)).toHaveLength(3);
  });

  it('shows the switches as they are now', () => {
    s.settings.general.startAtLogin = true;
    s.settings.overview.appSwitcher = false;
    const on = () => [...step(4).matchAll(/role="switch"[^>]*aria-checked="(true|false)"/g)].map((m) => m[1]);
    expect(on()).toEqual(['true', 'false', 'true']);
    s.settings.general.hideTaskbar = false;
    expect(on()).toEqual(['true', 'false', 'false']);
  });

  it('has the switch of the taskbar in a plain start with its note and the line that says a reason', () => {
    const html = step(4, info());
    expect(text(html)).toContain(noteOn('general.hideTaskbar'));
    expect(html).toContain('id="taskbar-status" role="status"');
    expect(html).toContain('aria-describedby="row-general-hideTaskbar-note taskbar-status"');
    expect(text(step(4, { ...info(), taskbar: 'no-guard' }))).toContain(t('settings.taskbar.noSafetyNet'));
  });

  /** A start beside the taskbar, in which it has its switch with a trial. */
  const beside = (over: Partial<AppInfo> = {}): AppInfo => ({ ...info(), mode: 'beside', taskbar: 'shown', ...over });

  it('has the row that hides the taskbar in a start beside it, last, with the line that says its question and its reasons', () => {
    const html = step(4, beside());
    expect(rows(html)).toEqual(['general.startAtLogin', 'overview.appSwitcher', 'general.inPlace']);
    expect(text(html)).toContain(noteOn('general.inPlace'));
    expect(html).toContain('id="taskbar-status" role="status"');
    expect(html).toContain('aria-describedby="row-general-inPlace-note taskbar-status"');
    // A plain start has a switch of its own for it, and in safe mode it is left alone.
    expect(rows(step(4, info()))).not.toContain('general.inPlace');
    expect(rows(step(4, { ...info(), safe: true, mode: 'safe', taskbar: 'shown' }))).toEqual(['general.startAtLogin', 'overview.appSwitcher']);
    expect(step(4, null)).not.toContain('general.inPlace');
  });

  it('asks in the row whether to keep the taskbar away while that is tried, and says it once for a screen reader', () => {
    const html = step(4, beside({ taskbar: 'hidden', trialLeft: 17 }));
    expect(text(html)).toContain(t('settings.inPlace.keep'));
    expect(text(html)).toContain(t('settings.inPlace.back'));
    // The switch and the safe answer, which has the keyboard, are both told by the line that holds the question.
    expect(html.match(/aria-describedby="taskbar-status"/g)).toHaveLength(2);
    expect(html).toMatch(new RegExp(`id="taskbar-status" role="status">[\\s\\S]*?<span class="sr-only">${t('settings.inPlace.question').replace('?', '\\?')}</span>`));
    // A trial that was turned down says why, here as on the page.
    expect(text(step(4, beside({ taskbar: 'not-at-bottom' })))).toContain(t('settings.taskbar.notAtBottom'));
  });

  it('says where all of it is found again, in a sentence of its own under the switches', () => {
    expect(text(step(4))).toContain(t('welcome.home.settings'));
  });
});

describe('the footer', () => {
  it('has Skip and Continue from the start, with no Back before there is a step to go back to', () => {
    expect(buttons(step(1))).toEqual([t('welcome.skip'), t('welcome.continue')]);
  });

  it('has Back, Skip and Continue in between', () => {
    expect(buttons(step(2))).toEqual([t('welcome.back'), t('welcome.skip'), t('welcome.continue')]);
    expect(buttons(step(3))).toEqual([t('welcome.back'), t('welcome.skip'), t('welcome.continue')]);
  });

  it('has Back and Done, and no Skip and no Continue, at the end', () => {
    expect(buttons(step(4))).toEqual([t('welcome.back'), t('welcome.done')]);
  });

  it('has four dots, one of them marked, which are no buttons and are hidden from a screen reader', () => {
    for (const n of [1, 2, 3, 4]) {
      const html = step(n);
      const dots = /<div class="dots[ "][^>]*aria-hidden="true">([\s\S]*?)<\/div>/.exec(html)?.[1] ?? '';
      expect(dots.match(/class="dot[ "]/g), `step ${n}`).toHaveLength(4);
      expect(dots, `step ${n}`).not.toContain('<button');
      expect(dots.match(/class="dot on[ "]/g), `step ${n}`).toHaveLength(1);
      // The marked one is the nth.
      expect(dots.split('class="dot').findIndex((part) => part.startsWith(' on')), `step ${n}`).toBe(n);
    }
  });
});

describe('the heading', () => {
  it('says which step it is, for a screen reader, before the name of the step, and takes the keyboard when a step comes', () => {
    for (const n of [1, 2, 3, 4]) {
      const html = step(n);
      expect(text(heading(html)), `step ${n}`).toBe(`${t('welcome.step', { step: n, total: 4 })} ${t(`welcome.title.${n}` as 'welcome.title.1')}`);
    }
    expect(text(heading(step(2)))).toBe('Step 2 of 4: Choose a look');
  });

  it('is the only heading of the window', () => {
    for (const n of [1, 2, 3, 4]) expect(step(n).match(/<h1\b/g), `step ${n}`).toHaveLength(1);
  });
});

describe('what went wrong', () => {
  it('is said at the top, as in the window, when the file cannot be written', () => {
    const failed = { ...info(), saveFailed: true };
    expect(step(2, failed)).toMatch(new RegExp(`<p class="problem[ "][^>]*role="alert">${t('settings.saveFailed')}</p>`));
    expect(step(2)).not.toContain('role="alert"');
  });
});

describe('the words', () => {
  const read = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8');
  const sources = [welcome.text, read('../../lib/settings/welcome.ts'), read('../../lib/settings/places/about.ts'), about.text].join('\n');
  const keys = Object.keys(settingsEn).filter((key) => key.startsWith('welcome.') || key.startsWith('settings.welcome'));

  it('are all asked for: no text of the welcome is left over', () => {
    expect(keys.length).toBeGreaterThan(20);
    for (const key of keys) {
      expect(sources.includes(`'${key}'`) || sources.includes(`"${key}"`), key).toBe(true);
    }
  });

  it('are all there: no key that these files ask for is missing in the table', () => {
    const asked = [...sources.matchAll(/'((?:welcome\.|settings\.welcome)[\w.]*)'/g)].map((m) => m[1]!);
    expect(asked.length).toBeGreaterThan(20);
    for (const key of asked) expect(Object.keys(settingsEn), key).toContain(key);
  });

  it('have no key of the welcome that is the name of a setting', () => {
    for (const key of keys) expect(placeOf(key), key).toBeUndefined();
  });
});

describe('Escape, Skip and Done', () => {
  it('leave: Escape and Ctrl+W by the same rule as the window, and Skip and Done by their buttons; Escape answers the question of the taskbar first', () => {
    expect(welcome.script).toContain("import { welcomeKeyDoes } from '../../lib/settings/close';");
    expect(welcome.script).toMatch(
      /const does = welcomeKeyDoes\(e, \{ onButton, asking \}\);\s*if \(does === null\) return;\s*e\.preventDefault\(\);\s*if \(does === 'putBack'\) void endTrial\(\);\s*else if \(does === 'on'\) press\(onward\);\s*else leave\(\);/,
    );
    expect(welcome.script).toContain('const onward = () => (step < LAST ? void go(after(step)) : leave());');
    // In the other steps there is no question to be seen, so Escape and Enter do there what they always do.
    expect(welcome.script).toMatch(/const asking = \$derived\(step === LAST && \(info\?\.trialLeft \?\? null\) !== null\);/);
    // Whatever becomes of the window, a trial that nobody has answered gets the safe answer, and gets it before the window can be gone. Without a
    // condition: in the seconds in which the trial is being started there is no question yet that one could look at.
    expect(welcome.script).toMatch(/function leave\(\) \{\s*void endTrial\(\);\s*onleave\(\);\s*\}/);
    expect(welcome.markup).toContain('<svelte:window onkeydown={onKeys} />');
    expect(welcome.markup).toContain('<button class="button quiet" onclick={leave}>{t(\'welcome.skip\')}</button>');
  });

  it('leave Enter to a button that has the keyboard: the choices and the switches of a step are buttons too', () => {
    expect(welcome.script).toContain("const onButton = e.target instanceof Element && e.target.closest('button') !== null;");
    for (const n of [2, 4]) expect(step(n), `step ${n}`).not.toMatch(/<(input|select|textarea|a)\b/);
  });

  it('are the answer: they change nothing, since a choice was written when it was made', () => {
    expect(welcome.script).not.toMatch(/\bset\(|change\(|reset\(|undo\(/);
  });
});

describe('going on and back', () => {
  it('is by real buttons, so that Tab and Enter and Space work as everywhere', () => {
    expect(welcome.markup).toContain("onclick={(e) => press(onward, e.detail)}>{t(step < LAST ? 'welcome.continue' : 'welcome.done')}</button>");
    expect(welcome.markup).toContain("onclick={(e) => press(() => void go(before(step)), e.detail)}>{t('welcome.back')}</button>");
    expect(welcome.markup).not.toMatch(/<(div|span)[^>]*onclick/);
  });

  it('is one step for a double click: a step that has only just come takes no press of Back, Continue and Done, nor an Enter', () => {
    expect(welcome.script).toMatch(/function press\(what: \(\) => void, clicks\?: number\) \{\s*if \(!tooSoon\(came, performance\.now\(\), clicks\)\) what\(\);\s*\}/);
    expect(welcome.script).toMatch(/async function go\(to: Step\)\s*\{\s*\/\/[^\n]*\s*if \(step === LAST\) void endTrial\(\);\s*step = to;\s*opening = false;\s*came = performance\.now\(\);/);
    // The three that are held back; Skip is not, since nothing else comes to stand in its place.
    const footer = /<footer>([\s\S]*)<\/footer>/.exec(welcome.markup)![1]!;
    expect([...footer.matchAll(/onclick=\{([^}]*)\}/g)].map((m) => m[1])).toEqual(['(e) => press(() => void go(before(step)), e.detail)', 'leave', '(e) => press(onward, e.detail)']);
  });

  it('opens a step at its top and takes the keyboard to its heading, after the step is drawn', () => {
    expect(welcome.script).toMatch(/await tick\(\);\s*body\?\.scrollTo\(0, 0\);\s*heading\?\.focus\(\{ preventScroll: true \}\);/);
    expect(welcome.markup).toContain('<div class="body" bind:this={body}>');
    expect(welcome.markup).toContain('<h1 tabindex="-1" class={{ opening }} bind:this={heading}>');
  });

  it('starts with the keyboard on the first heading, where a screen reader begins, and shows no ring there that nobody has asked for', () => {
    expect(welcome.script).toContain('onMount(() => heading?.focus({ preventScroll: true }));');
    expect(step(1)).toMatch(/<h1 [^>]*class="[^"]*\bopening\b/);
    expect(welcome.style).toMatch(/h1\.opening:focus-visible\s*\{\s*outline: none;\s*\}/);
  });

  it('has no button for a dot: the dots only show where one is', () => {
    expect(welcome.markup).toMatch(/<div class="dots" aria-hidden="true">[^]*?<\/div>/);
    expect(/<div class="dots"[^]*?<\/div>/.exec(welcome.markup)![0]).not.toContain('onclick');
  });
});

describe('moving', () => {
  it('is a fade of 0.15 seconds when a step comes, and nothing when there are to be fewer animations', () => {
    expect(welcome.script).toContain('const fadeMs = $derived(still() ? 0 : 150);');
    expect(welcome.markup).toContain('in:fade={{ duration: fadeMs }}');
    expect(welcome.markup).not.toMatch(/\b(in|out|transition):(fly|slide|scale|blur)/);
  });

  it('slides nothing: no transform and no translation in the stylesheet', () => {
    expect(welcome.style).not.toMatch(/transform|translate|@keyframes|animation/);
  });

  it('lets the dot grow with the fewer-animations setting honoured by the stylesheet of the program', () => {
    expect(welcome.style).toMatch(/\.dot\s*\{[^}]*transition: width 0\.15s/);
  });
});

describe('in the frame', () => {
  it('is loaded when it is asked for, as a file of its own, and no page of the tabs', () => {
    expect(frame.script).toContain("(await import('./Welcome.svelte')).default");
    expect(frame.script).not.toMatch(/import Welcome\b/);
    expect(frame.script).not.toMatch(/from '\.\/Welcome\.svelte'/);
  });

  it('is shown in place of the tabs and the page, and not before the state is there', () => {
    expect(frame.markup).toMatch(/\{#if welcome && Welcome\}\s*\{#if s\}<Welcome \{s\} \{info\} onleave=\{leaveWelcome\} \/>\{\/if\}/);
    expect(frame.markup).toMatch(/<Welcome [^>]*\/>\{\/if\}\s*\{:else\}\s*<div class="side">/);
  });

  it('is asked for by the word welcome in the address, and does not wait as a word for a page', () => {
    expect(frame.script).toContain("let pending = $state<string | null>(asked === WELCOME ? null : asked);");
    expect(frame.script).toMatch(/asked === WELCOME \? showWelcome\('first'\)/);
  });

  it('is loaded before the window is shown, so that the page behind it is never seen first', () => {
    expect(frame.script).toMatch(/loaded\.then\(tick\)\.then\(\(\) => b\.invoke\('surface_ready'\)\)/);
  });

  it('gives way to General when it cannot be loaded, and does not keep the window from showing', () => {
    expect(frame.script).toContain("showWelcome('first').catch(() => undefined)");
  });

  it('closes the window that was made for it when it is left, and brings the page back in one that was open', () => {
    expect(frame.script).toMatch(/function leaveWelcome\(\)\s*\{\s*if \(welcome === 'first'\)\s*\{/);
    expect(frame.script).toMatch(/invoke\('close_surface', \{ name: 'settings' \}\);\s*return;\s*\}\s*welcome = null;/);
  });

  it('is ended by a word for any page or row, which is then shown, and by none other than the word welcome itself', () => {
    expect(frame.script).toMatch(/function hear\(word: string\)\s*\{\s*if \(word === WELCOME\)\s*\{/);
    expect(frame.script).toMatch(/if \(welcome === null\) void showWelcome\('again'\);\s*return;\s*\}\s*welcome = null;\s*pending = word;/);
  });

  it('does not take the keys of the window while it is up: it has no field and no tabs, and answers Escape itself', () => {
    expect(frame.script).toMatch(/function onKeys\(e: KeyboardEvent\)\s*\{[^}]*if \(welcome\) return;\s*const does = keyDoes\(e, query !== '', asking\);/);
  });
});

describe('the way to it again', () => {
  it('is a row of About that asks for the welcome by its word, and is found by the find field', () => {
    expect(about.markup).toContain(`<OpenButton at="about.welcome" text="settings.welcome.show" byItself run={() => act('settings:welcome')} />`);
    const found = findPlaces('welcome', s, info());
    expect(found.map((one) => one.name)).toContain('about.welcome');
    expect(placeOf('about.welcome')?.page).toBe('about');
  });

  it('asks for the same word as the frame and the core know', () => {
    const core = readFileSync(new URL('../../../../src-tauri/src/welcome.rs', import.meta.url), 'utf8');
    expect(core).toContain('"welcome"');
  });
});

describe('a narrow window and a contrast theme', () => {
  it('keeps what has a key or a place readable when the window is narrow: they drop under their words', () => {
    expect(welcome.style).toMatch(/@media \(max-width: 520px\)\s*\{[\s\S]*\.way\s*\{\s*flex-wrap: wrap/);
  });

  it('scrolls the step under the footer when the window is low, and keeps the footer where it is', () => {
    expect(welcome.style).toMatch(/\.body\s*\{[^}]*overflow-y: auto/);
    expect(welcome.style).toMatch(/footer\s*\{[^}]*flex: none/);
    expect(welcome.style).toMatch(/\.step-box\s*\{[^}]*margin: auto/);
  });

  it('has room under the step for the fade at the foot, in a narrow window too, so that the last line is not half gone when all is scrolled', () => {
    const fade = Number(/mask-image: linear-gradient\(#000 calc\(100% - (\d+)px\), transparent\)/.exec(welcome.style)?.[1]);
    expect(fade).toBeGreaterThan(0);
    const feet = [...welcome.style.matchAll(/\.body\s*\{[^}]*?padding: \d+px \d+px (\d+)px;/g)].map((m) => Number(m[1]));
    expect(feet).toHaveLength(2);
    for (const foot of feet) expect(foot).toBeGreaterThanOrEqual(fade);
    expect(welcome.style).toContain(`scroll-padding-bottom: ${fade}px;`);
  });

  it('lets a step be as tall as it is where the window is too low for the common height, and begins it at the top', () => {
    const low = /@media \(max-height: (\d+)px\)\s*\{([\s\S]*?)\n {2}\}/.exec(welcome.style)!;
    const px = (rule: RegExp) => rule.exec(welcome.style)!.slice(1).reduce((sum, one) => sum + Number(one), 0);
    // What a step of the common height needs: itself, the paddings of the body, and the footer with its buttons.
    const needed =
      px(/\.step\s*\{[^}]*min-height: (\d+)px/) +
      px(/\.body\s*\{[^}]*?padding: (\d+)px \d+px (\d+)px/) +
      px(/\bfooter\s*\{[^}]*padding: (\d+)px \d+px (\d+)px/) +
      px(/\.button\s*\{[^}]*height: (\d+)px/);
    expect(Number(low[1])).toBe(needed - 1);
    expect(low[2]).toMatch(/\.step\s*\{\s*min-height: 0;/);
    expect(low[2]).toMatch(/\.step-box\s*\{\s*margin-top: 0;/);
  });

  it('keeps the keyboard ring of a button that has its own outline in a contrast theme', () => {
    expect(welcome.forced).toMatch(/\.button:focus-visible\s*\{[^}]*3px solid Highlight/);
  });
});
