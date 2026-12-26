// What the panel of the newest files promises, pinned by reading its source: there is no DOM in these tests.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const here = fileURLToPath(new URL('.', import.meta.url));
const [newest, panel] = ['Newest.svelte', 'Panel.svelte'].map((name) => readFileSync(`${here}${name}`, 'utf8')) as [string, string];

describe('the newest files', () => {
  it('show a file large on Space, but leave Space to a button that is not a file', () => {
    expect(newest).toMatch(/e\.key === ' ' && files\.length > 0 && \(at >= 0 \|\| !\(document\.activeElement instanceof HTMLButtonElement\)\)/);
    expect(newest).toContain('if (look.open) look.follow(request.set, stop);');
  });

  it('put the preview away on Escape before the panel hears of the key', () => {
    expect(newest).toContain('<svelte:window onkeydown={onKey} onkeydowncapture={onEscape} />');
    expect(newest).toMatch(/if \(e\.key !== 'Escape' \|\| !look\.open\) return;\s*e\.stopPropagation\(\);/);
    // The panel listens on the way back, which the key then does not come.
    expect(panel).toMatch(/<svelte:window .*onkeydown=\{onKey\} /);
  });

  it('have a small button for the mouse only, which a finger cannot press by accident', () => {
    expect(newest).toMatch(/class="eye"\s+tabindex="-1"\s+aria-hidden="true"/);
    expect(newest).toMatch(/pointerType === 'touch'\) open\(i, false\);/);
  });
});
