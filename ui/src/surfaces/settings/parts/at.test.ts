// The arrow keys of a group of radio buttons, tried with stand-ins for the buttons: which one gets the focus and the click (which is what
// chooses it), where the ends lead, and which keys are left alone.

import { describe, expect, it, vi } from 'vitest';
import { arrows, arrowsFocus } from './at';

interface Radio {
  focus: ReturnType<typeof vi.fn>;
  click: ReturnType<typeof vi.fn>;
  parentElement: { querySelectorAll: () => Radio[] };
}

function group(count: number): Radio[] {
  const radios: Radio[] = [];
  const parent = { querySelectorAll: () => radios };
  for (let i = 0; i < count; i++) radios.push({ focus: vi.fn(), click: vi.fn(), parentElement: parent });
  return radios;
}

/** The key pressed on radio `at` of the group; what was done to the event comes back with it. `keys` is the handler that the group has. */
function press(radios: Radio[], at: number, key: string, mods: Partial<Record<'altKey' | 'ctrlKey' | 'metaKey', boolean>> = {}, keys = arrows) {
  const preventDefault = vi.fn();
  keys({ key, altKey: false, ctrlKey: false, metaKey: false, ...mods, currentTarget: radios[at], preventDefault } as unknown as KeyboardEvent);
  return {
    preventDefault,
    moved: radios.map((radio, i) => (radio.click.mock.calls.length > 0 ? i : -1)).filter((i) => i >= 0),
    focused: radios.map((radio, i) => (radio.focus.mock.calls.length > 0 ? i : -1)).filter((i) => i >= 0),
  };
}

describe('arrows', () => {
  it('focuses the next radio and clicks it, which is what chooses it, and keeps the key from scrolling the page', () => {
    const radios = group(4);
    const { preventDefault, moved } = press(radios, 1, 'ArrowRight');
    expect(moved).toEqual([2]);
    expect(radios[2]!.focus).toHaveBeenCalledTimes(1);
    expect(radios[2]!.focus.mock.invocationCallOrder[0]).toBeLessThan(radios[2]!.click.mock.invocationCallOrder[0]!);
    expect(preventDefault).toHaveBeenCalledTimes(1);
  });

  it('goes back with Up and Left, forward with Down and Right, and round at both ends', () => {
    expect(press(group(3), 1, 'ArrowLeft').moved).toEqual([0]);
    expect(press(group(3), 1, 'ArrowUp').moved).toEqual([0]);
    expect(press(group(3), 1, 'ArrowDown').moved).toEqual([2]);
    expect(press(group(3), 2, 'ArrowRight').moved).toEqual([0]);
    expect(press(group(3), 0, 'ArrowLeft').moved).toEqual([2]);
  });

  it('leaves other keys alone, and arrows pressed with Alt, Ctrl or Meta (browser and window shortcuts)', () => {
    for (const key of ['Tab', 'Enter', ' ', 'a', 'Home']) {
      const { preventDefault, moved } = press(group(3), 1, key);
      expect(moved, key).toEqual([]);
      expect(preventDefault, key).not.toHaveBeenCalled();
    }
    for (const mod of ['altKey', 'ctrlKey', 'metaKey'] as const) {
      const { preventDefault, moved } = press(group(3), 1, 'ArrowRight', { [mod]: true });
      expect(moved, mod).toEqual([]);
      expect(preventDefault, mod).not.toHaveBeenCalled();
    }
  });

  it('stays on a group of one: the only radio is chosen again, which changes nothing', () => {
    const radios = group(1);
    expect(press(radios, 0, 'ArrowRight').moved).toEqual([0]);
  });
});

describe('arrowsFocus', () => {
  it('moves the focus to the next radio and chooses nothing, which is left to Space and Enter', () => {
    const radios = group(4);
    const { preventDefault, moved, focused } = press(radios, 1, 'ArrowRight', {}, arrowsFocus);
    expect(focused).toEqual([2]);
    expect(moved).toEqual([]);
    expect(preventDefault).toHaveBeenCalledTimes(1);
  });

  it('goes the same ways as the arrows that choose, and round at both ends', () => {
    expect(press(group(3), 1, 'ArrowLeft', {}, arrowsFocus).focused).toEqual([0]);
    expect(press(group(3), 1, 'ArrowDown', {}, arrowsFocus).focused).toEqual([2]);
    expect(press(group(3), 2, 'ArrowRight', {}, arrowsFocus).focused).toEqual([0]);
    expect(press(group(3), 0, 'ArrowUp', {}, arrowsFocus).focused).toEqual([2]);
  });

  it('leaves the other keys and the arrows with Alt, Ctrl or Meta alone, so that Space and Enter reach the button', () => {
    for (const key of ['Tab', 'Enter', ' ']) {
      const { preventDefault, focused } = press(group(3), 1, key, {}, arrowsFocus);
      expect(focused, key).toEqual([]);
      expect(preventDefault, key).not.toHaveBeenCalled();
    }
    expect(press(group(3), 1, 'ArrowRight', { altKey: true }, arrowsFocus).focused).toEqual([]);
  });
});
