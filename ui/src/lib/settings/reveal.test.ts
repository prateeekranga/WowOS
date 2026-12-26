// What the window does on a page once a word has led to a row: scrolls to it, lights it for two seconds and puts the keyboard on its control.
// The elements are stand-ins that record what was done to them: there is no screen here, so how it looks and moves is seen in a browser.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initialState } from '../mock/data';
import { wayTo } from './go';
import { CONTROL, LIGHT_MS, controlOf, light, reveal, rowOf, unlight } from './reveal';

/** An element that remembers what was done to it. */
class Fake {
  attributes = new Set<string>();
  scrolled: ScrollIntoViewOptions[] = [];
  focused: FocusOptions[] = [];
  dataset: { at?: string };
  /** What `querySelector(CONTROL)` finds inside it. */
  inside: Fake | null = null;
  /** Whether it is a control itself (a list that is the row). */
  control = false;

  constructor(at?: string) {
    this.dataset = at === undefined ? {} : { at };
  }
  setAttribute(name: string) {
    this.attributes.add(name);
  }
  removeAttribute(name: string) {
    this.attributes.delete(name);
  }
  scrollIntoView(options: ScrollIntoViewOptions) {
    this.scrolled.push(options);
  }
  focus(options: FocusOptions) {
    this.focused.push(options);
  }
  matches(selector: string) {
    return selector === CONTROL && this.control;
  }
  querySelector(selector: string) {
    return selector === CONTROL ? this.inside : null;
  }
  get lit() {
    return this.attributes.has('data-lit');
  }
}

/** A page of rows, as `querySelectorAll('[data-at]')` finds them. */
const page = (...rows: Fake[]) => ({ querySelectorAll: (selector: string) => (selector === '[data-at]' ? rows : []) }) as unknown as ParentNode;
const as = (one: Fake) => one as unknown as HTMLElement;

/** A row with a switch in it. */
function row(at: string): Fake {
  const one = new Fake(at);
  one.inside = new Fake();
  return one;
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  unlight();
  vi.useRealTimers();
});

describe('lighting', () => {
  it('marks the element at once and takes the mark away after two seconds', () => {
    const one = new Fake();
    light(as(one));
    expect(one.lit).toBe(true);
    vi.advanceTimersByTime(LIGHT_MS - 1);
    expect(one.lit).toBe(true);
    vi.advanceTimersByTime(1);
    expect(one.lit).toBe(false);
    expect(LIGHT_MS).toBe(2000);
  });

  it('lights one element at a time: the next takes the mark from the one before and starts the two seconds again', () => {
    const first = new Fake();
    const second = new Fake();
    light(as(first));
    vi.advanceTimersByTime(1500);
    light(as(second));
    expect(first.lit).toBe(false);
    expect(second.lit).toBe(true);
    vi.advanceTimersByTime(1500);
    expect(second.lit).toBe(true);
    vi.advanceTimersByTime(500);
    expect(second.lit).toBe(false);
  });

  it('does not take a mark away twice, or from an element that has gone', () => {
    const one = new Fake();
    light(as(one));
    unlight();
    unlight();
    expect(one.lit).toBe(false);
    expect(() => vi.advanceTimersByTime(LIGHT_MS)).not.toThrow();
  });
});

describe('finding a row and its control', () => {
  it('finds a row by its name, exactly, and nothing for a name that is not on the page', () => {
    const a = row('dock.size');
    const b = row('dock.magnify');
    expect(rowOf(page(a, b), 'dock.magnify')).toBe(b);
    expect(rowOf(page(a, b), 'dock.mag')).toBeUndefined();
    expect(rowOf(page(a, b), 'dock')).toBeUndefined();
  });

  it('takes the first control in the row that a person could reach with Tab, or the row itself where it is the control', () => {
    const one = row('dock.size');
    expect(controlOf(as(one))).toBe(one.inside);
    const list = new Fake('corners.topLeft');
    list.control = true;
    expect(controlOf(as(list))).toBe(list);
  });

  it('leaves out of its choice what Tab skips and what cannot be pressed: one stop of a radio group, no disabled control', () => {
    expect(CONTROL).toContain('button:not(:disabled):not([tabindex="-1"])');
    expect(CONTROL).toContain('input:not(:disabled):not([tabindex="-1"])');
    expect(CONTROL).toContain('select:not(:disabled)');
    expect(CONTROL).toContain('[role="slider"]:not([tabindex="-1"])');
  });
});

describe('revealing', () => {
  it('brings the row to the middle, lights it and gives its control the keyboard, without letting the page jump', () => {
    const one = row('dock.size');
    reveal(page(one), undefined, { row: 'dock.size' }, false);
    expect(one.scrolled).toEqual([{ block: 'center', behavior: 'smooth' }]);
    expect(one.lit).toBe(true);
    expect(one.inside?.focused).toEqual([{ preventScroll: true }]);
  });

  it('goes without gliding when the person wants fewer animations', () => {
    const one = row('dock.size');
    reveal(page(one), undefined, { row: 'dock.size' }, true);
    expect(one.scrolled).toEqual([{ block: 'center', behavior: 'auto' }]);
    expect(one.lit).toBe(true);
  });

  it('lights the heading, and gives it the keyboard, when it is the heading that was asked for', () => {
    const heading = new Fake();
    reveal(page(row('dock.size')), as(heading), 'heading', false);
    expect(heading.lit).toBe(true);
    expect(heading.focused).toEqual([{ preventScroll: true }]);
    expect(heading.scrolled).toEqual([]);
  });

  it('lights the heading when the row is not on the page, which is a mistake of a page but must not leave the person with nothing', () => {
    const heading = new Fake();
    reveal(page(row('dock.size')), as(heading), { row: 'dock.nothing' }, false);
    expect(heading.lit).toBe(true);
    expect(heading.focused).toHaveLength(1);
  });

  it('lights the row and gives the keyboard to the heading when the row has nothing to put it on (its only control is switched off)', () => {
    const one = new Fake('dock.folders');
    const heading = new Fake();
    reveal(page(one), as(heading), { row: 'dock.folders' }, false);
    expect(one.lit).toBe(true);
    expect(heading.focused).toHaveLength(1);
    expect(heading.lit).toBe(false);
  });

  it('does nothing for a page that was only opened: it must not take the keyboard from where it is', () => {
    const one = row('dock.size');
    const heading = new Fake();
    reveal(page(one), as(heading), null, false);
    expect(one.lit).toBe(false);
    expect(one.scrolled).toEqual([]);
    expect(heading.focused).toEqual([]);
    expect(one.inside?.focused).toEqual([]);
  });

  it('does nothing, and does not fail, when there is neither the row nor a heading', () => {
    expect(() => reveal(page(), undefined, { row: 'dock.size' }, false)).not.toThrow();
    expect(() => reveal(page(), undefined, 'heading', false)).not.toThrow();
  });
});

describe('from a word to a lit row', () => {
  const open = ['general', 'appearance', 'bar', 'dock', 'search', 'corners', 'shortcuts', 'about'] as const;
  const info = { version: '1', safe: false, mode: 'full', taskbar: 'hidden', shortcut: 'on', overviewShortcut: 'on', appShortcut: 'on', winKey: true, undo: null } as const;

  it('lights and gives the keyboard to the row that was asked for, once its page is there', () => {
    const s = initialState();
    // Custom is chosen by values that are no preset, and only then is the row of the slider drawn.
    s.settings.dock.magnifyScale = 1.5;
    const rows = [row('dock.size'), row('dock.magnify'), row('dock.magnifyScale')];
    const way = wayTo('dock.magnifyScale', s, info, open);
    expect(way.page).toBe('dock');
    reveal(page(...rows), undefined, way.light, false);
    expect(rows.map((one) => one.lit)).toEqual([false, false, true]);
    expect(rows[2]!.inside?.focused).toHaveLength(1);
    expect(rows[1]!.inside?.focused).toHaveLength(0);
  });

  it('lights the row that decides when the row asked for is not there, and keeps the other rows dark', () => {
    const s = initialState();
    s.settings.dock.magnify = false;
    // The page does not draw the row that is away, which is what `when` says.
    const rows = [row('dock.size'), row('dock.magnify')];
    const way = wayTo('dock.magnifyScale', s, info, open);
    reveal(page(...rows), undefined, way.light, false);
    expect(rows.map((one) => one.lit)).toEqual([false, true]);
    expect(rows[1]!.inside?.focused).toHaveLength(1);
  });

  it('lights the Magnification row for the sliders of Custom while a preset is chosen, for there is no slider to light', () => {
    const rows = [row('dock.size'), row('dock.magnify')];
    const way = wayTo('dock.magnifyScale', initialState(), info, open);
    reveal(page(...rows), undefined, way.light, false);
    expect(rows.map((one) => one.lit)).toEqual([false, true]);
  });

  it('lights the heading for a row that is away for another reason, and gives it the keyboard', () => {
    const s = initialState();
    s.displays = s.displays.slice(0, 1);
    const heading = new Fake();
    const way = wayTo('bar.displays', s, info, open);
    reveal(page(row('bar.height')), as(heading), way.light, false);
    expect(heading.lit).toBe(true);
    expect(heading.focused).toHaveLength(1);
  });

  it('leaves the keyboard where it is for a word that is only a page', () => {
    const rows = [row('dock.size')];
    const heading = new Fake();
    reveal(page(...rows), as(heading), wayTo('dock', initialState(), info, open).light, false);
    expect(rows[0]!.lit).toBe(false);
    expect(heading.focused).toEqual([]);
  });
});
