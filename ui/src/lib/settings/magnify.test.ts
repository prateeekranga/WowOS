import { afterEach, describe, expect, it } from 'vitest';
import { initialState } from '../mock/data';
import { MAGNIFY_WORDS, PRESETS, asked, isMagnification, magnificationOf, magnifyChanges } from './magnify.svelte';
import { entryOf } from './table';

type Dock = { magnify: boolean; magnifyScale: number; magnifyReach: number };
const dock = (over: Partial<Dock> = {}): Dock => ({ magnify: true, magnifyScale: 1.7, magnifyReach: 2.6, ...over });

afterEach(() => {
  asked.custom = false;
});

describe('the two sets of values that Subtle and Large stand for', () => {
  it('are within what the table lets the two sliders take, so that choosing one is never refused', () => {
    for (const set of Object.values(PRESETS)) {
      const scale = entryOf('dock.magnifyScale')!;
      const reach = entryOf('dock.magnifyReach')!;
      expect(set.scale).toBeGreaterThanOrEqual(scale.min!);
      expect(set.scale).toBeLessThanOrEqual(scale.max!);
      expect(set.reach).toBeGreaterThanOrEqual(reach.min!);
      expect(set.reach).toBeLessThanOrEqual(reach.max!);
    }
  });

  it('make Large what the dock comes as, so that a dock nobody has touched says Large', () => {
    const now = initialState().settings.dock;
    expect(entryOf('dock.magnify')!.default).toBe(true);
    expect(now.magnifyScale).toBe(PRESETS.large.scale);
    expect(now.magnifyReach).toBe(PRESETS.large.reach);
    expect(magnificationOf(now)).toBe('large');
  });

  it('make Subtle smaller and narrower than Large', () => {
    expect(PRESETS.subtle.scale).toBeLessThan(PRESETS.large.scale);
    expect(PRESETS.subtle.reach).toBeLessThan(PRESETS.large.reach);
  });
});

describe('the word of the row for the settings of the dock', () => {
  it('is Off while magnification is off, whatever the numbers are', () => {
    expect(magnificationOf(dock({ magnify: false }))).toBe('off');
    expect(magnificationOf(dock({ magnify: false, magnifyScale: PRESETS.subtle.scale }), true)).toBe('off');
  });

  it('is Subtle or Large when both numbers are the numbers of that preset', () => {
    expect(magnificationOf(dock({ magnifyScale: 1.3, magnifyReach: 2 }))).toBe('subtle');
    expect(magnificationOf(dock({ magnifyScale: 1.7, magnifyReach: 2.6 }))).toBe('large');
  });

  it('is Custom when either number is not a preset\'s: a slider is a tenth at a time, and Large with the reach one step less is no longer Large', () => {
    expect(magnificationOf(dock({ magnifyScale: 1.5 }))).toBe('custom');
    expect(magnificationOf(dock({ magnifyReach: 2.5 }))).toBe('custom');
    expect(magnificationOf(dock({ magnifyScale: 1.3 }))).toBe('custom');
  });

  it('takes a number a hair off for the same one, since the numbers travel through a file and a slider', () => {
    expect(magnificationOf(dock({ magnifyScale: 1.7000000001, magnifyReach: 2.6 }))).toBe('large');
  });

  it('stays Custom while Custom was asked for, even when the sliders are pulled to the numbers of a preset', () => {
    expect(magnificationOf(dock())).toBe('large');
    asked.custom = true;
    expect(magnificationOf(dock())).toBe('custom');
    expect(magnificationOf(dock({ magnifyScale: 1.3, magnifyReach: 2 }))).toBe('custom');
  });

  it('is asked for in the window and not in the shell, so that a new window starts from what the numbers say', () => {
    asked.custom = true;
    expect(magnificationOf(dock(), false)).toBe('large');
  });
});

describe('what a choice writes', () => {
  it('writes the two numbers of a preset and switches magnification on, in one command', () => {
    expect(magnifyChanges('subtle', dock({ magnify: false }))).toEqual([
      { path: 'dock.magnify', value: true },
      { path: 'dock.magnifyScale', value: 1.3 },
      { path: 'dock.magnifyReach', value: 2 },
    ]);
    expect(magnifyChanges('large', dock())).toEqual([
      { path: 'dock.magnify', value: true },
      { path: 'dock.magnifyScale', value: 1.7 },
      { path: 'dock.magnifyReach', value: 2.6 },
    ]);
  });

  it('writes only the switch for Off, which keeps the numbers for the next time', () => {
    expect(magnifyChanges('off', dock())).toEqual([{ path: 'dock.magnify', value: false }]);
  });

  it('writes nothing for Custom while magnification is on, for the sliders are the numbers, and the switch when it was off', () => {
    expect(magnifyChanges('custom', dock())).toEqual([]);
    expect(magnifyChanges('custom', dock({ magnify: false }))).toEqual([{ path: 'dock.magnify', value: true }]);
  });
});

describe('the words of the row', () => {
  it('are Off, Subtle, Large and Custom in that order, and nothing else is one of them', () => {
    expect([...MAGNIFY_WORDS]).toEqual(['off', 'subtle', 'large', 'custom']);
    for (const word of MAGNIFY_WORDS) expect(isMagnification(word)).toBe(true);
    expect(isMagnification('huge')).toBe(false);
    expect(isMagnification('')).toBe(false);
  });
});
