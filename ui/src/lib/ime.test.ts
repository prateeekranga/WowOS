import { describe, expect, it } from 'vitest';
import { composing } from './ime';

describe('composing', () => {
  it('is true while the input method says it is composing, whatever the key', () => {
    expect(composing({ isComposing: true, keyCode: 13 })).toBe(true);
    expect(composing({ isComposing: true, keyCode: 27 })).toBe(true);
    expect(composing({ isComposing: true, keyCode: 229 })).toBe(true);
  });

  it('is true for the code browsers give to a key the input method took', () => {
    expect(composing({ isComposing: false, keyCode: 229 })).toBe(true);
  });

  it('is false for an ordinary key press', () => {
    expect(composing({ isComposing: false, keyCode: 13 })).toBe(false);
    expect(composing({ isComposing: false, keyCode: 27 })).toBe(false);
    expect(composing({ isComposing: false, keyCode: 40 })).toBe(false);
    expect(composing({ isComposing: false, keyCode: 0 })).toBe(false);
  });
});
