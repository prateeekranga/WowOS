// What the stand-in core says about displays: one, unless the stage is asked for two, and the main one's menu bar is the one it draws.

import { describe, expect, it } from 'vitest';
import { startMockCore } from './core';
import { secondDisplay } from './data';

describe('the stand-in displays', () => {
  const core = startMockCore();

  it('starts with the main display alone, and one menu bar for it', () => {
    expect(core.state.displays.map((d) => d.primary)).toEqual([true]);
    expect(core.state.glass.bars).toHaveLength(1);
  });

  it('gives a second display a place beside the first, and an id of its own', () => {
    const [main] = core.state.displays;
    expect(secondDisplay.primary).toBe(false);
    expect(secondDisplay.id).not.toBe(main!.id);
    expect(secondDisplay.bounds.x).toBe(main!.bounds.x + main!.bounds.width);
  });

  it('puts a new strip behind the main menu bar, and leaves the others and the dock as they are', () => {
    const { bars, dock } = core.state.glass;
    const further = { rev: 7, image: 'two', scheme: 'light' as const, material: 'liquid' as const, step: 'standard' as const, solid: null };
    core.patch({ glass: { bars: [bars[0]!, further], dock } });
    core.setGlass('bar', { image: 'one' });
    expect(core.state.glass.bars.map((bar) => bar.image)).toEqual(['one', 'two']);
    expect(core.state.glass.bars.map((bar) => bar.rev)).toEqual([bars[0]!.rev + 1, 7]);
    expect(core.state.glass.dock).toEqual(dock);

    core.setGlass('dock', { image: 'shelf' });
    expect(core.state.glass.dock).toEqual({ ...dock, image: 'shelf', rev: dock.rev + 1 });
    expect(core.state.glass.bars).toHaveLength(2);
  });

  it('has strips that follow a change of the glass at once where there is no stage to cut them again', () => {
    const { appearance, glass } = core.state;
    const image = glass.dock.image;
    core.patch({ appearance: { ...appearance, reduceTransparency: true } });
    expect(core.state.glass.dock).toMatchObject({ step: 'solid', image: null, rev: glass.dock.rev + 1 });
    core.patch({ appearance: { ...core.state.appearance, reduceTransparency: false } });
    expect(core.state.glass.dock).toMatchObject({ step: 'standard', image, rev: glass.dock.rev + 2 });
  });

  it('has the settings about displays, with the values of a new installation', () => {
    expect(core.state.settings.bar.displays).toBe('all');
    expect(core.state.settings.dock.display).toBe('main');
  });
});
