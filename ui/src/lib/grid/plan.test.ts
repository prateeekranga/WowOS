import { describe, expect, it } from 'vitest';
import { defaultSettings } from '../mock/data';
import { stripAt } from './dock';
import { gridShape, layOut, USUAL_GRID } from './layout';
import { planOf, wishesOf } from './plan';

const chosen = defaultSettings().appGrid;
const dock = stripAt({ x: 0, y: 960 - 75, width: 1536, height: 75 }, 1536);

describe('the plan of the App Grid', () => {
  it('has the usual wishes for a person who has chosen nothing, and for settings that are not there yet', () => {
    expect(wishesOf(chosen)).toEqual(USUAL_GRID);
    expect(wishesOf(undefined)).toEqual(USUAL_GRID);
    expect(wishesOf({ ...chosen, size: 'large', columns: 6, rows: 4, names: false })).toEqual({ size: 'large', columns: 6, rows: 4, names: false });
  });

  it('lays the grid out beside the dock that stays in view, as the grid does', () => {
    const plan = planOf(1536, 960, dock, chosen);
    expect(plan.dock).toBe(dock);
    expect(plan.taken).toEqual({ left: 0, right: 0, bottom: 75 });
    expect(plan.lay).toEqual(layOut(1536, 960, plan.taken, 'screen', USUAL_GRID));
    expect(plan.lay.shape).toEqual(gridShape(1536 * 0.88, plan.lay.deep));
  });

  it('keeps the dock out of it when the person asks for the display to be clear of it, and has no dock where there is none', () => {
    const clear = planOf(1536, 960, dock, { ...chosen, dock: false });
    expect(clear.dock).toBeNull();
    expect(clear.taken.bottom).toBe(0);
    expect(clear.lay.deep).toBeGreaterThan(planOf(1536, 960, dock, chosen).lay.deep);
    expect(planOf(1536, 960, null, chosen).dock).toBeNull();
  });

  it('puts a sheet in the middle for a window, and the choices into the cells of it', () => {
    const plan = planOf(1536, 960, dock, { ...chosen, frame: 'window', columns: 6, rows: 3 });
    expect(plan.lay.sheet).not.toBeNull();
    expect(plan.lay.shape).toMatchObject({ columns: 6, rows: 3 });
  });
});
