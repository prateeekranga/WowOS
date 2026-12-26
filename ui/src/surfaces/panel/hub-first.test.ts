// The first frame of a hub. The page of the panels is loaded once and stays up, and `Panel.svelte` measures a hub right after it is put on the page:
// so it has to be drawn with the look of the setting at once, and not with the one that was chosen when the page was loaded.

import { render } from 'svelte/server';
import { expect, it } from 'vitest';
import { initialState } from '../../lib/mock/data';
import { shell } from '../../lib/state.svelte';
import type { HubLook } from '../../lib/types';

// Loaded here and not in the test: the page is compiled first, and waits for its turn while all tests run, which is no part of what the test times.
shell.s = initialState();
shell.s.settings.hub.look = 'board';
const { default: Hub } = await import('./Hub.svelte');

it('draws the look of the setting in its first frame, also when the page was loaded with another one', () => {
  const first = (look: HubLook) => {
    shell.s!.settings.hub.look = look;
    return /data-look="(\w+)"/.exec(render(Hub, { props: { clear: null } }).body)?.[1];
  };
  // Both are here: Tiles is part of the file, and Board was loaded with it.
  expect(['board', 'tiles', 'board', 'tiles'].map((look) => first(look as HubLook))).toEqual(['board', 'tiles', 'board', 'tiles']);
});
