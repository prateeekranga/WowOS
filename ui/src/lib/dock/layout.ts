// Dock geometry. Pure functions, so the feel of the dock can be tested without a browser.
//
// The dock is laid out along one axis. Positions are measured from the centre of the dock at rest,
// so a resting dock is symmetric around 0.

export interface DockMetrics {
  /** Icon size at rest. */
  tile: number;
  /** Space between neighbouring slots. */
  gap: number;
  /** Space between the first or last slot and the end of the shelf. */
  pad: number;
  /** Width of a separator slot. */
  separator: number;
  /** Size of the icon under the pointer as a multiple of `tile`. 1 turns magnification off. */
  maxScale: number;
  /** How far the effect reaches on each side of the pointer, in slot pitches. */
  range: number;
}

export interface Slot {
  /** Start of the slot along the axis. */
  start: number;
  /** Length of the slot, already scaled. */
  length: number;
  /** Scale of the icon in this slot. 1 for separators. */
  scale: number;
}

export interface DockLayout {
  slots: Slot[];
  /** Start and length of the shelf that sits behind the slots, padding included. */
  shelfStart: number;
  shelfLength: number;
}

/**
 * Falloff of the magnification with distance: 1 at the pointer, 0 at `d >= 1`, smooth at both
 * ends (a raised cosine), so icons grow and shrink without a visible kink.
 */
export function bell(d: number): number {
  if (d >= 1) return 0;
  if (d <= 0) return 1;
  return 0.5 * (1 + Math.cos(Math.PI * d));
}

/** Total length of the slots at rest, without shelf padding. */
export function restLength(separators: readonly boolean[], m: DockMetrics): number {
  let total = 0;
  for (const isSeparator of separators) total += isSeparator ? m.separator : m.tile;
  return total + m.gap * Math.max(0, separators.length - 1);
}

/**
 * Lays out the dock.
 *
 * @param separators one entry per slot, true for a separator
 * @param pointer position of the pointer along the axis, or null when it is away
 * @param amount how far magnification has faded in, 0 to 1
 *
 * The point under the pointer stays under the pointer: slots grow around it and push their
 * neighbours outwards, so the shelf gets longer at both ends.
 */
export function layoutDock(
  separators: readonly boolean[],
  m: DockMetrics,
  pointer: number | null,
  amount: number,
): DockLayout {
  const n = separators.length;
  const inner = restLength(separators, m);
  const restStart = -inner / 2;
  const pitch = m.tile + m.gap;
  const reach = Math.max(1e-6, m.range * pitch);
  const boost = pointer === null ? 0 : (m.maxScale - 1) * Math.max(0, Math.min(1, amount));

  // Scale of every slot, from the distance between the pointer and the slot's resting centre.
  const scales = new Array<number>(n);
  const lengths = new Array<number>(n);
  let cursor = restStart;
  for (let i = 0; i < n; i++) {
    const rest = separators[i] ? m.separator : m.tile;
    if (separators[i] || boost === 0 || pointer === null) {
      scales[i] = 1;
    } else {
      scales[i] = 1 + boost * bell(Math.abs(pointer - (cursor + rest / 2)) / reach);
    }
    lengths[i] = rest * scales[i]!;
    cursor += rest + m.gap;
  }

  // Find where the pointer sits in the resting layout, and the matching distance in the scaled one.
  let scaledStart = restStart;
  if (pointer !== null && boost > 0) {
    const anchor = Math.max(restStart, Math.min(restStart + inner, pointer));
    let restPos = restStart;
    let scaledOffset = 0;
    for (let i = 0; i < n; i++) {
      const rest = separators[i] ? m.separator : m.tile;
      if (anchor <= restPos + rest) {
        scaledOffset += ((anchor - restPos) / rest) * lengths[i]!;
        break;
      }
      restPos += rest;
      scaledOffset += lengths[i]!;
      if (i === n - 1) break;
      if (anchor <= restPos + m.gap) {
        scaledOffset += anchor - restPos;
        break;
      }
      restPos += m.gap;
      scaledOffset += m.gap;
    }
    scaledStart = anchor - scaledOffset;
  }

  const slots = new Array<Slot>(n);
  let at = scaledStart;
  for (let i = 0; i < n; i++) {
    slots[i] = { start: at, length: lengths[i]!, scale: scales[i]! };
    at += lengths[i]! + m.gap;
  }
  const scaledInner = n === 0 ? 0 : at - m.gap - scaledStart;

  return { slots, shelfStart: scaledStart - m.pad, shelfLength: scaledInner + m.pad * 2 };
}

/** The same dock with the slots from `at` on moved away from those before them, by `by` in all and to both sides alike. The shelf grows with them. */
export function parted(layout: DockLayout, at: number, by: number): DockLayout {
  if (at <= 0 || at >= layout.slots.length || by === 0) return layout;
  return {
    slots: layout.slots.map((slot, i) => ({ ...slot, start: slot.start + (i < at ? -by : by) / 2 })),
    shelfStart: layout.shelfStart - by / 2,
    shelfLength: layout.shelfLength + by,
  };
}

/** How far the slots and the shelf of a dock are from where they were. */
export interface Offset {
  /** For the middle of each slot. */
  slots: number[];
  shelfStart: number;
  shelfLength: number;
}

/**
 * How far `was` is from `now`, after things have come into the dock or gone from it: `from` has, for each slot of `now`, its place in `was`, or
 * -1 for a new one, which belongs where it is.
 */
export function offsetBetween(was: DockLayout, now: DockLayout, from: readonly number[]): Offset {
  const middle = (slot: Slot | undefined) => (slot ? slot.start + slot.length / 2 : undefined);
  return {
    slots: now.slots.map((slot, i) => {
      const [then, here] = [middle(was.slots[from[i] ?? -1]), middle(slot)!];
      return then === undefined ? 0 : then - here;
    }),
    shelfStart: was.shelfStart - now.shelfStart,
    shelfLength: was.shelfLength - now.shelfLength,
  };
}

/** The dock on the way from there: with `part` of the offset, 1 at the start and 0 at the end. */
export function onTheWay(layout: DockLayout, offset: Offset, part: number): DockLayout {
  return {
    slots: layout.slots.map((slot, i) => ({ ...slot, start: slot.start + (offset.slots[i] ?? 0) * part })),
    shelfStart: layout.shelfStart + offset.shelfStart * part,
    shelfLength: layout.shelfLength + offset.shelfLength * part,
  };
}

/**
 * Where the middle of a label goes, in a window `width` wide, so that all of it can be read: over `centre` where there is
 * room, and otherwise as near to it as the window's edge allows. A label wider than the window is centred in it.
 */
export function labelMiddle(centre: number, label: number, width: number, margin = 6): number {
  const half = label / 2 + margin;
  return half * 2 >= width ? width / 2 : Math.max(half, Math.min(centre, width - half));
}

/** Index of the slot under `pointer` in a layout, or -1. Gaps belong to the nearer slot. */
export function slotAt(layout: DockLayout, pointer: number, gap: number): number {
  const { slots } = layout;
  for (let i = 0; i < slots.length; i++) {
    const s = slots[i]!;
    if (pointer >= s.start - gap / 2 && pointer < s.start + s.length + gap / 2) return i;
  }
  return -1;
}
