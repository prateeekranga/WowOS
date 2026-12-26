import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { defaultSettings } from '../mock/data';
import type { Settings } from '../types';
import { DOCK_GAP, LEAST_ROWS, MOST_ROWS, PANE_WIDTH, SEARCH_PAD, SIZES, TYPE, dockTopOf, lineHeight, listHeight, rowsShown, searchBox, type ListRoom } from './box';

/** One example of `search_box_cases.json`, which the core's tests read as well: the display, what the settings ask of Search, and what comes of it. */
interface Case {
  name: string;
  display: { bounds: [number, number, number, number]; scale: number; barBottom: number | null };
  search: Partial<Settings['search']>;
  expect: { window: { left: number; top: number; right: number; bottom: number }; box: { width: number; height: number; top: number } };
}
const cases: Case[] = JSON.parse(readFileSync(fileURLToPath(new URL('../../../../crates/wowos-shell/src/search_box_cases.json', import.meta.url)), 'utf8'));
const usual = (): Settings['search'] => defaultSettings().search;
const rect = ([left, top, right, bottom]: [number, number, number, number]) => ({ x: left, y: top, width: right - left, height: bottom - top });

describe('searchBox', () => {
  it('reads the table of cases that the core is held to, so the window it puts up and the box the page draws cannot drift apart', () => {
    expect(cases.length).toBeGreaterThanOrEqual(20);
    for (const { name, display, search, expect: wanted } of cases) {
      const found = searchBox(rect(display.bounds), display.scale, display.barBottom, { ...usual(), ...search });
      const { left, top, right, bottom } = wanted.window;
      expect(found.window, name).toEqual({ x: left, y: top, width: right - left, height: bottom - top });
      expect([found.width, found.height, found.top], name).toEqual([wanted.box.width, wanted.box.height, wanted.box.top]);
    }
  });

  it('is the window it always was for a person who has chosen nothing: 680 by 520 and room for the shadow, a fifth of the way down', () => {
    for (const [scale, bounds] of [[1.25, { x: 0, y: 0, width: 1920, height: 1200 }], [1, { x: -1080, y: -300, width: 1080, height: 1920 }]] as const) {
      const { window, width, height } = searchBox(bounds, scale, bounds.y + 28, usual());
      expect([width, height]).toEqual([680, 520]);
      expect(window.width).toBe(Math.round(736 * scale));
      expect(window.height).toBe(Math.round(576 * scale));
      expect(window.y).toBe(bounds.y + Math.round(bounds.height * 0.19) - Math.round(SEARCH_PAD * scale));
    }
  });

  it('holds a wide, tall box inside a display that is too small for it, and gives rows that no setting can hold the nearest it has', () => {
    const small = { x: 0, y: 0, width: 800, height: 600 };
    const { window } = searchBox(small, 1, 24, { ...usual(), size: 'large', rows: 12, look: 'preview' });
    expect(window.x).toBe(0);
    expect(window.width).toBe(800);
    expect(window.y + window.height).toBeLessThanOrEqual(600);
    const rows = (n: number) => searchBox(small, 1, 24, { ...usual(), rows: n }).height;
    expect(rows(1)).toBe(SIZES.usual.field + LEAST_ROWS * SIZES.usual.row + 24);
    expect(rows(99)).toBe(SIZES.usual.field + MOST_ROWS * SIZES.usual.row + 24);
  });

  it('puts the box under the bar, at a fifth of the way down or at a third, and keeps the window on its display', () => {
    const display = { x: 0, y: 0, width: 1536, height: 960 };
    const top = (place: Settings['search']['place']) => searchBox(display, 1, 28, { ...usual(), place }).top;
    expect(top('bar')).toBe(28 + 12);
    expect(top('high')).toBeCloseTo(960 * 0.19, 0);
    expect(top('middle')).toBeCloseTo(960 * 0.36, 0);
    expect(searchBox(display, 1, null, { ...usual(), place: 'bar' }).window.y).toBeGreaterThanOrEqual(0);
  });
});

describe('the type of each size', () => {
  it('is the type that Search always drew at the usual size, and grows from small to large without a row that cannot hold its picture', () => {
    expect(TYPE.usual).toEqual({ input: 22, mark: 22, title: 14.5, aside: 12.5, kind: 12, sum: 19, picture: 28, symbol: 26 });
    for (const key of Object.keys(TYPE.usual) as (keyof typeof TYPE.usual)[]) {
      expect(TYPE.small[key], key).toBeLessThan(TYPE.usual[key]);
      expect(TYPE.usual[key], key).toBeLessThan(TYPE.large[key]);
    }
    // A row has a little room above and below its picture, whichever the size.
    for (const word of ['small', 'usual', 'large'] as const) expect(TYPE[word].picture + 8, word).toBeLessThanOrEqual(SIZES[word].row);
  });

  it('has the pane as wide as the width that the look with a preview adds to the window', () => {
    const display = { x: 0, y: 0, width: 1920, height: 1080 };
    const wide = (look: Settings['search']['look']) => searchBox(display, 1, 28, { ...usual(), look }).width;
    expect(wide('preview') - wide('list')).toBe(PANE_WIDTH);
  });
});

describe('the list in the box', () => {
  const asked = (over: Partial<ListRoom> = {}): ListRoom => ({ rows: 10, row: 44, field: 56, windowHeight: null, dockTop: null, ...over });

  it('shows the rows that were asked for where nothing is in the way, so a person who changes nothing sees what they always saw', () => {
    expect(rowsShown(asked())).toBe(10);
    expect(listHeight(asked())).toBe(10 * 44 + 12);
    // The window is as high as the box and its room: nothing is cut.
    const { window, height } = searchBox({ x: 0, y: 0, width: 1536, height: 960 }, 1, 28, usual());
    expect(rowsShown(asked({ windowHeight: window.height }))).toBe(10);
    expect(height).toBe(520);
  });

  it('cuts the list to whole rows where the display ends, and to whole rows above the dock, and never shows less than one row', () => {
    // Large and in the middle on 1280 by 800: the window ends with the display, 540 high, and the box began 28 down.
    const large = { rows: 12, row: SIZES.large.row, field: SIZES.large.field };
    expect(rowsShown(asked({ ...large, windowHeight: 540 }))).toBe(8);
    // The dock is a shelf and its room (70) at the bottom: it begins 730 down the display, which is 470 down the window.
    expect(rowsShown(asked({ ...large, windowHeight: 540, dockTop: 470 }))).toBe(7);
    expect(listHeight(asked({ ...large, windowHeight: 540, dockTop: 470 }))).toBe(7 * 50 + 12);
    // The box then ends above the dock, with the air that the shadow needs.
    expect(SEARCH_PAD + large.field + listHeight(asked({ ...large, windowHeight: 540, dockTop: 470 }))).toBeLessThanOrEqual(470 - DOCK_GAP);
    // No room at all is a row, not a line.
    expect(rowsShown(asked({ ...large, windowHeight: 100, dockTop: 20 }))).toBe(1);
    expect(rowsShown(asked({ ...large, dockTop: -400 }))).toBe(1);
    // Never more than were asked for.
    expect(rowsShown(asked({ rows: 6, dockTop: 5000 }))).toBe(6);
  });

  it('counts a line of words between the rows, so that the last row is whole under a heading as well', () => {
    const heading = (over: number) => ({ over, height: lineHeight('heading', TYPE.usual.aside) });
    // 408 of room for 12 rows of 44: nine of them, or eight and the heading.
    const tight = asked({ rows: 12, windowHeight: 56 + 56 + 12 + 408 });
    expect(rowsShown(tight)).toBe(9);
    expect(listHeight(tight)).toBe(9 * 44 + 12);
    expect(listHeight(tight, heading(3))).toBeCloseTo(8 * 44 + 25.95 + 12, 5);
    expect(listHeight(tight, heading(0))).toBeCloseTo(8 * 44 + 25.95 + 12, 5);
    // A heading that would be the last thing to be seen, with no row under it, is below the end of the list, and so is one further down.
    expect(listHeight(tight, heading(8))).toBe(8 * 44 + 12);
    expect(listHeight(tight, heading(9))).toBe(9 * 44 + 12);
    // For every room: never more than there is, and what is seen ends with a whole row.
    for (const size of ['small', 'usual', 'large'] as const) {
      const { row, field } = SIZES[size];
      for (const is of ['heading', 'note'] as const) {
        const height = lineHeight(is, TYPE[size].aside);
        for (let room = row; room < row * 13; room += 7) {
          for (let over = 0; over < 12; over++) {
            const high = listHeight({ rows: 12, row, field, windowHeight: SEARCH_PAD * 2 + field + 12 + room, dockTop: null }, { over, height }) - 12;
            const [plain, under] = [high / row, (high - height) / row];
            const at = `${size} ${is} ${room} ${over}`;
            expect(high <= room + 1e-6 || high === row, at).toBe(true);
            expect(Math.abs(plain - Math.round(plain)) < 1e-6 ? plain <= Math.max(1, over) + 1e-6 : Math.abs(under - Math.round(under)) < 1e-6 && under > over, at).toBe(true);
          }
        }
      }
    }
  });

  it('knows the height of such a line from the style that draws it', () => {
    const css = readFileSync(fileURLToPath(new URL('../../surfaces/search/Search.svelte', import.meta.url)), 'utf8');
    expect(css).toMatch(/\.heading,\s*\.note \{\s*padding: 8px 10px 3px;\s*font-size: calc\(var\(--aside\) - 1px\);\s*line-height: 1\.3;/);
    expect(css).toMatch(/\.note \{\s*padding-bottom: 6px;\s*font-size: var\(--aside\);\s*\}/);
    expect(lineHeight('heading', 12.5)).toBeCloseTo(8 + 11.5 * 1.3 + 3, 5);
    expect(lineHeight('note', 12.5)).toBeCloseTo(8 + 12.5 * 1.3 + 6, 5);
  });

  it('knows a dock along the bottom, and no other', () => {
    expect(dockTopOf({ x: 0, y: 470, width: 1280, height: 70 })).toBe(470);
    // At a side the strip is tall and narrow; one that hides keeps nothing; a message without it, or with rubbish in it, says nothing.
    expect(dockTopOf({ x: 0, y: -260, width: 70, height: 800 })).toBeNull();
    expect(dockTopOf({ x: 0, y: 470, width: 1280, height: 0 })).toBeNull();
    expect(dockTopOf(null)).toBeNull();
    expect(dockTopOf(undefined)).toBeNull();
    expect(dockTopOf({ x: 0, y: Number.NaN, width: 1280, height: 70 })).toBeNull();
  });
});
