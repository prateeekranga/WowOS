import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fromSource } from './guard';

describe('fromSource', () => {
  let warn: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  });
  afterEach(() => warn.mockRestore());

  it('gives what the source reads, and nothing is said', () => {
    expect(fromSource('reads', () => [1, 2], [])).toEqual([1, 2]);
    expect(warn).not.toHaveBeenCalled();
  });

  it('gives no rows for a source that throws, and says so once for that source and not at every key', () => {
    for (let key = 0; key < 5; key++) {
      expect(
        fromSource('throws', () => {
          throw new Error('no');
        }, ['none']),
      ).toEqual(['none']);
    }
    expect(warn).toHaveBeenCalledTimes(1);
    // Another source that fails is said once as well.
    fromSource('throws too', () => {
      throw new TypeError('no');
    }, null);
    expect(warn).toHaveBeenCalledTimes(2);
  });
});
