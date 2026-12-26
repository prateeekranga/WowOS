// The pictures on the cards of the page Control Hub: what is drawn follows what is switched on, in the person's order, for a laptop that has everything; all
// four share one scale; nothing is drawn outside its panel; and no word is written (text is bars). How it looks is seen in a browser.

import { describe, expect, it } from 'vitest';
import { LOOKS } from './hub';
import { PICTURE, ROOM, drawingsOf, scaleOf, type Drawing, type Shape, type Tone } from './hub-picture';
import { component } from './settings/source';
import type { HubLook } from './types';

const LOOK_NAMES = ['tiles', 'list', 'board', 'rings'] as const satisfies readonly HubLook[];

/** What the settings hold when nothing was changed, and what the drawings of the looks called "everything": every part, four quick buttons. */
const USUAL = ['connections', 'switches', 'display', 'sound', 'playing', 'battery'];
const EVERY = ['connections', 'switches', 'display', 'sound', 'playing', 'readings', 'battery'];
const TWO = ['dark', 'awake'];
const SIX = ['dark', 'awake', 'lock', 'desktop', 'nightLight', 'quiet'];
const ALL_SEVEN = [...SIX, 'hotspot'];

const heights = (modules: readonly string[], switches: readonly string[]) => {
  const drawings = drawingsOf(modules, switches, true);
  return Object.fromEntries(LOOK_NAMES.map((look) => [look, drawings[look].height])) as Record<HubLook, number>;
};

describe('the height of each look', () => {
  // The notes of the drawings (heightDefault, heightFull): List 366 and 522, Rings 429 and 603, Board 244 and 328. Tiles is what the real hub measures in the
  // stage: 406 and 560. A look is drawn from rows and parts of the sizes in those drawings, so it may be a few pixels off, never a part.
  const design = {
    tiles: [406, 560],
    list: [366, 522],
    board: [244, 328],
    rings: [429, 603],
  } as const;

  for (const look of LOOK_NAMES) {
    it(`is as high as the drawing of ${look}, for the usual parts and for all of them`, () => {
      expect(Math.abs(heights(USUAL, TWO)[look] - design[look][0]), `${look} usual`).toBeLessThanOrEqual(5);
      expect(Math.abs(heights(EVERY, SIX)[look] - design[look][1]), `${look} every part`).toBeLessThanOrEqual(5);
    });
  }

  it('is what the sizes of its parts add up to, for the usual parts and for all of them (these are the numbers of this model, so that a part cannot move by a pixel unseen)', () => {
    expect(heights(USUAL, TWO)).toEqual({ tiles: 406, list: 370, board: 244, rings: 428 });
    const every = heights(EVERY, SIX);
    expect([every.list, every.board, every.rings]).toEqual([526, 328, 604]);
  });

  it('is no higher for Rings with all seven quick switches: the five that do one thing each stand in one row', () => {
    expect(heights(EVERY, ALL_SEVEN).rings).toBe(heights(EVERY, SIX).rings);
    // `HIGHEST` of `surfaces/panel/Hub.svelte`: a hub that is higher would have to be scrolled.
    for (const look of LOOK_NAMES) expect(heights(EVERY, ALL_SEVEN)[look], look).toBeLessThanOrEqual(620);
  });

  it('is exactly the height of the real Tiles in the stage', () => {
    expect(heights(USUAL, TWO).tiles).toBe(406);
    expect(heights(EVERY, SIX).tiles).toBeCloseTo(560, 5);
  });

  it('has the width, the corner and the room round it that `LOOKS` says', () => {
    const drawings = drawingsOf(USUAL, TWO, false);
    for (const look of LOOK_NAMES) {
      expect(drawings[look].look).toBe(look);
      expect(drawings[look].width).toBe(LOOKS[look].width);
      expect(drawings[look].radius).toBe(LOOKS[look].radius);
    }
  });
});

describe('the one scale', () => {
  it('is the largest at which the tallest of the four fits the box', () => {
    const drawings = drawingsOf(USUAL, TWO, true);
    const tallest = Math.max(...LOOK_NAMES.map((look) => drawings[look].height));
    expect(scaleOf(Object.values(drawings))).toBeCloseTo(ROOM / tallest, 10);
    expect(tallest * scaleOf(Object.values(drawings))).toBeCloseTo(ROOM, 8);
  });

  it('is the tall one that sets it: Rings for the usual parts, and Rings, being tallest still, for all of them', () => {
    for (const [modules, switches] of [[USUAL, TWO], [EVERY, SIX]] as const) {
      const drawings = drawingsOf(modules, switches, true);
      const tallest = LOOK_NAMES.reduce((a, b) => (drawings[b].height > drawings[a].height ? b : a));
      expect(tallest).toBe('rings');
    }
  });

  it('is never more than a fifth of a unit for a pixel, so that Board, the widest, stays in the box', () => {
    const drawings = drawingsOf(['display'], [], true);
    const scale = scaleOf(Object.values(drawings));
    expect(scale).toBe(PICTURE.most);
    expect(PICTURE.most).toBe(0.2);
    expect(drawings.board.width * scale).toBeLessThan(PICTURE.width);
  });

  it('keeps every look, of every set of parts, inside the box', () => {
    for (const [modules, switches] of [[USUAL, TWO], [EVERY, ALL_SEVEN], [['display'], []], [[], []], [['sound', 'battery'], SIX]] as const) {
      const drawings = drawingsOf(modules, switches, false);
      const scale = scaleOf(Object.values(drawings));
      for (const look of LOOK_NAMES) {
        expect(drawings[look].width * scale, `${look} wide`).toBeLessThan(PICTURE.width);
        expect(drawings[look].height * scale, `${look} high`).toBeLessThanOrEqual(ROOM + 1e-9);
      }
    }
  });
});

describe('what is drawn follows what is switched on', () => {
  it('has only the parts that are on, in the person\'s order, with no hole where one is left out', () => {
    // Tiles stands them one under the other, so the height says it: the display tile (67) and the battery's (36), with the padding and one gap.
    expect(drawingsOf(['display'], [], false).tiles.height).toBe(24 + 67);
    expect(drawingsOf(['display', 'battery'], [], false).tiles.height).toBe(24 + 67 + 10 + 36);
    expect(drawingsOf(['battery', 'display'], [], false).tiles.height).toBe(24 + 36 + 10 + 67);
    // And which one is first is where it stands: the battery's tile is 36 high, the display's 67.
    const tileOf = (modules: string[], h: number) => drawingsOf(modules, [], false).tiles.shapes.find((one) => one.shape === 'rect' && one.tone === 'tile' && one.h === h);
    const up = (modules: string[]) => (tileOf(modules, 36) as Extract<Shape, { shape: 'rect' }>).y;
    expect(up(['battery', 'display'])).toBeLessThan(up(['display', 'battery']));
  });

  it('draws the hub of a person who has switched everything off as the hub says so, in every look', () => {
    const empty = drawingsOf([], [], false);
    for (const look of LOOK_NAMES) {
      expect(empty[look].height, look).toBe(2 * LOOKS[look].padding + 96);
    }
    // A part with nothing to show is left out as the hub leaves it out: Quick switches with no quick switch chosen.
    expect(heights(['switches'], [])).toEqual(heights([], []));
  });

  it('passes over a word that is no part, and a part that comes twice', () => {
    expect(heights(['nonsense', 'display', 'display'], [])).toEqual(heights(['display'], []));
  });

  it('shows what the made-up laptop has, whatever this computer lacks: a battery and a brightness are always there to be drawn', () => {
    expect(drawingsOf(['display'], [], false).tiles.height).toBeGreaterThan(24);
    expect(drawingsOf(['battery'], [], false).tiles.height).toBeGreaterThan(24);
  });

  it('draws Dark Mode as on only while it is on, and Wi-Fi on and Bluetooth off, so that both states are seen', () => {
    const accent = (dark: boolean) =>
      drawingsOf(['connections', 'switches'], TWO, dark).tiles.shapes.filter((one) => one.shape === 'disc' && one.r === 15 && one.tone === 'accent').length;
    expect(accent(false)).toBe(2);
    expect(accent(true)).toBe(3);
  });

  it('puts the buttons that only press together in a tile of their own, and not among the switches', () => {
    // Two buttons and nothing else: one tile of the shortcuts, 86.4 high; no grid of switches.
    expect(drawingsOf(['switches'], ['lock', 'desktop'], false).tiles.height).toBeCloseTo(24 + 86.4, 5);
    // A switch and a button: the grid has one row of one tile, and the shortcuts under it.
    expect(drawingsOf(['switches'], ['dark', 'lock'], false).tiles.height).toBeCloseTo(24 + 52.5 + 10 + 86.4, 5);
  });

  it('has the buttons only with the part Quick switches, and the switches that have a state only with it too', () => {
    // Wi-Fi and Bluetooth, and nothing of the quick switches that are chosen: one row of two tiles. With the part, three tiles (two rows) and the buttons under them.
    expect(drawingsOf(['connections'], ['dark', 'lock'], false).tiles.height).toBe(24 + 52.5);
    expect(drawingsOf(['connections', 'switches'], ['dark', 'lock'], false).tiles.height).toBeCloseTo(24 + 115 + 10 + 86.4, 5);
  });

  it('gives the first of an odd number of toggles a row to itself in Tiles, and two to a row after it', () => {
    const wide = (modules: string[], switches: string[]) =>
      drawingsOf(modules, switches, false)
        .tiles.shapes.filter((one): one is Extract<Shape, { shape: 'rect' }> => one.shape === 'rect' && one.tone === 'tile' && one.h === 52.5)
        .map((one) => one.w);
    expect(wide(['connections', 'switches'], ['dark'])).toEqual([300, 145, 145]);
    expect(wide(['connections', 'switches'], TWO)).toEqual([145, 145, 145, 145]);
  });

  it('draws the arrow of a button that only opens a page of Windows Settings, and none on the other two', () => {
    const badge = (switches: string[]) => drawingsOf(['switches'], switches, false).tiles.shapes.filter((one) => one.shape === 'disc' && one.r === 7).length;
    expect(badge(['lock', 'desktop'])).toBe(0);
    expect(badge(['nightLight', 'quiet', 'hotspot'])).toBe(3);
  });

  it('wraps a row of buttons after four in Board, and after five in Rings and Tiles', () => {
    const six = drawingsOf(['switches'], ALL_SEVEN, false);
    const four = drawingsOf(['switches'], ['dark', 'awake', 'lock', 'desktop'], false);
    // Rings has room for five in a row, and there are never more than five that do one thing: it does not grow, and neither does Tiles with its one tile.
    expect(six.rings.height).toBe(four.rings.height);
    expect(six.board.height).toBeGreaterThan(four.board.height);
    expect(six.tiles.height).toBe(four.tiles.height);
  });
});

describe('the two tabs, for a person who has the day as one of them', () => {
  const sets = [[USUAL, TWO], [EVERY, ALL_SEVEN], [['display'], []], [[], []]] as const;

  it('stand above the parts, which go down by as much as they need and stay as they are', () => {
    for (const [modules, switches] of sets) {
      const [apart, tabs] = [drawingsOf(modules, switches, true), drawingsOf(modules, switches, true, true)];
      for (const look of LOOK_NAMES) {
        // The tabs are 30 high (`TABS_HIGH` of `surfaces/panel/Hub.svelte`), with the padding of the look above them, as it is above the parts.
        const down = 30 + LOOKS[look].padding;
        expect(tabs[look].height, look).toBe(apart[look].height + down);
        expect([tabs[look].width, tabs[look].radius], look).toEqual([apart[look].width, apart[look].radius]);
        expect(tabs[look].shapes.slice(-apart[look].shapes.length), look).toEqual(apart[look].shapes.map((one) => ({ ...one, y: one.y + down })));
      }
    }
  });

  it('are one outline with a mark under the first of two words, and the gear at the right, in the room that is left for them', () => {
    const [apart, tabs] = [drawingsOf(USUAL, TWO, true), drawingsOf(USUAL, TWO, true, true)];
    for (const look of LOOK_NAMES) {
      const { padding, width } = LOOKS[look];
      const own = tabs[look].shapes.slice(0, -apart[look].shapes.length);
      const [outline, mark] = own as Extract<Shape, { shape: 'rect' }>[];
      expect(outline, look).toMatchObject({ tone: 'edge', x: padding, y: padding, h: 30 });
      expect(mark, look).toMatchObject({ tone: 'tile', x: padding + 2, y: padding + 2, h: 26 });
      // The mark is half of what is inside the outline, as the two tabs are.
      expect(mark!.w * 2 + 4, look).toBeCloseTo(outline!.w, 8);
      // The gear has the height of the tabs for its width, and 6 between.
      expect(outline!.x + outline!.w + 6 + 30, look).toBe(width - padding);
      for (const one of own) {
        const [x1, y1, x2, y2] = bounds(one);
        expect(x1 >= padding && y1 >= padding && x2 <= width - padding && y2 <= padding + 30, `${look} ${JSON.stringify(one)}`).toBe(true);
      }
    }
  });

  it('are not there for a person who has the calendar in a panel of its own', () => {
    expect(drawingsOf(USUAL, TWO, true, false)).toEqual(drawingsOf(USUAL, TWO, true));
  });

  it('leave all four pictures at one scale that fits the box', () => {
    for (const [modules, switches] of sets) {
      const drawings = drawingsOf(modules, switches, false, true);
      const scale = scaleOf(Object.values(drawings));
      for (const look of LOOK_NAMES) expect(drawings[look].height * scale, look).toBeLessThanOrEqual(ROOM + 1e-9);
    }
  });
});

/** The box of a shape: left, top, right, bottom. */
function bounds(one: Shape): [number, number, number, number] {
  switch (one.shape) {
    case 'rect':
      return [one.x, one.y, one.x + one.w, one.y + one.h];
    case 'disc':
      return [one.x - one.r, one.y - one.r, one.x + one.r, one.y + one.r];
    case 'arc': {
      const edge = one.r + one.width / 2;
      return [one.x - edge, one.y - edge, one.x + edge, one.y + edge];
    }
  }
}

describe('every shape of every look', () => {
  const TONES: readonly Tone[] = ['tile', 'well', 'fg', 'dim', 'faint', 'accent', 'on', 'onDim', 'soft', 'panel', 'rule', 'edge', 'knob'];
  const sets: [string, string[], string[]][] = [
    ['usual', USUAL, TWO],
    ['every part and every switch', EVERY, ALL_SEVEN],
    ['one level', ['display'], []],
    ['both levels with no keys', ['sound', 'display'], []],
    ['switches first', ['switches', 'connections', 'battery', 'readings', 'playing'], SIX],
    ['nothing', [], []],
  ];

  it('lies inside its panel', () => {
    for (const [name, modules, switches] of sets) {
      const drawings = drawingsOf(modules, switches, true);
      for (const look of LOOK_NAMES) {
        const { width, height, shapes } = drawings[look];
        for (const one of shapes) {
          const [x1, y1, x2, y2] = bounds(one);
          expect([name, look, JSON.stringify(one), x1 >= -0.01 && y1 >= -0.01 && x2 <= width + 0.01 && y2 <= height + 0.01]).toEqual([name, look, JSON.stringify(one), true]);
        }
      }
    }
  });

  it('is a rectangle, a disc or a ring of a tone that the picture knows: no word is ever written, text is bars', () => {
    for (const [, modules, switches] of sets) {
      for (const drawing of Object.values(drawingsOf(modules, switches, false)) as Drawing[]) {
        expect(drawing.shapes.length).toBeGreaterThan(0);
        for (const one of drawing.shapes) {
          expect(['rect', 'disc', 'arc']).toContain(one.shape);
          expect(TONES).toContain(one.tone);
          for (const value of Object.values(one)) expect(typeof value === 'string' || Number.isFinite(value)).toBe(true);
        }
      }
    }
  });

  it('has a rule in the stylesheet of the picture for each tone, so that none is drawn unpainted', () => {
    const { style } = component('surfaces/settings/art/HubPicture.svelte');
    for (const tone of TONES) expect(style, tone).toMatch(new RegExp(`(^|[\\s,}])(rect)?\\.${tone}\\s*[{,]`));
  });

  it('draws a ring that is as full as its level, from the lower left, and nothing for a level of nothing', () => {
    const dials = drawingsOf(['display', 'sound'], [], false).rings.shapes.filter((one) => one.shape === 'arc' && one.r === 53) as Extract<Shape, { shape: 'arc' }>[];
    // The track of each, and what is full of it: 0.75 of the circle, and 0.75 of the level (0.7 and 0.45).
    expect(dials.map((one) => one.sweep)).toEqual([0.75, 0.75 * 0.7, 0.75, 0.75 * 0.45].map((sweep) => expect.closeTo(sweep, 10)));
  });
});

describe('the picture on the card', () => {
  const picture = component('surfaces/settings/art/HubPicture.svelte');

  it('keeps the colours of what is drawn in a contrast theme: it is the thing chosen, and the card around it has its own frame', () => {
    expect(picture.forced).toMatch(/svg\s*\{[^}]*forced-color-adjust:\s*none/);
  });

  it('is hidden from a screen reader, which reads the name of the card', () => {
    expect(picture.markup).toMatch(/<svg[^>]*aria-hidden="true"/);
  });

  it('writes no word, no number a person could read, and no colour of its own except the white of a knob and the sky and hills of the wallpaper', () => {
    expect(picture.markup).not.toMatch(/<text\b/);
    // The tokens of the scheme are the colours of everything in the panel.
    expect(picture.style.replace(/#fff\b/g, '')).not.toMatch(/#[0-9a-f]{3,8}\b/i);
  });
});
