import { describe, expect, it } from 'vitest';
import { fold, leaveUnknown, score } from './rank';

describe('score', () => {
  it('puts surer matches first', () => {
    const exact = score('paint', 'Paint');
    const prefix = score('pain', 'Paint');
    const word = score('studio', 'Visual Studio Code');
    const initials = score('vsc', 'Visual Studio Code');
    const inside = score('aint', 'Paint');
    const loose = score('pnt', 'Paint');
    expect(exact).toBe(100);
    expect(prefix).toBeGreaterThan(word);
    expect(word).toBeGreaterThan(initials);
    expect(initials).toBeGreaterThan(inside);
    expect(inside).toBeGreaterThan(loose);
    expect(loose).toBeGreaterThan(0);
  });

  it('prefers the shorter of two names that start the same', () => {
    expect(score('note', 'Notepad')).toBeGreaterThan(score('note', 'Notepad Plus Extended'));
  });

  it('matches several words in any order', () => {
    expect(score('code studio', 'Visual Studio Code')).toBeGreaterThan(0);
    expect(score('vis co', 'Visual Studio Code')).toBeGreaterThan(score('ual cod', 'Visual Studio Code'));
  });

  it('reads capitals inside a name as word starts', () => {
    expect(score('pp', 'PowerPoint')).toBe(70);
  });

  it('ignores case and accents', () => {
    expect(fold('Café')).toBe('cafe');
    expect(score('cafe', 'Café Music')).toBeGreaterThan(80);
  });

  it('does not find letters buried inside unrelated words', () => {
    expect(score('git', 'Registry Editor')).toBe(0);
    expect(score('git', 'Antigravity')).toBe(0);
    expect(score('git', 'Git Bash')).toBeGreaterThan(80);
    // Loose matches still count when they start a word.
    expect(score('exl', 'Microsoft Excel')).toBeGreaterThan(0);
  });

  it('does not match scattered letters or nothing at all', () => {
    expect(score('xyz', 'Paint')).toBe(0);
    expect(score('pt', 'Paint')).toBe(0);
    expect(score('ace', 'A long name with scattered letters everywhere')).toBe(0);
    expect(score('', 'Paint')).toBe(0);
    expect(score('   ', 'Paint')).toBe(0);
  });
});

describe('leaveUnknown', () => {
  const knows = (word: string) => ['chrome', 'dock', 'size', 'icons'].includes(word);

  it('lets the one word that nothing knows go, in front, behind or in the middle', () => {
    expect(leaveUnknown('chrome zzz', knows)).toBe('chrome');
    expect(leaveUnknown('zzz chrome', knows)).toBe('chrome');
    expect(leaveUnknown('dock zzz size', knows)).toBe('dock size');
  });

  it('lets nothing go when every word is known, when one word was typed, or when two or more are unknown', () => {
    expect(leaveUnknown('dock size', knows)).toBeNull();
    expect(leaveUnknown('zzz', knows)).toBeNull();
    expect(leaveUnknown('', knows)).toBeNull();
    expect(leaveUnknown('zzz qqq chrome', knows)).toBeNull();
    expect(leaveUnknown('zzz qqq', knows)).toBeNull();
  });

  it('takes the white space between the words for one gap, and lets go of the right one when a word is typed twice', () => {
    expect(leaveUnknown('  chrome   zzz ', knows)).toBe('chrome');
    expect(leaveUnknown('zzz chrome zzz', knows)).toBeNull();
  });
});
