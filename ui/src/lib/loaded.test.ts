import { describe, expect, it, vi } from 'vitest';
import { reportLoaded, reportsLoaded } from './loaded';
import type { SurfaceName } from './types';

const all: SurfaceName[] = ['bar', 'dock', 'panel', 'previews', 'switcher', 'quick', 'search', 'grid', 'overview', 'settings', 'stage'];

describe('which pages the core waits for', () => {
  it('is the bar and the dock, and nothing else', () => {
    expect(all.filter(reportsLoaded)).toEqual(['bar', 'dock']);
  });
});

describe('reportLoaded', () => {
  it('tells the core once, after the page has settled, for the bar and for the dock', async () => {
    for (const name of ['bar', 'dock'] as const) {
      const steps: string[] = [];
      const invoke = vi.fn(async (command: string) => void steps.push(`invoke ${command}`));
      const settle = vi.fn(async () => void steps.push('settle'));
      const failed = vi.fn();
      expect(await reportLoaded(name, invoke, settle, failed)).toBe(true);
      expect(invoke).toHaveBeenCalledTimes(1);
      expect(invoke).toHaveBeenCalledWith('surface_loaded');
      expect(steps).toEqual(['settle', 'invoke surface_loaded']);
      expect(failed).not.toHaveBeenCalled();
    }
  });

  it('says nothing for every other surface', async () => {
    for (const name of all.filter((n) => n !== 'bar' && n !== 'dock')) {
      const invoke = vi.fn(async () => undefined);
      const settle = vi.fn(async () => undefined);
      expect(await reportLoaded(name, invoke, settle, vi.fn())).toBe(false);
      expect(invoke).not.toHaveBeenCalled();
      expect(settle).not.toHaveBeenCalled();
    }
  });

  it('logs a refusal and resolves, so that it cannot reach the handler that replaces the page', async () => {
    const refusal = new Error('the core said no');
    const failed = vi.fn();
    const done = reportLoaded('bar', async () => Promise.reject(refusal), async () => undefined, failed);
    await expect(done).resolves.toBe(true);
    expect(failed).toHaveBeenCalledTimes(1);
    expect(failed).toHaveBeenCalledWith(refusal);
  });

  it('also survives a call that throws at once, and a settle that fails', async () => {
    const failed = vi.fn();
    const throws = (): Promise<unknown> => {
      throw new Error('no bridge');
    };
    await expect(reportLoaded('dock', throws, async () => undefined, failed)).resolves.toBe(true);
    await expect(reportLoaded('dock', async () => undefined, async () => Promise.reject(new Error('x')), failed)).resolves.toBe(true);
    expect(failed).toHaveBeenCalledTimes(2);
  });
});
