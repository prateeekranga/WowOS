import { describe, expect, it } from 'vitest';
import { defaultSettings } from '../mock/data';
import type { DockApp, DockItem } from '../types';
import { LOOKS } from './looks';
import { reservedDepth } from './metrics';
import { CARD_ITEMS, CARD_SIDE, SAMPLE_ITEMS, hoveredIcon, sampleItems, samplePane, samplePlan } from './sample';

const app = (id: string, running = false): DockApp => ({
  kind: 'app',
  id,
  name: id,
  icon: id,
  pinned: true,
  running,
  attention: false,
  launching: false,
  elevated: false,
  windows: [],
});
const gap: DockItem = { kind: 'separator', id: 'sep-1' };
const items: DockItem[] = [app('a'), app('b'), app('c'), app('d'), gap, app('e'), app('f'), app('g'), app('h'), app('i')];
const usual = defaultSettings().dock;
const room = { width: 800, height: 400 };

describe('samplePane', () => {
  it('is the kind of glass the person has, at the dock’s own strength when it has one and at the usual one otherwise', () => {
    const appearance = { material: 'frosted', glass: 'thin', text: 'auto' } as const;
    expect(samplePane(appearance, 'same', 'dark')).toEqual({ scheme: 'dark', material: 'frosted', step: 'thin' });
    expect(samplePane(appearance, 'dense', 'dark')).toEqual({ scheme: 'dark', material: 'frosted', step: 'dense' });
    expect(samplePane(appearance, 'solid', 'light').step).toBe('solid');
  });

  it('has light text on dark glass and dark text on light glass, and Automatic is the theme of Windows', () => {
    const at = (text: 'auto' | 'light' | 'dark') => samplePane({ material: 'liquid', glass: 'standard', text }, 'same', 'light').scheme;
    expect(at('auto')).toBe('light');
    expect(at('light')).toBe('dark');
    expect(at('dark')).toBe('light');
  });
});

describe('sampleItems', () => {
  it('is the first of the dock, with its separators among them', () => {
    expect(sampleItems(items, 8).map((i) => i.id)).toEqual(['a', 'b', 'c', 'd', 'sep-1', 'e', 'f', 'g']);
    expect(SAMPLE_ITEMS).toBeGreaterThan(CARD_ITEMS);
  });

  it('never ends on a separator, which would draw a line after the last icon', () => {
    expect(sampleItems(items, 5).map((i) => i.id)).toEqual(['a', 'b', 'c', 'd']);
    expect(sampleItems([gap], 3)).toEqual([]);
    expect(sampleItems([], 3)).toEqual([]);
  });
});

describe('hoveredIcon', () => {
  it('is the third icon, not counting a separator, and the last one when there are fewer', () => {
    expect(hoveredIcon(items)).toBe(2);
    expect(hoveredIcon([app('a'), gap, app('b'), app('c'), app('d')])).toBe(3);
    expect(hoveredIcon([app('a'), app('b')])).toBe(1);
    expect(hoveredIcon([])).toBeNull();
    expect(hoveredIcon([gap])).toBeNull();
  });
});

describe('samplePlan', () => {
  it('lays the dock out by the sums of the dock itself: the geometry of the settings, and the shelf around the icons', () => {
    const plan = samplePlan(items.slice(0, 4), { ...usual, magnify: false }, room, false);
    expect(plan.geo.tile).toBe(usual.size);
    expect(plan.layout.slots).toHaveLength(4);
    expect(plan.layout.shelfLength).toBe(4 * plan.geo.tile + 3 * plan.geo.gap + 2 * plan.geo.pad);
    expect(plan.hovered).toBeNull();
    expect(plan.layout.slots.every((slot) => slot.scale === 1)).toBe(true);
  });

  it('keeps a card’s shelf clear of the tick on its corner: with the room of a card, the end of three icons lies at least 34 pixels from the card’s side', () => {
    const card = { width: 162, height: 113 };
    const look = { ...usual, size: 48, magnify: false };
    const plan = samplePlan(items.slice(0, CARD_ITEMS), look, card, false, CARD_SIDE);
    const end = card.width / 2 + (plan.layout.shelfLength / 2) * plan.scale;
    expect(card.width - end).toBeGreaterThanOrEqual(34);
    // The sample at the top of the page, with the usual room at the ends, would not stand clear.
    const wide = samplePlan(items.slice(0, CARD_ITEMS), look, card, false);
    expect(wide.scale).toBeGreaterThan(plan.scale);
  });

  it('puts the pointer on one icon when it is asked to and magnification is on, so that the icons grow around it', () => {
    const plan = samplePlan(items, usual, room, true);
    expect(plan.hovered).toBe(2);
    const scales = plan.layout.slots.map((slot) => slot.scale);
    expect(scales[2]).toBeCloseTo(usual.magnifyScale, 5);
    expect(scales[1]!).toBeGreaterThan(1);
    expect(scales[1]!).toBeLessThan(scales[2]!);
    expect(plan.layout.shelfLength).toBeGreaterThan(samplePlan(items, usual, room, false).layout.shelfLength);
  });

  it('shows no magnification when it is off, or when no pointer is asked for', () => {
    expect(samplePlan(items, { ...usual, magnify: false }, room, true).hovered).toBeNull();
    expect(samplePlan(items, { ...usual, magnifyScale: 1 }, room, true).hovered).toBeNull();
    expect(samplePlan(items, usual, room, false).layout.slots.every((slot) => slot.scale === 1)).toBe(true);
  });

  it('is drawn at its own size when the room is large enough, and smaller to fit when it is not', () => {
    expect(samplePlan(items, usual, room, true).scale).toBe(1);
    const narrow = samplePlan(items, usual, { width: 200, height: 400 }, true);
    expect(narrow.scale).toBeCloseTo(200 / narrow.width, 5);
    const low = samplePlan(items, usual, { width: 800, height: 60 }, true);
    expect(low.scale).toBeCloseTo(60 / low.height, 5);
    // A room that has not been measured yet (zero) gives a very small drawing and not a broken one.
    const none = samplePlan(items, usual, { width: 0, height: 0 }, true);
    expect(none.scale).toBeGreaterThan(0);
    expect(none.scale).toBeLessThan(0.1);
  });

  it('is deeper for a shelf that floats higher, as the dock’s window is, and the icons that grow stay inside the drawing', () => {
    const near = samplePlan(items, { ...usual, edgeGap: 0 }, room, true);
    const far = samplePlan(items, { ...usual, edgeGap: 32 }, room, true);
    expect(far.height - near.height).toBe(32);
    for (const plan of [near, far]) {
      const icons = plan.geo.edge + plan.geo.padBottom + plan.geo.tile * plan.geo.maxScale;
      expect(plan.height).toBeGreaterThan(icons);
      expect(plan.width / 2).toBeGreaterThan(Math.max(-plan.layout.shelfStart, plan.layout.shelfStart + plan.layout.shelfLength));
    }
  });

  it('is the whole of the room that the dock keeps at the edge of the screen, for each look, so that a look is a size of its own', () => {
    for (const look of Object.values(LOOKS)) {
      const plan = samplePlan(items.slice(0, 5), { ...usual, ...look, magnify: false }, room, false);
      expect(reservedDepth(plan.geo)).toBe(plan.geo.edge + plan.geo.shelfHeight + plan.geo.clear);
    }
    const ledge = samplePlan(items, { ...usual, ...LOOKS.ledge }, room, false).geo;
    expect([ledge.edge, ledge.clear, ledge.radius]).toEqual([0, 0, Math.round((ledge.shelfHeight * 22) / 100)]);
  });
});
