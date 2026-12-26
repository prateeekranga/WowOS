// What the Control Hub promises, pinned by reading its source: there is no DOM in these tests. The page was one file; it is now the frame
// (`Hub.svelte`), the class that does what is not drawing (`lib/hub-state.svelte.ts`), the controls (`hub/`) and a file for each look. Each promise
// stands where the code lives now: the radio's switch and words in `RadioPair`, the place for notes in `Note`, what the core reads and for how long
// in `Hub`. What is only drawn is held by comparing pictures.

import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const here = fileURLToPath(new URL('.', import.meta.url));
const read = (name: string) => readFileSync(`${here}${name}`, 'utf8');
const lib = (name: string) => readFileSync(fileURLToPath(new URL(`../../lib/${name}`, import.meta.url)), 'utf8');
const [frame, sound, panel] = [read('Hub.svelte'), read('Sound.svelte'), read('Panel.svelte')];
const state = lib('hub-state.svelte.ts');
const parts = readdirSync(`${here}hub`).filter((name) => name.endsWith('.svelte'));
const part = (name: string) => read(`hub/${name}.svelte`);
/** The looks that are there: Tiles, and whichever of List, Board and Rings have been drawn. */
const looks = parts.filter((name) => /^(Tiles|List|Board|Rings)\.svelte$/.test(name));
/** The controls that the looks share. */
const controls = parts.filter((name) => !looks.includes(name));

describe('the Control Hub', () => {
  it('switches a radio with the round symbol only, and opens Windows\u2019 page with the words beside it', () => {
    const pair = part('RadioPair');
    expect(pair).toMatch(/role="switch"\s+aria-checked=\{on\}\s+aria-label=\{t\(RADIO_NAMES\[radio\]\)\}\s+onclick=\{\(\) => hub\.flip\(radio\)\}/);
    expect(pair).toMatch(/class="words" aria-describedby="hub-opens-settings" onclick=\{\(\) => hub\.openPage\(radio\)\}/);
    expect(state.match(/invoke\('set_radio'/g)).toHaveLength(1);
  });

  it('keeps the place for what it has to say on the page, whether or not it says something', () => {
    expect(part('Note')).toMatch(/<div role="status">\s*\{#if hub\.note\}/);
    expect(sound).toMatch(/<div role="status">\s*\{#if refused\}/);
  });

  it('has the outputs and the apps read when the page of sound is asked for, and no longer than that', () => {
    expect(state).toMatch(/openSound\(\): void \{[\s\S]*?#send\('watch_sound', \{ on: true \}\)/);
    expect(state).toMatch(/async back\(\)[\s\S]*?#send\('watch_sound', \{ on: false \}\)/);
  });

  it('takes the keyboard to the way back on the page of sound, and back to what opened it', () => {
    expect(sound).toMatch(/backButton\.focus/);
    expect(state).toMatch(/await tick\(\);\s*this\.#opener\?\.focus/);
    expect(state).toMatch(/e\.key === 'Backspace'/);
    // What opens the page says so, so that the keyboard has somewhere to go back to.
    expect(part('SoundLink')).toMatch(/\{@attach hub\.opens\}/);
    expect(frame).toMatch(/<Sound \{volume\} \{liquid\} shape=\{straight\.shape\} onback=\{\(\) => hub\.back\(\)\} \/>/);
  });

  it('chooses an output by a press and not on the way to another one', () => {
    const keys = /function onOutputKey[\s\S]*?\n  \}/.exec(sound)![0];
    expect(keys).not.toMatch(/choose/);
    expect(sound).toMatch(/onclick=\{\(\) => choose\(output\.id\)\}/);
    expect(sound).toMatch(/role="radio"\s+aria-checked=\{output\.id === shown\}\s+tabindex=\{output\.id === stopAt \? 0 : -1\}/);
  });

  it('names every slider and every mute button after its app', () => {
    expect(sound).toMatch(/label=\{t\('hub\.volumeOf', \{ name: app\.name \}\)\}/);
    expect(sound).toMatch(/aria-label=\{t\('hub\.muteApp', \{ name: app\.name \}\)\}\s+aria-pressed=\{app\.muted\}/);
  });

  it('names the two levels, the mute button and the figures the same in every look, because the controls name them', () => {
    expect(part('Level')).toMatch(/label=\{t\('hub\.display'\)\}/);
    expect(part('Level')).toMatch(/label=\{t\('hub\.sound'\)\}/);
    expect(part('Mute')).toMatch(/aria-label=\{t\('hub\.mute'\)\}\s+aria-pressed=\{muted\}/);
    // While the button of the figures has the keyboard its name stands still (`steadyName` in `lib/hub.ts`).
    expect(part('Readings')).toMatch(/const name = \$derived\(nameOf\(readings, focused\)\);/);
    expect(part('Readings')).toMatch(/aria-label=\{name\}[^>]*?onfocus=\{\(\) => \(focused = true\)\}\s*onblur=\{\(\) => \(focused = false\)\}/);
    expect(part('QuickSwitch')).toMatch(/aria-pressed=\{quick\.kind === 'switch' \? quick\.on : undefined\}/);
    // A quick switch that only opens a page of Windows is described as that.
    expect(part('QuickSwitch')).toMatch(/aria-describedby=\{quick\.kind === 'page' \? 'hub-opens-settings' : undefined\}/);
  });

  it('opens the page that goes with a quick switch by a right-click, which is also what the Menu key sends', () => {
    expect(part('QuickSwitch')).toMatch(/oncontextmenu=\{\(e\) => \{\s*e\.preventDefault\(\);\s*void hub\.openPage\(quick\.id\);/);
  });

  it('has the description of every control that points to one, on the page', () => {
    for (const file of controls) {
      for (const id of part(file.replace('.svelte', '')).matchAll(/aria-describedby="([\w-]+)"/g)) {
        expect(frame, `${file} points to #${id[1]}`).toContain(`id="${id[1]}" hidden`);
      }
    }
    expect(frame).toMatch(/id="hub-opens-settings" hidden>\{t\('hub\.opensSettings'\)\}/);
    expect(frame).toMatch(/id="hub-opens-manager" hidden>\{t\('hub\.opensManager'\)\}/);
    expect(frame).toMatch(/id="hub-sound-more" hidden>\{t\('hub\.sound\.more'\)\}/);
  });
});

describe('the looks and the controls', () => {
  it('have Tiles and at least one more file for each of them, and the controls named in the order', () => {
    expect(looks).toContain('Tiles.svelte');
    for (const name of ['QuickSwitch', 'RadioPair', 'Readings', 'Playing', 'Battery', 'Note']) expect(controls, name).toContain(`${name}.svelte`);
  });

  it('never reach the core themselves: only the class of the hub and the sound page call it', () => {
    for (const name of parts) expect(part(name.replace('.svelte', '')), name).not.toMatch(/invoke\(/);
    expect(frame).not.toMatch(/invoke\(/);
    expect(frame).not.toMatch(/bridge\(/);
    expect(state.match(/invoke\(/g)?.length ?? 0).toBeGreaterThan(1);
  });

  it('draw all four kinds of block, in the order that they are given', () => {
    for (const name of looks) {
      const text = part(name.replace('.svelte', ''));
      for (const kind of ['toggles', 'levels', 'playing', 'figures']) expect(text, `${name} draws ${kind}`).toContain(`'${kind}'`);
      expect(text, name).toMatch(/\{#each (blocks|band) as block/);
    }
  });

  it('write the keyboard ring again for Windows contrast themes, since their own edges would take it away', () => {
    for (const name of looks) expect(part(name.replace('.svelte', '')), name).toMatch(/@media \(forced-colors: active\)[\s\S]*3px solid Highlight/);
    expect(frame).toMatch(/@media \(forced-colors: active\)[\s\S]*3px solid Highlight/);
  });

  it('take a look\u2019s glass as the frame says: pieces only while it is liquid', () => {
    for (const name of looks) {
      const text = part(name.replace('.svelte', ''));
      expect(text, name).toMatch(/\{ hub, blocks, liquid \}: LookProps/);
      // Every piece of glass is asked for with the same attachment, which is nothing for frosted glass.
      for (const use of text.matchAll(/\{@attach ([^}]*)\}/g)) expect(use[1], name).toMatch(/^liquid \? piece\(.*\) : undefined$/);
    }
  });
});

describe('the frame', () => {
  it('has Tiles at once and finds the other looks by what is there, loading each when it is wanted', () => {
    expect(frame).toMatch(/import Tiles from '\.\/hub\/Tiles\.svelte'/);
    expect(frame).toMatch(/import\.meta\.glob<.*>\('\.\/hub\/\{List,Board,Rings\}\.svelte'\)/);
    // A look that has no file is Tiles.
    expect(frame).toMatch(/return \{ asked, look: 'tiles', component: Tiles \}/);
    expect(frame).not.toMatch(/import (List|Board|Rings) from/);
  });

  it('loads the chosen look with the file, before the hub is drawn, and again when it is changed, and draws it from a variable', () => {
    expect(frame).toMatch(/if \(chosen !== undefined\) await draw\(chosen\)/);
    // The page stays up when the hub closes: a look that is chosen in between is fetched then, and the next hub starts with it.
    expect(frame).toMatch(/\$effect\.root\(\(\) => \{\s*\$effect\(\(\) => \{\s*const asked = shell\.s\?\.settings\.hub\.look;\s*if \(asked !== undefined\) void draw\(asked\);/);
    expect(frame).toMatch(/let drawn = \$state\.raw<Drawn>\(untrack\(\(\) => ready\.get\(hub\.settings\.look\)\) \?\? tiles\)/);
    expect(frame).toMatch(/const asked = hub\.settings\.look;[\s\S]*?void draw\(asked\)\.then\(\(next\) => \{\s*if \(!stale\) drawn = next;/);
    expect(frame).toMatch(/<drawn\.component \{hub\} \{blocks\} \{liquid\} \/>/);
  });

  it('reads whether the glass is liquid once, from the box it is in, and never from the setting', () => {
    expect(frame).toMatch(/root\.closest\('\[data-material\]'\)\?\.getAttribute\('data-material'\) === 'liquid'/);
    expect(frame).not.toMatch(/appearance\.material|settings\.appearance|settings\.hub\.material/);
  });

  it('sets the width, padding and gap of the look it draws, and the corner of the box round it, from the table of looks', () => {
    expect(frame).toMatch(/const frame = \$derived\(LOOKS\[look\]\)/);
    for (const name of ['look-width', 'look-padding', 'look-gap']) expect(frame).toContain(`--${name}`);
    expect(frame).toMatch(/style\.setProperty\('--radius-panel', `\$\{frame\.radius\}px`\)/);
    expect(frame).not.toMatch(/width: 324px/);
  });

  it('says that nothing is shown, when nothing is, and leads to the page in Settings that chooses', () => {
    expect(frame).toMatch(/\{#if blocks\.length === 0\}[\s\S]*?hub\.act\('settings:hub'\)/);
  });

  it('asks the class to settle the radios, turn the page and read the load whenever the state changes, and lets go of its timers', () => {
    expect(frame).toMatch(/\$effect\(\(\) => hub\.settle\(\)\)/);
    expect(frame).toMatch(/\$effect\(\(\) => hub\.arrive\(\)\)/);
    expect(frame).toMatch(/\$effect\(\(\) => hub\.syncLoad\(\)\)/);
    expect(frame).toMatch(/onMount\(\(\) => \(\) => hub\.stop\(\)\)/);
  });
});

describe('the panel', () => {
  it('has the window made larger before the hub grows, and smaller only when it has shrunk', () => {
    const fit = /async function fit\(\)[\s\S]*?\n  \}/.exec(panel)![0];
    // What gets lower or narrower shrinks first, in both directions at once; the window is asked for the new size in both; then the box takes it.
    const [shrinks, waits, asks, grows] = [
      /if \(wanted < height \|\| wide < width\) \{\s*height = Math\.min\(height, wanted\);\s*width = Math\.min\(width, wide\);/,
      /await new Promise/,
      /await place\(token, wanted, wide\)/,
      /\) \[height, width\] = \[wanted, wide\];/,
    ].map((part) => fit.search(part));
    expect([shrinks, waits, asks, grows].every((at) => at! >= 0)).toBe(true);
    expect(shrinks!).toBeLessThan(waits!);
    expect(waits!).toBeLessThan(asks!);
    expect(asks!).toBeLessThan(grows!);
  });

  it('keeps the hub that is on the screen when it is asked for again with the day as a tab: nothing is taken off the page, and it gets its new number', () => {
    const show = /async function show\(request: PanelShow\)[\s\S]*?\n  \}/.exec(panel)![0];
    const [asks, clears] = [show.indexOf('if (goesOn(request)) {'), show.indexOf('visible = false;')];
    expect(asks).toBeGreaterThan(0);
    expect(asks).toBeLessThan(clears);
    // The box is drawn for a number, and a hub that goes on is the only panel that keeps the box of the one before.
    expect(panel).toMatch(/\{#key drawnFor\}/);
    expect(show.match(/drawnFor = request\.token;/g)).toHaveLength(1);
    expect(show.indexOf('drawnFor = request.token;')).toBeGreaterThan(clears);
    expect(panel).toMatch(/<Hub clear=\{current\.clear\} token=\{current\.token\} page=\{current\.request\.page\} \/>/);
  });

  it('draws it anew in every other case: another panel, a hub without the tabs or one that fades, one that opens another way or on another display, or has other glass by now', () => {
    const goes = /function goesOn\(next: PanelShow\): boolean[\s\S]*?\n  \}/.exec(panel)![0];
    expect(goes).toMatch(
      /if \(!now \|\| !visible \|\| leaving \|\| now\.request\.kind !== 'hub' \|\| next\.request\.kind !== 'hub' \|\| shell\.s\?\.settings\.hub\.today !== 'tab'\) return false;/,
    );
    expect(goes).toMatch(/\(\['side', 'align', 'room', 'clear', 'scheme', 'material', 'step'\] as const\)\.every\(\(one\) => now\[one\] === next\[one\]\)/);
  });

  it('has the core place the window once for the new number, also when the page that comes is of the same size', () => {
    const fit = /async function fit\(\)[\s\S]*?\n  \}/.exec(panel)![0];
    expect(panel).toMatch(/if \(goesOn\(request\)\) \{[\s\S]*?anew = true;\s*void fit\(\);/);
    expect(fit).toMatch(/while \([^\n]*\(anew \|\| content\.offsetHeight !== height \|\| content\.offsetWidth !== width\)\) \{\s*const \{ token \} = current;\s*anew = false;/);
  });

  it('follows the width of what is in the hub as well as its height, so that a look that is wider has its room before it shows', () => {
    expect(panel).toMatch(/\.content \{\s*width: max-content;/);
    expect(panel).toMatch(/content\.offsetHeight !== height \|\| content\.offsetWidth !== width/);
    expect(panel).toMatch(/async function place\(token: number, high: number, wide = box!\.offsetWidth\)/);
  });
});
