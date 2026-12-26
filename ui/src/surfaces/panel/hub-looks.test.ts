// What List, Board and the page about sound promise, pinned by reading their source: there is no DOM in these tests. What is only drawn is held by
// comparing pictures. The promises that every look shares (no `invoke(`, the four kinds of block, the keyboard ring in a contrast theme, the pieces only on
// liquid glass) are in `hub.test.ts`; these are the ones that a look decides for itself.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const here = fileURLToPath(new URL('.', import.meta.url));
const read = (name: string) => readFileSync(`${here}${name}`, 'utf8');
const lib = (name: string) => readFileSync(fileURLToPath(new URL(`../../lib/${name}`, import.meta.url)), 'utf8');
const [list, board, sound, frame, tiles] = [read('hub/List.svelte'), read('hub/Board.svelte'), read('Sound.svelte'), read('Hub.svelte'), read('hub/Tiles.svelte')];
const rings = read('hub/Rings.svelte');
const slider = lib('ui/Slider.svelte');
const level = read('hub/Level.svelte');

/** The classes that a file puts on its elements, from `class="a b"` and `class={['a', { b }]}`. */
function classesOf(text: string): Set<string> {
  const names = new Set<string>();
  const markup = text.replace(/<style[\s\S]*<\/style>/, '').replace(/<script[\s\S]*?<\/script>/g, '');
  for (const one of markup.matchAll(/\sclass="([^"{}]*)"/g)) for (const name of one[1]!.split(/\s+/)) if (name) names.add(name);
  for (const one of markup.matchAll(/\sclass=\{\[([^\]]*)\]\}/g)) for (const name of one[1]!.matchAll(/'([\w-]+)'/g)) names.add(name[1]!);
  return names;
}

/** The classes that the slider's own style speaks of: its shapes and the parts of them. */
function partsOf(text: string): Set<string> {
  const style = /<style>([\s\S]*)<\/style>/.exec(text)![1]!.replace(/\/\*[\s\S]*?\*\//g, '');
  return new Set([...style.matchAll(/\.([a-z][\w-]*)/g)].map((one) => one[1]!));
}

describe('the keyboard ring on a key of Board that is filled', () => {
  it('has the colour of the words on the key, since the usual one is blue on blue there, and leaves a contrast theme its own', () => {
    expect(board).toMatch(/@media not \(forced-colors: active\) \{\s*\.key:has\(\.badge\.on\) :is\(\.badge, \.words\):focus-visible \{\s*outline-color: var\(--accent-fg\);\s*\}\s*\}/);
  });
});

describe('List', () => {
  it('lets the round symbol switch a radio and keeps the drawn switch out of the tree and out of the tab order', () => {
    expect(list).toMatch(/<RadioPair \{hub\} radio=\{connection\} class="row radio">/);
    expect(list).toMatch(/<button class=\{\['switch', \{ on, busy: hub\.asked\(connection\) !== null \}\]\} tabindex="-1" aria-hidden="true" onclick=\{\(\) => hub\.flip\(connection\)\}>/);
    // The switch of a quick switch is part of its one button, and says nothing of its own.
    expect(list).toMatch(/<span class=\{\['switch', \{ on: one\.on \}\]\} aria-hidden="true">/);
  });

  it('draws the figure beside a level for the eye only: the slider says the level, in the same words as in every look', () => {
    expect(list.match(/<span class="figure tabular" aria-hidden="true">/g)).toHaveLength(2);
    expect(list).toMatch(/<Level \{hub\} which="display" shape="line" size=\{14\} thick=\{4\} \{liquid\} bind:level=\{display\} \/>/);
    expect(list).toMatch(/<Level \{hub\} which="sound" shape="line" size=\{14\} thick=\{4\} \{liquid\} bind:level=\{sound\} \/>/);
  });

  it('keeps the way to the sound page and the mute button where Tiles has them in the reading order: the link, the slider, then the button', () => {
    const at = (text: string) => list.indexOf(text);
    expect(at('<SoundLink')).toBeLessThan(at('which="sound"'));
    expect(at('which="sound"')).toBeLessThan(at('<Mute'));
  });

  it('makes what only does something once a key with a surface, and a switch a row without one, so that a button reads as a button', () => {
    expect(list).toMatch(/<QuickSwitch \{hub\} quick=\{one\} class="key" \{@attach liquid \? piece\(\) : undefined\}>/);
    expect(list).toMatch(/\.key \{[^}]*background: var\(--tile\)/);
    expect(list).toMatch(/<QuickSwitch \{hub\} quick=\{one\} class="row">/);
  });

  it('puts the quick switches that have a state in rows and the others in keys, in the person\u2019s order', () => {
    expect(list).toMatch(/const switches = \$derived\(quick\.filter\(\(one\) => one\.kind === 'switch'\)\)/);
    expect(list).toMatch(/const buttons = \$derived\(quick\.filter\(\(one\) => one\.kind !== 'switch'\)\)/);
  });

  it('gives the second words of every row one column, in em of the words, so that a larger text keeps the rows in line', () => {
    expect(list).toMatch(/\.words \{[^}]*grid-template-columns: 7\.1em minmax\(0, 1fr\)/);
    expect(list).toMatch(/\.keys \{[^}]*repeat\(auto-fit, minmax\(11em, 1fr\)\)/);
  });
});

describe('Board', () => {
  it('draws the rows that `boardOf` makes of the blocks, so that the faders stand at the right of the keys whatever the order', () => {
    expect(board).toMatch(/import \{ boardOf \} from '\.\.\/\.\.\/\.\.\/lib\/hub-board'/);
    expect(board).toMatch(/const bands = \$derived\(boardOf\(blocks\)\)/);
    expect(board).toMatch(/\{#each bands as band/);
    expect(board).toMatch(/\{#each band as block/);
  });

  it('draws display and sound as upright faders that are never shorter than 90 px, and stretch to the height of the keys', () => {
    expect(board.match(/shape="upright" size=\{22\} thick=\{50\} length=\{90\}/g)).toHaveLength(2);
    expect(board).toMatch(/\.strip \.upright \{\s*height: auto;\s*min-height: var\(--length\);/);
  });

  it('reads in the order that is drawn, which is that of Tab: the sound fader, the mute button beside it, and the way to the sound page at the foot', () => {
    const at = (text: string) => board.indexOf(text);
    expect(at('which="sound"')).toBeLessThan(at('<Mute'));
    expect(at('<Mute')).toBeLessThan(at('<SoundLink'));
    // The foot is the last row of the strip, below the other two.
    expect(board).toMatch(/\.strip > \.well \{\s*grid-column: 1;\s*grid-row: 2;/);
    expect(board).toMatch(/\.strip > \.small \{\s*grid-column: 2;\s*grid-row: 2;/);
    expect(board).toMatch(/\.strip > \.foot \{\s*grid-column: 1 \/ -1;\s*grid-row: 3;/);
    // The note about a radio stands between the keys and the pads, as it does between the switches and the buttons in Tiles.
    expect(at('<Note')).toBeGreaterThan(at('class="keys"'));
    expect(at('<Note')).toBeLessThan(at('class="pads"'));
  });

  it('says the name of the battery to a screen reader although it draws only the figure and what the battery is doing', () => {
    expect(board).toMatch(
      /<span class="sr-only">\{t\('hub\.battery'\)\}<\/span>\s*<span class="detail">\{batteryDetail\(hub\.status\.battery\)\}<\/span>\s*<span class="name tabular">\{hub\.status\.battery\.percent\}%<\/span>/,
    );
  });

  it('shares each row of keys out between its keys, whatever the text size and the number of keys, and does not leave a place empty', () => {
    expect(board).toMatch(/\.keys,\s*\.pads \{\s*display: flex;\s*flex-wrap: wrap;/);
    expect(board).toMatch(/\.keys > \.key \{\s*flex: 1 1 10em;/);
    expect(board).toMatch(/\.pads > \.key \{\s*flex: 1 1 5\.2em;/);
  });

  it('lights a key by what its own switch says (the lamp and the fill), and says it in text as well', () => {
    expect(board).toMatch(/\.key:has\(\.badge\.on\)::before/);
    expect(board).toMatch(/\.key:has\(\.badge\.on\) \.detail \{\s*color: var\(--accent-fg\);/);
  });
});

describe('Rings', () => {
  it('reads in the order that is drawn, which is that of Tab: the ring of the sound, the mute button in its gap, and the way to the sound page below', () => {
    const at = (text: string) => rings.indexOf(text);
    expect(at('which="sound"')).toBeLessThan(at('<Mute'));
    expect(at('<Mute')).toBeLessThan(at('<SoundLink'));
    // Nothing is drawn in another place than the one that it has in the tree.
    for (const look of [rings, board, list, tiles]) expect(look).not.toMatch(/[\s;{](?:order: -?\d|flex-direction: \w+-reverse)/);
  });
});

describe('the page about sound', () => {
  it('has straight sliders in every look: a thin line where the look is List, the bar elsewhere', () => {
    expect(frame).toMatch(/const straight = \$derived\(look === 'list' \? \(\{ shape: 'line', size: 14, thick: 4 \} as const\) : \(\{ shape: 'bar', size: undefined, thick: undefined \} as const\)\)/);
    expect(frame).toMatch(/<Level \{hub\} which="sound" \{\.\.\.straight\} \{liquid\}>/);
    expect(sound).toMatch(/const slim = \$derived\(shape === 'line'\)/);
    expect(sound).toMatch(/\{shape\}\s+size=\{slim \? 14 : 16\}\s+thick=\{slim \? 4 : undefined\}\s+\{liquid\}/);
  });

  it('draws its tiles as pieces of glass only while the glass is liquid, and not in List, whose tiles have no surface for a lens to bend', () => {
    expect(sound).toMatch(/const pieces = \$derived\(liquid && !slim\)/);
    for (const use of sound.matchAll(/\{@attach ([^}]*)\}/g)) expect(use[1]).toBe('pieces ? piece() : undefined');
    expect(sound.match(/\{@attach /g)).toHaveLength(4);
  });

  it('puts the outputs and the apps side by side from 420 px, which only the board is wide enough for', () => {
    expect(sound).toMatch(/container-type: inline-size/);
    expect(sound).toMatch(/@container \(min-width: 420px\) \{\s*\.scroll \{\s*grid-template-columns: repeat\(2, minmax\(0, 1fr\)\)/);
  });

  it('marks the output that is used with a check mark where there is no lit disc, and does not draw one where there is', () => {
    expect(sound).toMatch(/\{#if slim && output\.id === shown\}<span class="check" aria-hidden="true">/);
  });
});

describe('the looks and the slider', () => {
  it('give no element of their own a class that the slider has for its shapes and their parts, whose rules would then hold for both', () => {
    const parts = partsOf(slider);
    // The names that the slider really has, so that this test notices when it is renamed.
    for (const name of ['track', 'bar', 'line', 'upright', 'ring', 'fill', 'knob', 'cap', 'marks', 'travel', 'dial', 'arc', 'level', 'symbol', 'inside', 'holder']) {
      expect(parts.has(name), name).toBe(true);
    }
    // The rules of a look are global, because the controls draw the elements; those of the sound page belong to its own elements alone.
    for (const [name, text] of [
      ['List', list],
      ['Board', board],
    ] as const) {
      for (const used of classesOf(text)) expect(parts.has(used), `${name} has an element of class "${used}", which the slider uses for a part of its own`).toBe(false);
    }
  });

  it('give the thin rail a rounded box, so that its keyboard ring is a rounded one like the rows it stands between', () => {
    expect(slider).toMatch(/\n  \.line \{\s*height: calc\(var\(--knob\) \+ 16px\);[^}]*border-radius: 8px;/);
  });

  it('say what a slider shows through the control, so that the figure beside it follows a held knob and not the core\u2019s older level', () => {
    expect(level.match(/^\s+bind:level$/gm)).toHaveLength(2);
    expect(slider).toMatch(/level = \$bindable\(\)/);
    expect(slider).toMatch(/\$effect\.pre\(\(\) => \{\s*level = shown;/);
    // Tiles has no figure and does not ask.
    expect(tiles).not.toMatch(/bind:level/);
  });
});
