// The symbols: each name is drawn once, whether it stands in Glyph.svelte or in the file of an area (the spread that joins them would let the
// later one silently replace the earlier), and what is drawn is a plain drawing.

import { describe, expect, it } from 'vitest';
import { component } from '../../settings/source';
import { barShapes } from './bar';
import { hubShapes } from './hub';
import { line } from './line';

const glyph = component('lib/ui/Glyph.svelte');

/** The names of the symbols written in Glyph.svelte itself, in the order written. */
function core(): string[] {
  const block = /const common = \{([\s\S]*?)\n {2}\} as const/.exec(glyph.script)?.[1] ?? '';
  return [...block.matchAll(/^ {4}(\w+): /gm)].map((m) => m[1]!);
}

describe('the symbols', () => {
  it('has each name once, in Glyph.svelte and in the files of the areas together', () => {
    const names = [...core(), ...Object.keys(hubShapes), ...Object.keys(barShapes)];
    expect(names.length).toBeGreaterThan(25);
    expect(names.filter((name, at) => names.indexOf(name) !== at)).toEqual([]);
  });

  it('has the symbols of the Settings tabs', () => {
    for (const name of ['gear', 'sun', 'picture', 'bar', 'equals', 'search', 'hub', 'corners', 'bolt', 'logo']) expect(core(), name).toContain(name);
  });

  it('joins the files of the areas into the names that can be asked for', () => {
    expect(glyph.script).toMatch(/const shapes = \{ \.\.\.common, \.\.\.hubShapes, \.\.\.barShapes \}/);
  });

  it('draws with the shared line, and puts nothing active into a drawing', () => {
    for (const drawing of [...Object.values(hubShapes), ...Object.values(barShapes)]) {
      expect(drawing).not.toMatch(/<script|on\w+=|href=/i);
    }
    expect(line).toContain('stroke="currentColor"');
    expect(line).toContain('fill="none"');
  });
});
