import { describe, expect, it } from 'vitest';
import {
  alongBar,
  alongUp,
  clampLevel,
  echoes,
  grabbedAt,
  knobAt,
  levelAfterKey,
  levelAt,
  ratioOf,
  RING_DEAD,
  RING_HIGH,
  RING_LOW,
  RING_SWEEP,
  ringAngle,
  ringFollow,
  ringPoint,
  ringPress,
  ringShare,
  SHAPES,
} from './slider';

describe('clampLevel', () => {
  it('keeps a level between the lowest and 1', () => {
    expect(clampLevel(0.4)).toBe(0.4);
    expect(clampLevel(-1)).toBe(0);
    expect(clampLevel(2)).toBe(1);
    expect(clampLevel(0.01, 0.05)).toBe(0.05);
    expect(clampLevel(0.5, 0.05)).toBe(0.5);
  });

  it('answers the lowest level for something that is not a number', () => {
    expect(clampLevel(Number.NaN)).toBe(0);
    expect(clampLevel(Number.NaN, 0.05)).toBe(0.05);
    expect(clampLevel(Number.POSITIVE_INFINITY, 0.05)).toBe(0.05);
  });

  it('does not let a silly minimum collapse the travel', () => {
    expect(clampLevel(0.5, 5)).toBe(0.99);
    expect(clampLevel(0.5, -3)).toBe(0.5);
    expect(clampLevel(0.5, Number.NaN)).toBe(0.5);
  });
});

describe('levelAt and ratioOf', () => {
  it('map the whole travel onto 0 to 1 without a minimum', () => {
    expect(levelAt(0)).toBe(0);
    expect(levelAt(0.5)).toBe(0.5);
    expect(levelAt(1)).toBe(1);
    expect(ratioOf(0.25)).toBe(0.25);
  });

  it('map the whole travel onto min to 1 with one, so the knob can reach both ends', () => {
    expect(levelAt(0, 0.05)).toBe(0.05);
    expect(levelAt(1, 0.05)).toBe(1);
    expect(levelAt(0.5, 0.05)).toBeCloseTo(0.525, 10);
    expect(ratioOf(0.05, 0.05)).toBe(0);
    expect(ratioOf(1, 0.05)).toBe(1);
  });

  it('are inverses of each other', () => {
    for (const min of [0, 0.05, 0.3]) {
      for (const ratio of [0, 0.1, 0.37, 0.5, 0.99, 1]) {
        expect(ratioOf(levelAt(ratio, min), min)).toBeCloseTo(ratio, 10);
      }
    }
  });

  it('clamp a pointer that is past either end of the track', () => {
    expect(levelAt(-0.4, 0.05)).toBe(0.05);
    expect(levelAt(1.7, 0.05)).toBe(1);
    expect(ratioOf(0, 0.05)).toBe(0);
    expect(ratioOf(7, 0.05)).toBe(1);
  });
});

describe('levelAfterKey', () => {
  it('steps by 5 percent, or 10 with Shift, from the level on screen', () => {
    expect(levelAfterKey('ArrowRight', false, 0.5)).toBe(0.55);
    expect(levelAfterKey('ArrowUp', false, 0.5)).toBe(0.55);
    expect(levelAfterKey('ArrowLeft', false, 0.5)).toBe(0.45);
    expect(levelAfterKey('ArrowDown', false, 0.5)).toBe(0.45);
    expect(levelAfterKey('ArrowRight', true, 0.5)).toBe(0.6);
    expect(levelAfterKey('ArrowLeft', true, 0.5)).toBe(0.4);
  });

  it('does not collect rounding error over many steps', () => {
    let level = 0;
    for (let i = 0; i < 7; i++) level = levelAfterKey('ArrowRight', false, level)!;
    expect(level).toBe(0.35);
  });

  it('stops at the ends, the lower one being the minimum', () => {
    expect(levelAfterKey('ArrowRight', false, 0.98)).toBe(1);
    expect(levelAfterKey('ArrowLeft', false, 0.02)).toBe(0);
    expect(levelAfterKey('ArrowLeft', false, 0.07, 0.05)).toBe(0.05);
    expect(levelAfterKey('ArrowLeft', true, 0.05, 0.05)).toBe(0.05);
  });

  it('sends Home to the lowest level and End to 1', () => {
    expect(levelAfterKey('Home', false, 0.6)).toBe(0);
    expect(levelAfterKey('Home', false, 0.6, 0.05)).toBe(0.05);
    expect(levelAfterKey('End', false, 0.6)).toBe(1);
  });

  it('answers null for other keys', () => {
    for (const key of ['Tab', 'Enter', ' ', 'a', 'PageUp', 'Escape']) expect(levelAfterKey(key, false, 0.5)).toBeNull();
  });
});

describe('echoes', () => {
  it('accepts the level asked for, or one a percent rounding away', () => {
    expect(echoes(0.5, 0.5)).toBe(true);
    expect(echoes(0.5, 0.503)).toBe(true);
    expect(echoes(0.45, 0.4549)).toBe(true);
  });

  it('refuses a level that is somewhere else', () => {
    expect(echoes(0.5, 0.52)).toBe(false);
    expect(echoes(0.05, 0.3)).toBe(false);
  });
});

describe('the shapes', () => {
  it('are the four that the hub draws', () => {
    expect(SHAPES).toEqual(['bar', 'line', 'upright', 'ring']);
  });
});

describe('a pointer on a horizontal track', () => {
  // A track 200 long with a knob 20 wide: the knob's middle travels from 10 to 190.
  it('is at the start, in the middle and at the end where the knob is', () => {
    expect(alongBar(10, 200, 20)).toBe(0);
    expect(alongBar(100, 200, 20)).toBe(0.5);
    expect(alongBar(190, 200, 20)).toBe(1);
    expect(alongBar(55, 200, 20)).toBeCloseTo(0.25, 10);
  });

  it('is the end it is past, however far', () => {
    expect(alongBar(0, 200, 20)).toBe(0);
    expect(alongBar(-300, 200, 20)).toBe(0);
    expect(alongBar(200, 200, 20)).toBe(1);
    expect(alongBar(5000, 200, 20)).toBe(1);
  });

  it('is the start for a track that has no travel, and for what is no number', () => {
    expect(alongBar(10, 20, 20)).toBe(0);
    expect(alongBar(10, 10, 20)).toBe(0);
    expect(alongBar(Number.NaN, 200, 20)).toBe(0);
  });

  it('gives the lowest level at the start and 1 at the end, the floor of the brightness holding', () => {
    expect(levelAt(alongBar(-50, 200, 22), 0.05)).toBe(0.05);
    expect(levelAt(alongBar(250, 200, 22), 0.05)).toBe(1);
    expect(levelAt(alongBar(100, 200, 22), 0.05)).toBeCloseTo(0.525, 10);
  });
});

describe('a pointer on an upright track', () => {
  // 120 high with a cap 20 high: the cap's middle travels from 110 (the start, below) up to 10 (the end, above).
  it('has the start at the bottom and the end at the top', () => {
    expect(alongUp(110, 120, 20)).toBe(0);
    expect(alongUp(60, 120, 20)).toBe(0.5);
    expect(alongUp(10, 120, 20)).toBe(1);
    expect(alongUp(85, 120, 20)).toBeCloseTo(0.25, 10);
  });

  it('is the end it is past', () => {
    expect(alongUp(500, 120, 20)).toBe(0);
    expect(alongUp(120, 120, 20)).toBe(0);
    expect(alongUp(-40, 120, 20)).toBe(1);
    expect(alongUp(0, 120, 20)).toBe(1);
  });

  it('keeps the floor of the brightness, and answers the start without travel', () => {
    expect(levelAt(alongUp(300, 120, 20), 0.05)).toBe(0.05);
    expect(levelAt(alongUp(-9, 120, 20), 0.05)).toBe(1);
    expect(alongUp(5, 20, 20)).toBe(0);
  });
});

describe('a pointer on the ring', () => {
  // The middle is (0, 0), x to the right, y downwards. The ring starts at the lower left, goes over the top and ends at the lower right.
  const at = (degrees: number, far = 50) => {
    const a = (degrees * Math.PI) / 180;
    return [far * Math.sin(a), -far * Math.cos(a)] as const;
  };

  it('measures its angle from straight up, clockwise', () => {
    expect(ringAngle(0, -10)).toBeCloseTo(0, 10);
    expect(ringAngle(10, 0)).toBeCloseTo(90, 10);
    expect(ringAngle(-10, 0)).toBeCloseTo(-90, 10);
    expect(Math.abs(ringAngle(0, 10))).toBeCloseTo(180, 10);
  });

  it('presses at the start, the top and the end of the ring', () => {
    expect(ringPress(...at(-135))).toBeCloseTo(0, 10);
    expect(ringPress(...at(0))).toBeCloseTo(0.5, 10);
    expect(ringPress(...at(135))).toBeCloseTo(1, 10);
    expect(ringPress(...at(-45))).toBeCloseTo(1 / 3, 10);
    expect(ringPress(...at(90))).toBeCloseTo(225 / 270, 10);
  });

  it('presses on the gap at the nearer end, and straight below at the end', () => {
    expect(ringPress(...at(150))).toBe(1);
    expect(ringPress(...at(-150))).toBe(0);
    expect(ringPress(...at(171))).toBe(1);
    expect(ringPress(...at(-171))).toBe(0);
    expect(ringPress(0, 40)).toBe(1);
    expect(ringPress(-1, 40)).toBe(0);
  });

  it('presses on the figure in the middle as on the ring, by the direction, however near the middle', () => {
    expect(ringPress(...at(0, 1))).toBeCloseTo(0.5, 10);
    expect(ringPress(...at(-90, 3))).toBeCloseTo(45 / 270, 10);
    // Exactly in the middle there is no direction: it stays.
    expect(ringPress(0, 0, 0.4)).toBe(0.4);
  });

  it('is ratio 0 to 1 over 270 degrees, and has the knob where the angle says', () => {
    expect(RING_SWEEP).toBe(270);
    const start = ringPoint(0, 53);
    const end = ringPoint(1, 53);
    const top = ringPoint(0.5, 53);
    expect([start.x, start.y]).toEqual([expect.closeTo(-53 * Math.SQRT1_2, 8), expect.closeTo(53 * Math.SQRT1_2, 8)]);
    expect([end.x, end.y]).toEqual([expect.closeTo(53 * Math.SQRT1_2, 8), expect.closeTo(53 * Math.SQRT1_2, 8)]);
    expect([top.x, top.y]).toEqual([expect.closeTo(0, 8), -53]);
    // Past the ends it stays at them.
    expect(ringPoint(-2, 53)).toEqual(start);
    expect(ringPoint(3, 53)).toEqual(end);
  });

  it('is the inverse of a press: the knob is where the pointer pressed', () => {
    for (const ratio of [0, 0.1, 0.37, 0.5, 0.9, 1]) {
      const { x, y } = ringPoint(ratio, 40);
      expect(ringPress(x, y)).toBeCloseTo(ratio, 8);
    }
  });

  it('follows a drag round, in both directions, to the ends and no further', () => {
    let at0 = ringPress(...at(-90));
    for (let degrees = -90; degrees <= 130; degrees += 10) at0 = ringFollow(at0, ...at(degrees));
    expect(at0).toBeCloseTo((130 + 135) / 270, 8);
    for (let degrees = 130; degrees >= -130; degrees -= 10) at0 = ringFollow(at0, ...at(degrees));
    expect(at0).toBeCloseTo(5 / 270, 8);
  });

  it('stays at the end when the pointer goes into the gap, and comes back from there', () => {
    let level = ringFollow(0.9, ...at(120));
    level = ringFollow(level, ...at(160));
    expect(levelAt(level)).toBe(1);
    level = ringFollow(level, ...at(140));
    expect(levelAt(level)).toBe(1);
    // Back on the ring, where the pointer is.
    level = ringFollow(level, ...at(100));
    expect(level).toBeCloseTo(235 / 270, 8);
  });

  it('never jumps across the gap: a pointer that crosses the bottom leaves the level at the end it was at', () => {
    let level = ringPress(...at(130));
    for (const degrees of [150, 170, 180, -170, -150, -135]) level = ringFollow(level, ...at(degrees));
    expect(levelAt(level)).toBe(1);
    // And on the other side the same, from the start.
    level = ringPress(...at(-130));
    for (const degrees of [-150, -170, 180, 170, 150, 135]) level = ringFollow(level, ...at(degrees));
    expect(levelAt(level)).toBe(0);
    // No single step of a pointer that moves by less than half a turn changes the level by more than that step.
    for (let degrees = -180; degrees <= 180; degrees += 15) {
      const before = ringPress(...at(degrees));
      const after = ringFollow(before, ...at(degrees + 20));
      expect(Math.abs(levelAt(after) - levelAt(before)), `${degrees}`).toBeLessThanOrEqual(20 / 270 + 1e-9);
    }
  });

  it('leaves the level alone while the pointer is in the middle, where its direction means nothing, and goes on from the other side', () => {
    expect(RING_DEAD).toBeGreaterThan(0);
    const width = 124;
    const dead = width * RING_DEAD;
    let level = ringPress(...at(-60));
    // Straight across, through the middle and a little below it, which is the way of the gap: all of it inside the circle.
    for (const point of [[-5, 3], [0, 1], [4, 2], [-2, 6]] as const) level = ringFollow(level, point[0], point[1], width);
    expect(level).toBeCloseTo(ringPress(...at(-60)), 8);
    level = ringFollow(level, ...at(60), width);
    expect(level).toBeCloseTo((60 + 135) / 270, 8);
    // Just inside the circle it is ignored, just outside it is not.
    expect(ringFollow(0.3, dead - 0.1, 0, width)).toBe(0.3);
    expect(ringFollow(0.3, dead + 0.1, 0, width)).not.toBe(0.3);
    // The measure is not in the way of a drag on the ring itself.
    expect(ringFollow(0.3, ...at(30), width)).toBeCloseTo(165 / 270, 8);
  });

  it('is held to a little past the ends, so that going round and back is no long way', () => {
    let level = 0.5;
    for (let degrees = 0; degrees <= 720; degrees += 20) level = ringFollow(level, ...at(degrees));
    expect(level).toBeLessThanOrEqual(RING_HIGH);
    expect(level).toBeGreaterThanOrEqual(RING_LOW);
    expect(RING_LOW).toBeCloseTo(-1 / 6, 10);
    expect(RING_HIGH).toBeCloseTo(7 / 6, 10);
  });

  it('keeps the floor of the brightness, as the other shapes do', () => {
    expect(levelAt(ringPress(...at(-135)), 0.05)).toBe(0.05);
    expect(levelAt(ringPress(...at(135)), 0.05)).toBe(1);
    expect(levelAt(ringFollow(0.2, ...at(-170)), 0.05)).toBe(0.05);
    expect(levelAt(ringPress(...at(0)), 0.05)).toBeCloseTo(0.525, 10);
  });

  it('gets every whole percent on a ring of the size that is drawn (one percent is a movement of about two and a half pixels)', () => {
    // Radius 53: one percent of 270 degrees is 2.7 degrees, which is 2.5 pixels along the ring. Pressing at each of the 101 levels' own points
    // finds that level, so every whole percent can be set with a mouse; a pointer that has to land within a pixel or two is a small ask.
    const radius = 53;
    const seen = new Set<number>();
    for (let percent = 0; percent <= 100; percent += 1) {
      const { x, y } = ringPoint(percent / 100, radius);
      seen.add(Math.round(ringPress(x, y) * 100));
    }
    expect(seen.size).toBe(101);
    const pixels = (radius * (RING_SWEEP / 100) * Math.PI) / 180;
    expect(pixels).toBeGreaterThan(2);
    expect(pixels).toBeLessThan(3);
  });
});

describe('a press on the knob', () => {
  it('finds the knob where the level is, at both ends and between, for the bar and for the upright', () => {
    expect([0, 0.5, 1].map((ratio) => knobAt(ratio, 222, 22))).toEqual([11, 111, 211]);
    for (const ratio of [0, 0.13, 0.5, 0.99, 1]) expect(alongBar(knobAt(ratio, 222, 22), 222, 22)).toBeCloseTo(ratio, 12);
    for (const ratio of [0, 0.13, 0.5, 0.99, 1]) expect(alongUp(120 - knobAt(ratio, 120, 28), 120, 28)).toBeCloseTo(ratio, 12);
    expect(knobAt(0.5, 10, 22), 'a track with no travel').toBe(11);
  });

  it('knows how far off its middle it was taken, and that a press beside it is none', () => {
    expect(grabbedAt(120, 111, 11)).toBe(9);
    expect(grabbedAt(100, 111, 11)).toBe(-11);
    expect(grabbedAt(111, 111, 11)).toBe(0);
    expect(grabbedAt(122.5, 111, 11)).toBeNull();
    expect(grabbedAt(99.5, 111, 11)).toBeNull();
  });

  it('keeps the level wherever on the knob it lands, and a drag moves it by as much as the pointer moves', () => {
    const [width, knob] = [222, 22];
    for (const ratio of [0, 0.4, 1]) {
      for (const where of [-11, -4, 0, 7, 11]) {
        const x = knobAt(ratio, width, knob) + where;
        const off = grabbedAt(x, knobAt(ratio, width, knob), knob / 2)!;
        expect(alongBar(x - off, width, knob)).toBeCloseTo(ratio, 12);
        const to = ratio === 1 ? -20 : 20;
        expect(alongBar(x + to - off, width, knob), 'at an end too: it does not wait for the pointer to reach the middle').toBeCloseTo(ratio + to / 200, 12);
      }
    }
  });

  it('measures the knob of the ring as a share of the way round', () => {
    // The whole of the ring is the whole of the travel, and a knob of 14 on a radius of 53 is about 2.8 percent to each side.
    expect(ringShare((53 * 270 * Math.PI) / 180, 53)).toBeCloseTo(1, 12);
    expect(ringShare(7, 53)).toBeCloseTo(0.028, 3);
    expect(ringShare(7, 0)).toBe(0);
  });
});
