import { describe, expect, it } from 'vitest';
import type { GlassStrip } from '../types';
import { EDGES } from './lens';
import { paneStyle } from './steps';
import { LOAD_MS, bandOf, holdStrip, lookOf, tintStyle, type Load } from './strip';

const strip = (over: Partial<GlassStrip> = {}): GlassStrip => ({
  rev: 1,
  image: 'data:one',
  scheme: 'dark',
  material: 'liquid',
  step: 'standard',
  solid: null,
  ...over,
});

describe('lookOf', () => {
  it('draws what the message says: its pane, its picture, and a sheet for liquid glass', () => {
    const look = lookOf(strip({ scheme: 'light', step: 'thin' }), 'bar');
    expect(look.pane).toEqual({ scheme: 'light', material: 'liquid', step: 'thin' });
    expect(look.image).toBe('data:one');
    expect(look.solid).toBe(false);
    expect(look.sheet).toBe(true);
  });

  it('draws frosted glass with the surface\u2019s own CSS: no sheet, and the pane and the picture as they came', () => {
    const look = lookOf(strip({ material: 'frosted', step: 'dense' }), 'shelf');
    expect(look.pane).toEqual({ scheme: 'dark', material: 'frosted', step: 'dense' });
    expect(look.image).toBe('data:one');
    expect(look.sheet).toBe(false);
  });

  it('draws the solid colour for a strip that is solid, one that has no picture, and a step that is solid, and then no ring and no sheet belong to it', () => {
    for (const odd of [{ solid: 'rgb(1 2 3)' }, { image: null }, { step: 'solid' as const }]) {
      const look = lookOf(strip(odd), 'bar');
      expect(look.solid, JSON.stringify(odd)).toBe(true);
      expect(look.sheet).toBe(false);
      expect(look.image).toBeNull();
      // `data-glass='solid'` is what keeps the mark ring (app.css) and the tints (`paneStyle`) away.
      expect(look.pane.step).toBe('solid');
    }
    expect(lookOf(strip({ solid: 'rgb(1 2 3)' }), 'bar').colour).toBe('rgb(1 2 3)');
    expect(lookOf(strip(), 'bar').colour).toBeNull();
  });

  it('keeps the text colour and the material of a solid strip, which the surface\u2019s text is drawn in', () => {
    const look = lookOf(strip({ solid: 'red', scheme: 'light', material: 'frosted' }), 'shelf');
    expect(look.pane.scheme).toBe('light');
    expect(look.pane.material).toBe('frosted');
  });
});

describe('tintStyle', () => {
  it('is empty for frosted glass at the usual strength, whose tints are those of app.css and are not written again', () => {
    expect(tintStyle({ scheme: 'dark', material: 'frosted', step: 'standard' })).toBe('');
    expect(tintStyle({ scheme: 'light', material: 'frosted', step: 'standard' })).toBe('');
  });

  it('writes the three tints of the table for every other pane, and none for solid glass', () => {
    const text = tintStyle({ scheme: 'dark', material: 'liquid', step: 'clear' });
    expect(text).toBe(
      Object.entries(paneStyle({ scheme: 'dark', material: 'liquid', step: 'clear' }))
        .map(([name, value]) => `${name}:${value}`)
        .join(';'),
    );
    expect(text).toMatch(/--bar-tint:rgb\(24 27 34 \/ 0\.04\);--glass-tint:rgb\(24 27 34 \/ 0\.02\);--panel-tint:rgb\(34 37 45 \/ 0\.2\)/);
    expect(tintStyle({ scheme: 'dark', material: 'frosted', step: 'dense' })).toContain('--bar-tint:rgb(24 27 34 / 0.82)');
    expect(tintStyle({ scheme: 'dark', material: 'liquid', step: 'standard' })).not.toBe('');
    expect(tintStyle({ scheme: 'dark', material: 'liquid', step: 'solid' })).toBe('');
  });
});

describe('bandOf', () => {
  it('bends the lowest dozen pixels of a bar of the usual height, and makes the lens for those and what the bend takes from', () => {
    expect(bandOf(28)).toEqual({ shown: 12, reach: 25 });
  });

  it('is exactly as the edge of the bar is: it covers its bevel, and the lens reaches as far above as the picture is taken from and its own upper edge bends', () => {
    const { bevel, shift, fringe } = EDGES.bar;
    for (const height of [22, 24, 28, 34, 40]) {
      const { shown, reach } = bandOf(height);
      expect(shown, `${height}: shows the whole bevel`).toBeGreaterThanOrEqual(bevel);
      // What is above the shown part: the rays at the rim come from `shift` pixels further in, a little more with the colour fringe.
      expect(reach - shown, `${height}: picture to take from`).toBeGreaterThanOrEqual(Math.min(height - shown, shift * (1 + fringe)));
      // The upper edge of the lens bends its first `bevel` pixels; none of that is shown.
      expect(reach - shown, `${height}: upper edge hidden`).toBeGreaterThanOrEqual(bevel);
      expect(reach).toBeLessThanOrEqual(height);
    }
  });

  it('never makes a lens taller than the strip, nor shows more than the strip has', () => {
    for (const height of [0, 1, 9, 12, 21]) {
      const { shown, reach } = bandOf(height);
      expect(reach).toBeLessThanOrEqual(height);
      expect(shown).toBeLessThanOrEqual(height);
      expect(shown).toBeGreaterThanOrEqual(0);
    }
  });

  it('is a lens that is smaller than the strip it replaces, which is the point of it', () => {
    // The whole-strip lens was (width + 80) by (height + 40) pixels.
    expect(bandOf(28).reach).toBeLessThan(28 + 40);
  });

  it('follows the numbers of the edge it is given and not copies of them', () => {
    const wide = { ...EDGES.bar, bevel: 15, shift: 20 };
    const { shown, reach } = bandOf(60, wide);
    expect(shown).toBe(18);
    expect(reach - shown).toBeGreaterThanOrEqual(21);
  });
});

/** A loader that the test finishes by hand, so that the order of the answers is the test's. */
function waiting() {
  const open = new Map<string, (ok: boolean) => void>();
  const load: Load = (url) => new Promise<boolean>((resolve) => open.set(url, resolve));
  const finish = async (url: string, ok = true) => {
    open.get(url)!(ok);
    await Promise.resolve();
    await Promise.resolve();
  };
  return { load, finish, asked: () => [...open.keys()] };
}

describe('holdStrip', () => {
  it('shows a strip with a new picture only when the picture is there, and leaves the one before on show until then', async () => {
    const shown: GlassStrip[] = [];
    const { load, finish, asked } = waiting();
    const hold = holdStrip(strip(), (one) => shown.push(one), load);
    const next = strip({ rev: 2, image: 'data:two', step: 'dense', scheme: 'light' });
    hold.give(next);
    expect(asked()).toEqual(['data:two']);
    expect(shown).toEqual([]);
    await finish('data:two');
    // The picture, the scheme and the step come together, in one call.
    expect(shown).toEqual([next]);
  });

  it('shows a strip that needs no picture at once: solid, and no picture at all', () => {
    const shown: GlassStrip[] = [];
    const { load, asked } = waiting();
    const hold = holdStrip(strip(), (one) => shown.push(one), load);
    hold.give(strip({ rev: 2, image: null }));
    hold.give(strip({ rev: 3, image: 'data:three', solid: 'rgb(1 2 3)' }));
    expect(shown.map((one) => one.rev)).toEqual([2, 3]);
    expect(asked()).toEqual([]);
  });

  it('shows at once what has the picture that is on show, a new text colour for instance, and nothing at all for what changed nothing', () => {
    const shown: GlassStrip[] = [];
    const { load, asked } = waiting();
    const hold = holdStrip(strip(), (one) => shown.push(one), load);
    hold.give(strip({ rev: 2 }));
    expect(shown).toEqual([]);
    hold.give(strip({ rev: 3, scheme: 'light' }));
    expect(shown.map((one) => one.scheme)).toEqual(['light']);
    expect(asked()).toEqual([]);
  });

  it('shows the newer of two pictures that load at once, also when the older is done last', async () => {
    const shown: GlassStrip[] = [];
    const { load, finish } = waiting();
    const hold = holdStrip(strip(), (one) => shown.push(one), load);
    hold.give(strip({ rev: 2, image: 'data:two', step: 'thin' }));
    hold.give(strip({ rev: 3, image: 'data:three', step: 'dense' }));
    await finish('data:three');
    await finish('data:two');
    expect(shown.map((one) => one.rev)).toEqual([3]);
  });

  it('shows an older picture that is done first only until the newer one is there: it never waits for ever for a picture that keeps being replaced', async () => {
    const shown: GlassStrip[] = [];
    const { load, finish } = waiting();
    const hold = holdStrip(strip(), (one) => shown.push(one), load);
    hold.give(strip({ rev: 2, image: 'data:two' }));
    hold.give(strip({ rev: 3, image: 'data:three' }));
    await finish('data:two');
    expect(shown.map((one) => one.rev)).toEqual([2]);
    await finish('data:three');
    expect(shown.map((one) => one.rev)).toEqual([2, 3]);
  });

  it('is not put back by a picture that is slow when the strip that was on show is given again', async () => {
    const shown: GlassStrip[] = [];
    const { load, finish } = waiting();
    const hold = holdStrip(strip(), (one) => shown.push(one), load);
    hold.give(strip({ rev: 2, image: 'data:two' }));
    // Back to the picture on show, before the other has come.
    hold.give(strip({ rev: 3 }));
    await finish('data:two');
    expect(shown).toEqual([]);
  });

  it('shows a picture that cannot be decoded as no picture, which is the solid surface, with its own pane', async () => {
    const shown: GlassStrip[] = [];
    const { load, finish } = waiting();
    const hold = holdStrip(strip(), (one) => shown.push(one), load);
    hold.give(strip({ rev: 2, image: 'data:two', scheme: 'light', step: 'dense' }));
    await finish('data:two', false);
    expect(shown).toHaveLength(1);
    expect(shown[0]).toMatchObject({ image: null, scheme: 'light', step: 'dense' });
    expect(lookOf(shown[0]!, 'bar').solid).toBe(true);
  });

  it('shows nothing once the surface has gone', async () => {
    const shown: GlassStrip[] = [];
    const { load, finish } = waiting();
    const hold = holdStrip(strip(), (one) => shown.push(one), load);
    hold.give(strip({ rev: 2, image: 'data:two' }));
    hold.stop();
    await finish('data:two');
    expect(shown).toEqual([]);
  });

  it('gives up waiting for a picture after a while', () => {
    expect(LOAD_MS).toBeGreaterThanOrEqual(1000);
    expect(LOAD_MS).toBeLessThanOrEqual(5000);
  });
});
