// What the page Appearance writes when a style is chosen, tried by standing in for the cards, the tick and the button of Undo (which have tests of
// their own) and for the writer: one click on a style must hand the core the whole list of that style in one command, with `style` to say that it can
// be taken back, and the wallpaper only while the tick is on.

import type { Component } from 'svelte';
import { render } from 'svelte/server';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState } from '../../../lib/mock/data';
import { mockDesigns } from '../../../lib/mock/wallpaper';
import { LISTED, WALLPAPER_LISTED, changesFor } from '../../../lib/settings/styles';
import { shell } from '../../../lib/state.svelte';
import type { AppInfo } from '../../../lib/types';

type Given = Record<string, unknown>;
const cards: Given[] = [];
const switches: Given[] = [];
const buttons: Given[] = [];
const sent: [unknown, unknown][] = [];
let undone = 0;

vi.mock('../../../lib/settings/change.svelte', async (original) => {
  const real = await original<typeof import('../../../lib/settings/change.svelte')>();
  return {
    ...real,
    change: (changes: unknown, how?: unknown) => (sent.push([changes, how]), Promise.resolve(true)),
    undo: () => (undone++, Promise.resolve(true)),
  };
});
// Stand-ins for components, which in the server build are functions of the output and the props.
vi.mock('../parts/Cards.svelte', () => ({ default: (_out: unknown, own: Given) => void cards.push(own) }));
vi.mock('../parts/OpenButton.svelte', () => ({ default: (_out: unknown, own: Given) => void buttons.push(own) }));
vi.mock('../../../lib/ui/Switch.svelte', () => ({ default: (_out: unknown, own: Given) => void switches.push(own) }));

import Appearance from './Appearance.svelte';

/** The page is drawn when its text is asked for, so what the stand-ins are given only comes after this. */
function draw(info: AppInfo | null = null): void {
  const s = initialState();
  shell.s = s;
  void render(Appearance as unknown as Component<Record<string, unknown>>, { props: { s, info } }).body;
}
/** The last of each that was drawn, as a page that is drawn again is the one that counts. */
const last = (list: Given[], test: (one: Given) => boolean) => list.findLast(test)!;
const styles = () => last(cards, (one) => one.row === 'appearance.styles');
const tick = () => last(switches, (one) => one.label === 'Also change the wallpaper');
const undoButton = () => last(buttons, (one) => one.at === 'appearance.styleUndo');
const paths = (changes: unknown) => (changes as { path: string }[]).map((change) => change.path);

beforeEach(() => {
  cards.length = 0;
  switches.length = 0;
  buttons.length = 0;
  sent.length = 0;
  undone = 0;
});
afterEach(() => {
  shell.s = null;
});

describe('a click on a style', () => {
  const everyDesign = mockDesigns(false).map((design) => design.id);

  it('sends the whole list of the style, in one command that says `style`, and no wallpaper while the tick is off', () => {
    draw();
    (styles().onpick as (word: string) => void)('ink');
    expect(sent).toHaveLength(1);
    expect(sent[0]![1]).toBe('style');
    expect(sent[0]![0]).toEqual(changesFor('ink', { also: false, offered: everyDesign }));
    expect(paths(sent[0]![0])).toEqual([...LISTED]);
  });

  it('adds the five names of the wallpaper once the tick is on, and keeps the tick across a page that is drawn again', () => {
    draw();
    (tick().onchange as (on: boolean) => void)(true);
    draw();
    expect(tick().checked).toBe(true);
    (styles().onpick as (word: string) => void)('paper');
    expect(paths(sent[0]![0])).toEqual([...LISTED, ...WALLPAPER_LISTED]);
    // The tick is a thing of the window, not of the setting: switch it off again for the tests that follow.
    (tick().onchange as (on: boolean) => void)(false);
    draw();
    expect(tick().checked).toBe(false);
  });

  it('paints a style in the design of its own, as every design is offered, and leaves the wallpaper alone for Large', () => {
    draw();
    (tick().onchange as (on: boolean) => void)(true);
    draw();
    (styles().onpick as (word: string) => void)('clearDay');
    const design = (sent[0]![0] as { path: string; value: unknown }[]).find((one) => one.path === 'wallpaper.design');
    expect(everyDesign).toContain('shallows');
    expect(design?.value).toBe('shallows');
    (styles().onpick as (word: string) => void)('large');
    expect(paths(sent[1]![0])).toEqual([...LISTED]);
    (tick().onchange as (on: boolean) => void)(false);
  });

  it('sends nothing for a word that is no style', () => {
    draw();
    (styles().onpick as (word: string) => void)('capsule');
    expect(sent).toEqual([]);
  });

  it('offers six cards, with the style that is in force checked', () => {
    draw();
    expect((styles().choices as unknown[]).length).toBe(6);
    expect(styles().on).toBe('asItComes');
  });
});

describe('the button of Undo', () => {
  const taken = (what: 'style' | 'reset' | 'file') => ({ undo: { what, names: ['dock.size'] } }) as AppInfo;

  it('cannot be used while the core has nothing of a style to take back, and can once it has', () => {
    draw();
    expect(undoButton().disabled).toBe(true);
    draw(taken('reset'));
    expect(undoButton().disabled).toBe(true);
    draw(taken('style'));
    expect(undoButton().disabled).toBe(false);
  });

  it('asks the core to take the last thing back, and nothing else', () => {
    draw(taken('style'));
    (undoButton().run as () => void)();
    expect(undone).toBe(1);
    expect(sent).toEqual([]);
  });
});
