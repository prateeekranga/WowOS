import { describe, expect, it } from 'vitest';
import { entryOf } from '../settings/table';
import { LOOKS, LOOK_NAMES, changesFor, isLook, lookOfDock, type LookValues } from './looks';

const keys = Object.keys(LOOKS.shelf) as (keyof LookValues)[];
const usual = Object.fromEntries(keys.map((key) => [key, entryOf(`dock.${key}`)!.default])) as unknown as LookValues;

describe('the four looks', () => {
  it('are the four of the contract, with its values', () => {
    expect(LOOK_NAMES).toEqual(['shelf', 'capsule', 'ledge', 'bare']);
    expect(LOOKS.shelf).toEqual({ shelf: 'free', edgeGap: 6, roundness: 32, spacing: 1, glass: 'same' });
    expect(LOOKS.capsule).toEqual({ shelf: 'free', edgeGap: 10, roundness: 50, spacing: 1.5, glass: 'thin' });
    expect(LOOKS.ledge).toEqual({ shelf: 'edge', edgeGap: 6, roundness: 22, spacing: 1, glass: 'dense' });
    expect(LOOKS.bare).toEqual({ shelf: 'none', edgeGap: 6, roundness: 32, spacing: 1, glass: 'same' });
  });

  it('start with the dock as it is out of the box, so that a new person sees the first card chosen', () => {
    expect(LOOKS.shelf).toEqual(usual);
    expect(lookOfDock(usual)).toBe('shelf');
  });

  it('keep every value inside what the core takes: a word of the table, a number in its range and on its step', () => {
    for (const name of LOOK_NAMES) {
      for (const key of keys) {
        const entry = entryOf(`dock.${key}`)!;
        const value = LOOKS[name][key];
        const at = `${name}: dock.${key} = ${value}`;
        if (entry.type === 'word') expect(entry.words, at).toContain(value);
        else {
          expect(value as number, at).toBeGreaterThanOrEqual(entry.min!);
          expect(value as number, at).toBeLessThanOrEqual(entry.max!);
          if (entry.step) expect(((value as number) - entry.min!) % entry.step, at).toBe(0);
        }
      }
    }
  });

  it('differ from each other, so that no two cards can both be chosen', () => {
    const texts = LOOK_NAMES.map((name) => JSON.stringify(LOOKS[name]));
    expect(new Set(texts).size).toBe(LOOK_NAMES.length);
  });
});

describe('which look is chosen', () => {
  it('is each one for its own values, and the dock around them is of no matter', () => {
    for (const name of LOOK_NAMES) expect(lookOfDock({ ...LOOKS[name], ...{ size: 72 } } as LookValues), name).toBe(name);
  });

  it('is none once one value is moved off: the person has made a look of their own', () => {
    for (const name of LOOK_NAMES) {
      expect(lookOfDock({ ...LOOKS[name], roundness: LOOKS[name].roundness + 1 }), `${name} rounder`).toBeNull();
      expect(lookOfDock({ ...LOOKS[name], spacing: LOOKS[name].spacing + 0.25 }), `${name} wider`).toBeNull();
      expect(lookOfDock({ ...LOOKS[name], edgeGap: LOOKS[name].edgeGap + 1 }), `${name} further`).toBeNull();
    }
    expect(lookOfDock({ ...LOOKS.shelf, glass: 'clear' })).toBeNull();
    expect(lookOfDock({ ...LOOKS.capsule, glass: 'same' })).toBeNull();
  });
});

describe('what a click on a card writes', () => {
  it('is the five settings of the look and nothing else, each once, under the names of the table', () => {
    for (const name of LOOK_NAMES) {
      const changes = changesFor(name);
      expect(changes.map((one) => one.path).sort(), name).toEqual(keys.map((key) => `dock.${key}`).sort());
      for (const one of changes) expect(entryOf(one.path), one.path).toBeDefined();
      expect(Object.fromEntries(changes.map((one) => [one.path, one.value])), name).toEqual(
        Object.fromEntries(keys.map((key) => [`dock.${key}`, LOOKS[name][key]])),
      );
    }
  });

  it('puts the look in force whatever the dock was: writing it and reading it back names it', () => {
    for (const from of LOOK_NAMES) {
      for (const to of LOOK_NAMES) {
        const dock = { ...LOOKS[from] } as Record<string, unknown>;
        for (const one of changesFor(to)) dock[one.path.replace('dock.', '')] = one.value;
        expect(lookOfDock(dock as unknown as LookValues), `${from} to ${to}`).toBe(to);
      }
    }
  });

  it('knows the names of the looks and no other word', () => {
    expect(LOOK_NAMES.every(isLook)).toBe(true);
    expect(isLook('floating')).toBe(false);
    expect(isLook('')).toBe(false);
  });
});
