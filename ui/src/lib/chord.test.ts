import { describe, expect, it } from 'vitest';
import { chordText } from './chord';

describe('chordText', () => {
  it('draws the arrows and leaves every other key as it is', () => {
    expect(chordText('Win+Ctrl+Up')).toBe('Win+Ctrl+↑');
    expect(chordText('Win+Ctrl+Down')).toBe('Win+Ctrl+↓');
    expect(chordText('Ctrl+Alt+Left')).toBe('Ctrl+Alt+←');
    expect(chordText('Ctrl+Alt+Right')).toBe('Ctrl+Alt+→');
    expect(chordText('Alt+F3')).toBe('Alt+F3');
    expect(chordText('')).toBe('');
  });

  it('reads one that was written by hand the way the core does', () => {
    expect(chordText(' win + ctrl + up ')).toBe('win+ctrl+↑');
    expect(chordText('Alt+constructor')).toBe('Alt+constructor');
  });
});
