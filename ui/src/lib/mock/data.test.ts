import { afterEach, describe, expect, it, vi } from 'vitest';
import { readableOn } from '../contrast';
import { localeFor, localeOf } from '../locale';
import { initialState } from './data';

afterEach(() => vi.unstubAllGlobals());

describe('initialState displays', () => {
  it('is one display, and two when the address of the page says so', () => {
    expect(initialState().displays.map((d) => d.id)).toEqual(['MOCK-1']);
    vi.stubGlobal('location', { search: '?surface=settings&displays=2' });
    expect(initialState().displays.map((d) => [d.id, d.primary])).toEqual([['MOCK-1', true], ['MOCK-2', false]]);
    vi.stubGlobal('location', { search: '?displays=3' });
    expect(initialState().displays).toHaveLength(1);
  });
});

describe('initialState appearance', () => {
  it('carries a regional format built from the browser language', () => {
    vi.stubGlobal('navigator', { language: 'de-DE' });
    const region = initialState().appearance.region;
    expect(region).toEqual({ locale: 'de-DE', firstDay: 1, hour24: false });
    expect(localeFor(region)).toBe('de-DE');
  });

  it('takes the first day from the language: Sunday for en-US', () => {
    vi.stubGlobal('navigator', { language: 'en-US' });
    expect(initialState().appearance.region?.firstDay).toBe(0);
  });

  it('copes without a navigator', () => {
    vi.stubGlobal('navigator', undefined);
    const region = initialState().appearance.region!;
    expect(localeOf(region.locale)).toBe('en-US');
    expect(region.firstDay).toBeGreaterThanOrEqual(0);
    expect(region.firstDay).toBeLessThanOrEqual(6);
  });

  it('has the Windows default accent, which keeps white text', () => {
    expect(readableOn(initialState().appearance.accent)).toBe('#fff');
  });
});
