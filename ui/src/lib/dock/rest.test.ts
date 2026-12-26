import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { layoutDock, slotAt } from './layout';
import { defaultSettings } from '../mock/data';
import { dockGeometry } from './metrics';
import { NEXT_MS, REST_MS, Rest, placeOfIcon, shownIn } from './rest';

let asked: string[];
let rest: Rest;
const pass = (ms: number) => vi.advanceTimersByTime(ms);

beforeEach(() => {
  vi.useFakeTimers();
  asked = [];
  rest = new Rest((id) => asked.push(id));
});
afterEach(() => {
  rest.stop();
  vi.useRealTimers();
});

describe('resting the pointer on an icon', () => {
  it('asks for the windows of its app after a moment, once', () => {
    rest.pointer('notes');
    pass(REST_MS - 1);
    expect(asked).toEqual([]);
    pass(1);
    expect(asked).toEqual(['notes']);
    rest.shows('notes');
    pass(5000);
    expect(asked).toEqual(['notes']);
  });

  it('asks for nothing when the pointer only passes over', () => {
    for (const id of ['notes', 'mail', 'code', '']) {
      rest.pointer(id);
      pass(REST_MS - 1);
    }
    pass(5000);
    expect(asked).toEqual([]);
  });

  it('does not begin again when the same icon is reported again', () => {
    rest.pointer('notes');
    pass(300);
    rest.pointer('notes');
    pass(100);
    expect(asked).toEqual(['notes']);
  });

  it('goes to the next app sooner while the windows of one are on show', () => {
    rest.pointer('notes');
    pass(REST_MS);
    rest.shows('notes');
    rest.pointer('mail');
    pass(NEXT_MS - 1);
    expect(asked).toEqual(['notes']);
    pass(1);
    expect(asked).toEqual(['notes', 'mail']);
  });

  it('leaves them when the pointer comes back to the icon in time', () => {
    rest.pointer('notes');
    pass(REST_MS);
    rest.shows('notes');
    rest.pointer('');
    pass(50);
    rest.pointer('mail');
    pass(50);
    rest.pointer('notes');
    pass(5000);
    expect(asked).toEqual(['notes']);
  });

  it('leaves them while the pointer goes up to them across the icon of another app', () => {
    rest.moved(20);
    rest.pointer('notes');
    pass(REST_MS);
    rest.shows('notes');
    rest.pointer('mail');
    for (let up = 22; up < 50; up += 2) {
      pass(NEXT_MS - 10);
      rest.moved(up);
    }
    expect(asked).toEqual(['notes']);
    // It stays on that icon after all. Going down or trembling is not going up.
    pass(60);
    rest.moved(49);
    rest.moved(40);
    pass(60);
    expect(asked).toEqual(['notes', 'mail']);
  });

  it('is not put off by a pointer that rises before anything is on show', () => {
    rest.moved(20);
    rest.pointer('notes');
    for (let up = 22; up < 30; up += 2) {
      pass(REST_MS / 4);
      rest.moved(up);
    }
    expect(asked).toEqual(['notes']);
  });

  it('asks again when the pointer comes back after they have gone', () => {
    rest.pointer('notes');
    pass(REST_MS);
    rest.shows('notes');
    rest.pointer('');
    rest.shows('');
    rest.pointer('notes');
    pass(REST_MS);
    expect(asked).toEqual(['notes', 'notes']);
  });
});

describe('an icon that was clicked', () => {
  it('shows nothing until the pointer has been elsewhere', () => {
    rest.pointer('notes');
    pass(200);
    rest.clicked('notes');
    pass(5000);
    expect(asked).toEqual([]);
    rest.pointer('');
    rest.pointer('notes');
    pass(REST_MS);
    expect(asked).toEqual(['notes']);
  });

  it('also when its app has its first window only later', () => {
    // An app that is not running has no windows to show: the pointer is on nothing until it has one.
    rest.clicked('mail');
    pass(1400);
    rest.pointer('mail');
    pass(5000);
    expect(asked).toEqual([]);
  });

  it('is pressed again: the pointer counts as elsewhere while the button is down, and the click ends that', () => {
    rest.pointer('notes');
    rest.clicked('notes');
    rest.pointer('');
    rest.pointer('notes');
    rest.clicked('notes');
    pass(5000);
    expect(asked).toEqual([]);
  });
});

describe('windows that are put away while the pointer is still on the icon', () => {
  it('do not come back by themselves', () => {
    rest.pointer('notes');
    pass(REST_MS);
    rest.shows('notes');
    // Search was opened with its shortcut.
    rest.shows('');
    pass(5000);
    expect(asked).toEqual(['notes']);
    rest.pointer('mail');
    pass(REST_MS);
    expect(asked).toEqual(['notes', 'mail']);
  });
});

describe('what the core says about them', () => {
  it('is the id of an app, or nothing', () => {
    expect(shownIn({ id: 'notes' })).toBe('notes');
    for (const nothing of [{ id: null }, { id: 3 }, {}, null, undefined, 'notes', ['notes']]) expect(shownIn(nothing)).toBe('');
  });
});

describe('the place that belongs to an icon', () => {
  const geo = dockGeometry(defaultSettings().dock);
  const separators = [false, false, false, false, false, false, true, false, false];
  const still = layoutDock(separators, geo, null, 0);
  const frame = { edge: 'bottom', width: 1536, height: geo.windowDepth } as const;

  it('is the icon at its largest, with half the gap at either side', () => {
    const slot = still.slots[4]!;
    const place = placeOfIcon(slot, geo, frame);
    // The middle of the row of icons, which is the middle of the window.
    expect(place.x + place.width / 2).toBeCloseTo(768 + slot.start + 24);
    expect(place.width).toBe(48 + geo.gap);
    expect(place.height).toBeCloseTo(48 * 1.7);
    expect(place.y + place.height).toBeCloseTo(geo.windowDepth - geo.edge - geo.padBottom);
  });

  it('lies on its side when the dock is at the side', () => {
    const slot = still.slots[4]!;
    const left = placeOfIcon(slot, geo, { edge: 'left', width: 357, height: 884 });
    expect(left).toEqual({ x: geo.edge + geo.padBottom, y: 442 + slot.start - geo.gap / 2, width: 48 * 1.7, height: 48 + geo.gap });
    const right = placeOfIcon(slot, geo, { edge: 'right', width: 357, height: 884 });
    expect(right.x + right.width).toBeCloseTo(357 - geo.edge - geo.padBottom);
    expect([right.y, right.height]).toEqual([left.y, left.height]);
  });

  it('is where the pointer is on that icon and no other, however far the icons have grown', () => {
    for (const amount of [0, 0.5, 1]) {
      // Not on the very line between two icons, where a rounding error decides.
      for (let x = still.slots[0]!.start + 0.1; x < still.slots[8]!.start + 48; x += 0.5) {
        const under = slotAt(layoutDock(separators, geo, x, amount), x, geo.gap);
        const places = still.slots.map((slot) => placeOfIcon(slot, geo, { ...frame, width: 0 }));
        expect(places.findIndex((place) => x >= place.x && x < place.x + place.width)).toBe(under);
      }
    }
  });
});
