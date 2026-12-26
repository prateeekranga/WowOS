// The arithmetic of the thick slider (brightness, volume), kept apart from the component so that it can
// be tested. A slider holds a level from `min` to 1 (min is 0 for volume, a little above it for
// brightness, which the core never sets to black). The track's whole travel spans that range.

/** The lowest level, kept to at least 0 and well below 1 so that the travel never collapses. */
function floorOf(min: number): number {
  return Number.isFinite(min) ? Math.min(0.99, Math.max(0, min)) : 0;
}

/** `value` held between the slider's lowest level and 1. Anything that is not a number is the lowest. */
export function clampLevel(value: number, min = 0): number {
  const low = floorOf(min);
  return Number.isFinite(value) ? Math.max(low, Math.min(1, value)) : low;
}

/** The level at `ratio` of the way along the travel (0 is the start of the track, 1 the end). */
export function levelAt(ratio: number, min = 0): number {
  const low = floorOf(min);
  return clampLevel(low + Math.max(0, Math.min(1, ratio)) * (1 - low), low);
}

/** How far along the travel a level is, 0 to 1. The inverse of `levelAt`. */
export function ratioOf(level: number, min = 0): number {
  const low = floorOf(min);
  return (clampLevel(level, low) - low) / (1 - low);
}

/**
 * The level a key asks for, starting from `from` (the level on screen, not the core's older one), or
 * null for a key the slider does not use. Arrows step 5 percent, 10 with Shift; Home and End go to the ends.
 */
export function levelAfterKey(key: string, shift: boolean, from: number, min = 0): number | null {
  const step = shift ? 0.1 : 0.05;
  const low = floorOf(min);
  switch (key) {
    case 'ArrowRight':
    case 'ArrowUp':
      return clampLevel(Math.round((from + step) * 1000) / 1000, low);
    case 'ArrowLeft':
    case 'ArrowDown':
      return clampLevel(Math.round((from - step) * 1000) / 1000, low);
    case 'Home':
      return low;
    case 'End':
      return 1;
    default:
      return null;
  }
}

/**
 * Whether the core's level is the one that was asked for. The core keeps whole percents (and a panel
 * driver may read back one off), so "the same" means within about half a percent.
 */
export function echoes(level: number, asked: number): boolean {
  return Math.abs(level - asked) < 0.006;
}

// The shapes ------------------------------------------------------------------------------------------------
//
// The thick slider has four shapes. Grip, pacing, echo and keys are one piece of code in `Slider.svelte`; what differs is how a pointer's place
// becomes a level, and these are the pure functions for that. Each answers how far along the travel the pointer is, 0 to 1, for `levelAt`;
// a pointer past either end is that end.

/** How the slider is drawn: today's thick `bar`; a thin `line` with a round knob; an `upright` one with a cap; a `ring` of 270 degrees. */
export type Shape = 'bar' | 'line' | 'upright' | 'ring';

export const SHAPES: readonly Shape[] = ['bar', 'line', 'upright', 'ring'];

/** The share of the travel for a distance `along` it, when the knob (`knob` long) is held inside the track so that it can reach both ends. */
function share(along: number, length: number, knob: number): number {
  const travel = length - knob;
  return travel > 0 && Number.isFinite(along) ? Math.max(0, Math.min(1, (along - knob / 2) / travel)) : 0;
}

/** On a horizontal track `width` long, with the pointer `x` from its left edge. The start is at the left. */
export function alongBar(x: number, width: number, knob: number): number {
  return share(x, width, knob);
}

/** On an upright track `height` high, with the pointer `y` from its top edge. The start is at the bottom, as on a mixing desk. */
export function alongUp(y: number, height: number, knob: number): number {
  return share(height - y, height, knob);
}

/** Where the middle of the knob is on a straight track `length` long, from the start of the travel, at `ratio` of the way. The inverse of `alongBar`. */
export function knobAt(ratio: number, length: number, knob: number): number {
  return knob / 2 + ratio * Math.max(0, length - knob);
}

/**
 * How far off the middle of the knob (at `knob`) a press at `at` took it, when it landed on it (`reach` is half its width), or null when it landed
 * beside it. A knob that is taken off its middle stays where it is, and what it was off by is taken from every place of the drag.
 */
export function grabbedAt(at: number, knob: number, reach: number): number | null {
  return Math.abs(at - knob) <= reach ? at - knob : null;
}

/** How much of a full turn the ring is: three quarters. It is open at the bottom, and its start is at the lower left, its end at the lower right. */
export const RING_SWEEP = 270;
const HALF_SWEEP = RING_SWEEP / 2;
/** A whole turn of the pointer, measured in the travel: 4/3. Moving once round comes back to the same place, this far along. */
const TURN = 360 / RING_SWEEP;
/** The least and the most that a pointer's place can mean, when it is taken as the angle: straight below, reached from the left and from the right. */
export const RING_LOW = (-180 + HALF_SWEEP) / RING_SWEEP;
export const RING_HIGH = (180 + HALF_SWEEP) / RING_SWEEP;

/** How much of the travel an arc of `length` is on a ring with this radius. */
export function ringShare(length: number, radius: number): number {
  return radius > 0 ? length / ((radius * RING_SWEEP * Math.PI) / 180) : 0;
}

/** The angle of a point `dx` to the right and `dy` below the middle of the ring, in degrees clockwise from straight up: -180 to 180. */
export function ringAngle(dx: number, dy: number): number {
  return (Math.atan2(dx, -dy) * 180) / Math.PI;
}

/**
 * Where a press at (`dx`, `dy`) from the ring's middle lands, 0 to 1. On the ring it is the place; in the gap at the bottom it is the nearer
 * end (straight below, the end of the level). At the very middle there is no direction, and it is `from`.
 */
export function ringPress(dx: number, dy: number, from = 0): number {
  if (Math.hypot(dx, dy) < 0.5) return from;
  const angle = ringAngle(dx, dy);
  if (angle > HALF_SWEEP) return 1;
  if (angle < -HALF_SWEEP) return 0;
  return (angle + HALF_SWEEP) / RING_SWEEP;
}

/**
 * How near the middle of the ring a pointer has to be, as a share of the ring's width, for its direction to mean nothing: a hand that crosses the ring from
 * one side to the other goes through here, and which way the angle points on the way is chance. A pointer in this circle leaves the level alone.
 */
export const RING_DEAD = 0.07;

/**
 * Where a drag that has got to (`dx`, `dy`) is, when it was at `before` (what this function gave last, which may be a little past an end: up to
 * `RING_LOW` and `RING_HIGH`; the level is `levelAt` of it). It follows the pointer round in the direction the pointer goes and takes the place
 * that is nearest to where it was, so it never jumps across the gap: a pointer that crosses the bottom from one side to the other leaves the
 * level at the end it was at, and goes on from there when the pointer comes back round. Past the end it stays at the end. `width` is the ring's width,
 * which says how large the circle in the middle is that the pointer is ignored in (`RING_DEAD`); without it, only the very middle is.
 */
export function ringFollow(before: number, dx: number, dy: number, width = 0): number {
  if (Math.hypot(dx, dy) < Math.max(0.5, width * RING_DEAD)) return before;
  const here = (ringAngle(dx, dy) + HALF_SWEEP) / RING_SWEEP;
  const near = here + Math.round((before - here) / TURN) * TURN;
  return Math.max(RING_LOW, Math.min(RING_HIGH, near));
}

/** The point on the ring at `ratio` of the way, `radius` from the middle: where the knob is, with the middle as (0, 0), the y axis downwards. */
export function ringPoint(ratio: number, radius: number): { x: number; y: number } {
  const angle = ((-HALF_SWEEP + Math.max(0, Math.min(1, ratio)) * RING_SWEEP) * Math.PI) / 180;
  return { x: radius * Math.sin(angle), y: -radius * Math.cos(angle) };
}
