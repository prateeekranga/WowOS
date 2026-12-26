import { describe, expect, it } from 'vitest';
import {
  GAP,
  ICON,
  LEAST_WIDTH,
  NAME_FOOT,
  NAME_GAP,
  NAME_HEIGHT,
  PAD,
  SMALLEST,
  TIGHTEST,
  firstShown,
  iconLeft,
  layoutSwitcher,
  moveOn,
  nameLeft,
} from './switcher';

describe('the sheet of the App Switcher', () => {
  it('has icons of 72 pixels with 12 between them and 20 round them', () => {
    const layout = layoutSwitcher(7, 1382);
    const height = PAD + ICON + NAME_GAP + NAME_HEIGHT + NAME_FOOT;
    expect(layout).toEqual({ icon: ICON, gap: GAP, fits: 7, left: PAD, width: 2 * PAD + 7 * ICON + 6 * GAP, height });
    expect(iconLeft(layout, 0)).toBe(PAD);
    expect(iconLeft(layout, 3)).toBe(PAD + 3 * (ICON + GAP));
  });

  it('makes the icons smaller when they do not fit, and never makes a second row', () => {
    const room = 1382;
    for (const count of [2, 7, 13, 14, 20, 30, 40]) {
      const layout = layoutSwitcher(count, room);
      expect(layout.fits, `${count} apps`).toBe(count);
      expect(layout.width, `${count} apps`).toBeLessThanOrEqual(room);
      expect(layout.icon).toBeLessThanOrEqual(ICON);
      expect(layout.icon).toBeGreaterThanOrEqual(SMALLEST);
    }
    expect(layoutSwitcher(20, room).icon).toBeLessThan(ICON);
    expect(layoutSwitcher(13, room).icon).toBe(ICON);
  });

  it('shrinks the room between the icons only when the icons are at their smallest', () => {
    const many = layoutSwitcher(40, 1382);
    expect(many).toMatchObject({ icon: SMALLEST, gap: 5 });
    expect(many.width).toBeLessThanOrEqual(1382);
  });

  it('is never wider than the room: of a row that cannot fit it shows as many icons as do', () => {
    for (const [count, room] of [[60, 1382], [53, 1728], [30, 819], [200, 460], [9, 240]] as const) {
      const layout = layoutSwitcher(count, room);
      expect(layout, `${count} apps in ${room}`).toMatchObject({ icon: SMALLEST, gap: TIGHTEST });
      expect(layout.fits).toBeLessThan(count);
      expect(layout.width).toBeLessThanOrEqual(room);
      // One more would not have fitted.
      expect(layout.width + SMALLEST + TIGHTEST).toBeGreaterThan(room);
      expect(iconLeft(layout, layout.fits - 1) + SMALLEST).toBeLessThanOrEqual(layout.width - PAD);
    }
  });

  it('goes on with the choice when the row does not fit, by as little as shows the chosen one and its neighbours', () => {
    const layout = layoutSwitcher(60, 1382);
    const { fits } = layout;
    expect(fits).toBe(42);
    const first = (selected: number, before: number) => firstShown(layout, 60, selected, before);
    // Nothing moves while the choice and the ones beside it are in sight.
    expect(first(1, 0)).toBe(0);
    expect(first(fits - 2, 0)).toBe(0);
    expect(first(30, 5)).toBe(5);
    // The one after the chosen one comes into sight, and the one before it on the way back.
    expect(first(fits - 1, 0)).toBe(1);
    expect(first(5, 5)).toBe(4);
    // At either end there is no neighbour, and no empty place.
    expect(first(59, 1)).toBe(60 - fits);
    expect(first(0, 60 - fits)).toBe(0);
    // Every app can be reached and is then in sight, whichever way the choice goes round.
    for (const step of [1, -1]) {
      let before = 0;
      for (let i = 0, at = 0; i < 130; i++, at = (at + step + 60) % 60) {
        before = first(at, before);
        expect(at - before, `the app at ${at}`).toBeGreaterThanOrEqual(0);
        expect(at - before, `the app at ${at}`).toBeLessThan(fits);
      }
    }
  });

  it('begins with the first app when all of them fit, and with room for one shows the chosen one', () => {
    expect(firstShown(layoutSwitcher(7, 1382), 7, 6, 0)).toBe(0);
    expect(firstShown(layoutSwitcher(0, 1382), 0, 0, 0)).toBe(0);
    const narrow = layoutSwitcher(5, 0);
    expect(narrow.fits).toBe(1);
    expect([0, 1, 4].map((at) => firstShown(narrow, 5, at, 2))).toEqual([0, 1, 4]);
  });

  it('is as high as its icons are large, so that smaller icons make a thinner sheet', () => {
    expect(layoutSwitcher(20, 1382).height).toBeLessThan(layoutSwitcher(3, 1382).height);
  });

  it('has a sheet for one app or none, and for a room that is not there', () => {
    expect(layoutSwitcher(0, 1000).width).toBe(LEAST_WIDTH);
    expect(layoutSwitcher(1, 1000).width).toBe(LEAST_WIDTH);
    expect(layoutSwitcher(5, 0).icon).toBe(SMALLEST);
  });

  it('is wide enough for the name of an app that is alone on it, with its icon in the middle', () => {
    const one = layoutSwitcher(1, 1000);
    expect(iconLeft(one, 0) + ICON / 2).toBe(one.width / 2);
    expect(nameLeft(one, 0, 130)).toBe((one.width - 130) / 2);
    // Two are in the middle as well, and three need more than that.
    expect(iconLeft(layoutSwitcher(2, 1000), 0)).toBe((LEAST_WIDTH - 2 * ICON - GAP) / 2);
    expect(layoutSwitcher(3, 1000)).toMatchObject({ left: PAD, width: 2 * PAD + 3 * ICON + 2 * GAP });
    // Never wider than the room for that.
    expect(layoutSwitcher(1, 200).width).toBe(200);
  });

  it('puts the name under the middle of its icon and holds it inside the glass', () => {
    const layout = layoutSwitcher(7, 1382);
    expect(nameLeft(layout, 3, 100)).toBe(iconLeft(layout, 3) + ICON / 2 - 50);
    expect(nameLeft(layout, 0, 300)).toBe(PAD);
    expect(nameLeft(layout, 6, 300)).toBe(layout.width - PAD - 300);
    expect(nameLeft(layout, 0, 5000)).toBe(PAD);
  });
});

describe('the choice', () => {
  it('goes round on a new press and stops at the end on a held key, as the core does', () => {
    expect(moveOn(3, 0, false, false)).toBe(1);
    expect(moveOn(3, 2, false, false)).toBe(0);
    expect(moveOn(3, 2, false, true)).toBe(2);
    expect(moveOn(3, 0, true, false)).toBe(2);
    expect(moveOn(3, 0, true, true)).toBe(0);
    expect(moveOn(3, 2, true, false)).toBe(1);
    expect(moveOn(1, 0, false, false)).toBe(0);
    expect(moveOn(0, 0, true, false)).toBe(0);
  });
});
