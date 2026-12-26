// Text that does not fit ends in an ellipsis. `overflow: hidden`, which is the usual way to that, also cuts what is above and below
// the line, and the font of this interface reaches a little below it: the feet of g, y and p came out flat. `overflow-x: clip` cuts
// the sides only. It does not let an item of a flex or a grid become smaller than its text, as `hidden` does, so that is said too.

import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const src = fileURLToPath(new URL('../../', import.meta.url));
const files = readdirSync(src, { recursive: true, encoding: 'utf8' }).filter((file) => file.endsWith('.svelte'));

describe('text that ends in an ellipsis', () => {
  const rules = files.flatMap((file) => {
    const style = (/<style>([\s\S]*)<\/style>/.exec(readFileSync(`${src}${file}`, 'utf8'))?.[1] ?? '').replace(/\/\*[\s\S]*?\*\//g, '');
    return [...style.matchAll(/([^{};]+)\{([^{}]*text-overflow: ellipsis[^{}]*)\}/g)].map((m) => ({ where: `${file}: ${m[1]!.trim()}`, rule: m[2]! }));
  });

  it('is found by this test', () => {
    expect(rules.length).toBeGreaterThan(12);
  });

  it('keeps the whole of its letters', () => {
    expect(rules.filter(({ rule }) => !/overflow-x: clip;/.test(rule) || /overflow: hidden/.test(rule)).map(({ where }) => where)).toEqual([]);
  });

  it('may be shorter than the text', () => {
    expect(rules.filter(({ rule }) => !/min-width: 0;/.test(rule)).map(({ where }) => where)).toEqual([]);
  });
});
