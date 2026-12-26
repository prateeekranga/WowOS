// What the page of All Windows promises, read from its source: a page cannot be drawn in these tests. The sums behind it are tested in
// `lib/overview.test.ts`.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { en } from '../../lib/strings/en';

const page = readFileSync(fileURLToPath(new URL('Overview.svelte', import.meta.url)), 'utf8');

describe('All Windows', () => {
  it('has a line for a screen reader that is there from the start, and fills it when the view shows without a window or loses its last one', () => {
    expect(page).toContain(`<p class="none" role="status">{visible && current && cards.length === 0 ? t('overview.none') : ''}</p>`);
    // Not made together with its words: a reader hears what changes in a line that it knows.
    expect(page).not.toMatch(/\{#if[^}]*\}\s*<p class="none"/);
    expect(en['overview.none']).toBe('No open windows');
  });

  it('takes no press with that line, which lies over the whole view', () => {
    expect(page).toMatch(/\.none \{[^}]*inset: 0;[^}]*pointer-events: none;/);
  });
});
