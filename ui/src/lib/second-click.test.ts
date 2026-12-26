import { beforeEach, describe, expect, it, vi } from 'vitest';
import { keepSecondClick } from './second-click';

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock('./bridge', () => ({ bridge: () => ({ invoke }) }));

const event = (type: string, detail: number) => ({ type, detail }) as MouseEvent;

describe('keepSecondClick', () => {
  beforeEach(() => invoke.mockClear());

  it('has the core take the click that may follow at the same place', () => {
    keepSecondClick(event('click', 1));
    // The release of the button over a menu's row has no count of clicks.
    keepSecondClick(event('pointerup', 0));
    expect(invoke.mock.calls).toEqual([['keep_second_click'], ['keep_second_click']]);
  });

  it('leaves alone what a key or an assistive tool did', () => {
    keepSecondClick(event('click', 0));
    expect(invoke).not.toHaveBeenCalled();
  });
});
