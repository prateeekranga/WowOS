import { describe, expect, it } from 'vitest';
import { barGlass, seatOf } from './seat';
import type { GlassStrip } from './types';

describe('seatOf', () => {
  it('is the main display when the address names none', () => {
    expect(seatOf('?surface=bar')).toBe(0);
    expect(seatOf('')).toBe(0);
  });

  it('reads the number the core puts there', () => {
    expect(seatOf('?surface=bar&seat=1')).toBe(1);
    expect(seatOf('?surface=bar&seat=12')).toBe(12);
  });

  it('takes nothing else for a seat', () => {
    for (const odd of ['-1', '1.5', '1e1', 'two', '', ' 1', '0x1', '99999']) expect(seatOf(`?seat=${encodeURIComponent(odd)}`), odd).toBe(0);
  });
});

describe('barGlass', () => {
  const strip = (image: string): GlassStrip => ({ rev: 1, image, scheme: 'light', material: 'liquid', step: 'standard', solid: null });
  const dock = strip('dock');

  it('gives each bar the strip of its own display', () => {
    const glass = { bars: [strip('one'), strip('two')], dock };
    expect(barGlass(glass, 0).image).toBe('one');
    expect(barGlass(glass, 1).image).toBe('two');
  });

  it('gives a bar whose display has gone the main one, and a plain one before there is any', () => {
    expect(barGlass({ bars: [strip('one')], dock }, 1).image).toBe('one');
    expect(barGlass({ bars: [], dock }, 0)).toEqual({ rev: 0, image: null, scheme: 'dark', material: 'liquid', step: 'standard', solid: null });
  });
});
