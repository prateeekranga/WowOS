// A window of its own shows each panel, the previews over the dock, Quick Preview and Search, and is a little larger than what it
// shows: the shadow has only that room (`PAD` in the four pages). One that is larger is cut off, which is seen as a faint rectangle.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const here = fileURLToPath(new URL('.', import.meta.url));
const css = readFileSync(`${here}app.css`, 'utf8');

/** How far a shadow reaches on the side where it reaches farthest: `x y blur? spread? colour`. */
function reach(shadow: string): number {
  const [x = 0, y = 0, blur = 0, spread = 0] = shadow.split('rgb')[0]!.trim().split(/\s+/).map(Number.parseFloat);
  return Math.max(Math.abs(x), Math.abs(y)) + blur + spread;
}

describe('the shadow of a panel', () => {
  const values = [...css.matchAll(/--shadow-panel:\s*(\d[^;]*);/g)].map((found) => found[1]!);

  it.each(['panel/Panel.svelte', 'previews/Previews.svelte', 'quick/Quick.svelte', 'search/Search.svelte'])('ends inside the window of %s', (page) => {
    const room = Number(/const PAD = (\d+);/.exec(readFileSync(`${here}surfaces/${page}`, 'utf8'))?.[1]);
    expect(room).toBeGreaterThan(0);
    // One for each scheme.
    expect(values).toHaveLength(2);
    for (const value of values) {
      const shadows = value.split(/,\s*(?=\d)/);
      expect(shadows).toHaveLength(3);
      for (const shadow of shadows) expect(reach(shadow)).toBeLessThanOrEqual(room);
    }
  });
});
