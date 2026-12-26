// What stands in front of what on the stage is what the core does with the real windows. A wrong order cannot be seen, as the empty part of a frame shows
// what is behind it; but a press there goes to the frame in front.

import { describe, expect, it } from 'vitest';
import { initialState } from '../../lib/mock/data';
import { placePanel } from '../../lib/panel-place';
import { component } from '../../lib/settings/source';
import type { Rect } from '../../lib/types';

const stage = component('surfaces/stage/Stage.svelte');

/** How far in front the rule with this selector puts a frame. */
function layer(selector: string): number {
  const rule = new RegExp(`(?:^|\\})\\s*${selector.replaceAll('.', '\\.')} \\{[^}]*?z-index: (\\d+);`).exec(stage.style);
  if (!rule) throw new Error(`the stage has no layer for ${selector}`);
  return Number(rule[1]);
}

/** Which frame hears of a press at this point: the one in front of all that are there, whatever they draw at it. */
function pressed(frames: (Rect & { name: string; layer: number })[], x: number, y: number): string | undefined {
  const there = frames.filter((f) => x >= f.x && x < f.x + f.width && y >= f.y && y < f.y + f.height);
  return there.sort((a, b) => b.layer - a.layer)[0]?.name;
}

describe('the menu bar of the stage, with a menu open under a title', () => {
  const display = { x: 0, y: 0, width: 1280, height: 800 };
  const high = initialState().settings.bar.height;
  const pad = Number(/const PAD = (\d+);/.exec(component('surfaces/panel/Panel.svelte').script)![1]);
  // Two titles side by side, and the menu of the first of them.
  const title = (x: number) => ({ x, y: 0, width: 40, height: high });
  const [file, edit] = [title(60), title(100)];
  const menu = placePanel(file, 'below', 'start', { width: 240, height: 300 }, display);
  const panel = {
    name: 'Panel',
    x: menu.x - pad,
    y: menu.y - pad,
    width: menu.width + pad * 2,
    height: menu.height + pad * 2,
    layer: layer('.surface.panel'),
  };
  const bar = { ...display, name: 'Menu Bar', height: high, layer: layer('.surface.front') };

  it('hears of a press in the middle of that title, which closes the menu, and of the title beside it, which opens that one', () => {
    for (const one of [file, edit]) {
      const middle = [one.x + one.width / 2, high / 2] as const;
      expect(pressed([panel], ...middle), 'the frame of the menu is there too').toBe('Panel');
      expect(pressed([bar, panel], ...middle)).toBe('Menu Bar');
    }
    // The menu itself is under the bar, and there is nothing of the bar.
    expect(pressed([bar, panel], edit.x, menu.y + 4)).toBe('Panel');
  });

  it('is in front of what hangs under it and of no other panel, and behind what covers the display', () => {
    expect(stage.script).toContain("barInFront = from === 'bar' && anchor.side === 'below';");
    expect(stage.markup).toMatch(/<iframe\s+class=\{\['surface', \{ front: barInFront \}\]\}\s+title="Menu Bar"/);
    expect(layer('.surface')).toBeLessThan(layer('.surface.panel'));
    expect(layer('.surface.front')).toBeLessThan(layer('.surface.overlay'));
  });
});
