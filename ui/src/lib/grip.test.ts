import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { GAP, Grip, HOLD } from './grip.svelte';

/** A slider with a core that is told of levels and answers when the test says so. */
function slider() {
  const told: number[] = [];
  return { told, grip: new Grip((level) => told.push(level), Date.now) };
}

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

describe('a slider that is let go of', () => {
  it('tells the core the last level at once, and nothing after it', () => {
    const { told, grip } = slider();
    grip.take(1, 0.3, false);
    grip.drag(1, 0.4);
    grip.drag(1, 0.52);
    expect(told, 'the first at once, the others wait for their turn').toEqual([0.3]);
    grip.drop(1, 0.3);
    expect(told, 'only the newest of those that waited').toEqual([0.3, 0.52]);
    vi.advanceTimersByTime(10 * HOLD);
    expect(told).toEqual([0.3, 0.52]);
  });

  it('is no longer held, and shows what was asked for until the core says the same', () => {
    const { grip } = slider();
    grip.take(1, 0.3, false);
    grip.drag(1, 0.6);
    expect([grip.held, grip.asked]).toEqual([true, 0.6]);
    grip.drop(1, 0.3);
    expect([grip.held, grip.asked]).toEqual([false, 0.6]);
    grip.heard(0.45);
    expect(grip.asked, 'a level on the way there').toBe(0.6);
    grip.heard(0.6);
    expect(grip.asked).toBeNull();
  });

  it('gives up waiting for a core that never says the same', () => {
    const { grip } = slider();
    grip.take(1, 0.6, false);
    grip.drop(1, 0.3);
    vi.advanceTimersByTime(HOLD - 1);
    expect(grip.asked).toBe(0.6);
    vi.advanceTimersByTime(1);
    expect(grip.asked).toBeNull();
  });

  it('does not wait when the core is there already', () => {
    const { grip } = slider();
    grip.take(1, 0.6, false);
    grip.drop(1, 0.6);
    expect(grip.asked).toBeNull();
  });
});

describe('a slider that is held', () => {
  it('belongs to one pointer: another moves nothing and lets go of nothing', () => {
    const { told, grip } = slider();
    grip.take(1, 0.3, false);
    vi.advanceTimersByTime(GAP);
    grip.drag(2, 0.9);
    grip.drop(2, 0.9);
    expect([told, grip.held, grip.asked]).toEqual([[0.3], true, 0.3]);
  });

  it('shows the hand and not the core, whatever the core says meanwhile', () => {
    const { grip } = slider();
    grip.take(1, 0.3, false);
    grip.heard(0.3);
    expect(grip.asked).toBe(0.3);
  });

  it('is not let go of by the wait of the grab before, nor by that of a key', () => {
    const { grip } = slider();
    grip.take(1, 0.6, false);
    grip.drop(1, 0.3);
    vi.advanceTimersByTime(HOLD - 10);
    grip.take(1, 0.7, false);
    vi.advanceTimersByTime(HOLD);
    expect(grip.asked, 'the wait of the grab before').toBe(0.7);
    grip.step(0.75);
    vi.advanceTimersByTime(2 * HOLD);
    expect(grip.asked, 'the wait of the key').toBe(0.75);
  });

  it('tells the core twenty times a second at most', () => {
    const { told, grip } = slider();
    grip.take(1, 0, false);
    for (let ms = 1; ms <= 1000; ms++) {
      vi.advanceTimersByTime(1);
      grip.drag(1, ms / 1000);
    }
    expect(told.length).toBeLessThanOrEqual(1000 / GAP + 1);
    expect(told.length).toBeGreaterThan(15);
  });
});

describe('a press on the knob', () => {
  it('leaves the level where it is and tells the core nothing', () => {
    const { told, grip } = slider();
    grip.take(1, 0.42, true);
    expect([grip.held, grip.asked]).toEqual([true, 0.42]);
    grip.drag(1, 0.42);
    grip.drop(1, 0.42);
    vi.advanceTimersByTime(10 * HOLD);
    expect([told, grip.held, grip.asked]).toEqual([[], false, null]);
  });

  it('is where a drag goes on from', () => {
    const { told, grip } = slider();
    grip.take(1, 0.42, true);
    grip.drag(1, 0.45);
    grip.drop(1, 0.42);
    expect(told).toEqual([0.45]);
  });
});

describe('a slider moved by keys', () => {
  it('shows and tells each step, and lets the core have the last word after a while', () => {
    const { told, grip } = slider();
    grip.step(0.5);
    vi.advanceTimersByTime(GAP);
    grip.step(0.55);
    expect([told, grip.asked, grip.held]).toEqual([[0.5, 0.55], 0.55, false]);
    vi.advanceTimersByTime(HOLD);
    expect(grip.asked).toBeNull();
  });
});

it('a slider that goes away tells what was still waiting, once', () => {
  const { told, grip } = slider();
  grip.take(1, 0.3, false);
  grip.drag(1, 0.4);
  grip.end();
  vi.advanceTimersByTime(10 * HOLD);
  expect(told).toEqual([0.3, 0.4]);
});
