// What a part writes when its control reports a change, tried by standing in for the control (the switch and the slider are drawn by
// `lib/ui`, which has its own tests) and for the writer: the part must hand over the right value of the right setting, and the slider must be
// told whether to report while the thumb moves.

import type { Component } from 'svelte';
import { render } from 'svelte/server';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState } from '../../../lib/mock/data';
import { shell } from '../../../lib/state.svelte';

const written: [string, unknown][] = [];
/** What a stand-in for a control was given. */
type Given = Record<string, unknown> & { onchange: (value: boolean | number) => void };
const props: Given[] = [];

vi.mock('../../../lib/settings/change.svelte', async (original) => {
  const real = await original<typeof import('../../../lib/settings/change.svelte')>();
  return { ...real, set: (name: string, value: unknown) => (written.push([name, value]), Promise.resolve(true)) };
});
// A stand-in for a component of Svelte, which in the server build is a function of the output and the props.
vi.mock('../../../lib/ui/Switch.svelte', () => ({ default: (_out: unknown, own: Given) => void props.push(own) }));
vi.mock('../../../lib/ui/Range.svelte', () => ({ default: (_out: unknown, own: Given) => void props.push(own) }));

import Slide from './Slide.svelte';
import Toggle from './Toggle.svelte';

/** A part is drawn when its text is asked for: `render` does nothing until then, so what the stand-ins are given only comes after this. */
const draw = (part: Component<never>, own: Record<string, unknown>) => render(part as unknown as Component<Record<string, unknown>>, { props: own }).body;

beforeEach(() => {
  written.length = 0;
  props.length = 0;
  shell.s = initialState();
});
afterEach(() => {
  shell.s = null;
});

describe('Toggle', () => {
  it('writes true when the switch is turned on and false when it is turned off, to its own setting', () => {
    draw(Toggle, { at: 'dock.magnify' });
    expect(props).toHaveLength(1);
    props[0]!.onchange(true);
    props[0]!.onchange(false);
    expect(written).toEqual([
      ['dock.magnify', true],
      ['dock.magnify', false],
    ]);
  });

  it('writes the word it stands for, not a yes or a no, when it is given two words, and shows on while the setting holds the first', () => {
    shell.s!.settings.bar.displays = 'all';
    draw(Toggle, { at: 'bar.displays', on: 'all', off: 'main' });
    expect(props[0]!.checked).toBe(true);
    props[0]!.onchange(false);
    props[0]!.onchange(true);
    expect(written).toEqual([
      ['bar.displays', 'main'],
      ['bar.displays', 'all'],
    ]);
    props.length = 0;
    shell.s!.settings.bar.displays = 'main';
    draw(Toggle, { at: 'bar.displays', on: 'all', off: 'main' });
    expect(props[0]!.checked).toBe(false);
  });

  it('is named by its row, is described by the note of the row, and shows what the setting holds or what it is told', () => {
    shell.s!.settings.dock.magnify = true;
    draw(Toggle, { at: 'dock.magnify' });
    draw(Toggle, { at: 'bar.clock24h', checked: true });
    expect(props[0]).toMatchObject({ checked: true, label: 'Magnification', describedby: 'row-dock-magnify-note' });
    expect(props[1]!.checked).toBe(true);
  });
});

describe('Slide', () => {
  it('writes the number the slider reports, to its own setting', () => {
    draw(Slide, { at: 'dock.size' });
    props[0]!.onchange(37);
    expect(written).toEqual([['dock.size', 37]]);
  });

  it('tells the slider to report as the thumb moves, unless the page says it is only to be reported when it is let go', () => {
    draw(Slide, { at: 'dock.magnifyScale' });
    draw(Slide, { at: 'dock.size', live: false });
    expect(props[0]!.live).toBe(true);
    expect(props[1]!.live).toBe(false);
  });

  it('hands the slider the page\'s onmove, which hears the thumb as it moves', () => {
    const heard: (number | null)[] = [];
    draw(Slide, { at: 'dock.spacing', onmove: (value: number | null) => heard.push(value) });
    (props[0]!.onmove as (value: number | null) => void)(1.5);
    (props[0]!.onmove as (value: number | null) => void)(null);
    expect(heard).toEqual([1.5, null]);
  });

  it('gives the slider the range of the table, or the smaller one the page offers, and the name of its row', () => {
    draw(Slide, { at: 'dock.magnifyScale' });
    draw(Slide, { at: 'dock.magnifyScale', min: 1.2, max: 2 });
    expect(props[0]!.min as number).toBeLessThan(props[0]!.max as number);
    expect(props[0]!.label).toBe('Largest size');
    expect(props[1]).toMatchObject({ min: 1.2, max: 2 });
  });
});
