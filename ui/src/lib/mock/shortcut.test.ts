import { describe, expect, it } from 'vitest';
import { mayBeTaken, shortcutRefusal } from './shortcut';

describe('mayBeTaken', () => {
  it('takes a chord with Alt or the Windows key in it', () => {
    for (const chord of ['Alt+Space', 'Win+Space', 'Ctrl+Alt+K', 'Win+Shift+F', 'Alt+F2', 'alt+space', ' Alt + Space ', 'Alt+Enter', 'Ctrl+Win+Left']) {
      expect(mayBeTaken(chord), chord).toBe(true);
    }
  });

  it('turns down one that every program already uses', () => {
    for (const chord of ['Ctrl+K', 'Shift+F2', 'Ctrl+Shift+P', 'Space', 'F5']) expect(mayBeTaken(chord), chord).toBe(false);
  });

  it('turns down Alt alone with F4, Tab, Esc or an arrow, and the Windows key alone with a letter, a digit, an arrow or Tab', () => {
    for (const chord of ['Alt+F4', 'Alt+Tab', 'Alt+Esc', 'Alt+Left', 'Win+K', 'Win+1', 'Win+Up', 'Win+Tab']) expect(mayBeTaken(chord), chord).toBe(false);
    // With one more modifier they are not what Windows takes.
    for (const chord of ['Win+Ctrl+Up', 'Win+Ctrl+Down']) expect(mayBeTaken(chord), chord).toBe(true);
    expect(mayBeTaken('Ctrl+Alt+Tab')).toBe(true);
    expect(mayBeTaken('Win+Shift+K')).toBe(true);
  });

  it('turns down what is no chord: no key, two keys, an unknown key, only modifiers', () => {
    for (const chord of ['Alt', 'Alt+K+L', 'Alt+Banana', 'Alt+', '+', 'Alt+F25', 'Alt+F0']) expect(mayBeTaken(chord), chord).toBe(false);
  });

  it('does not take a name that only an object has for a key or for a modifier', () => {
    expect(mayBeTaken('Alt+constructor')).toBe(false);
    expect(mayBeTaken('toString+K')).toBe(false);
  });
});

describe('shortcutRefusal', () => {
  it('has nothing to say about a chord that is fine, or about none at all (which switches the shortcut off)', () => {
    expect(shortcutRefusal('search.shortcut', 'Alt+Space')).toBeNull();
    expect(shortcutRefusal('search.shortcut', '')).toBeNull();
    expect(shortcutRefusal('overview.shortcut', '   ')).toBeNull();
  });

  it('names the text it turned down, and what it was to be for', () => {
    expect(shortcutRefusal('search.shortcut', 'Ctrl+K')).toBe('"Ctrl+K" cannot be the shortcut for Search');
    expect(shortcutRefusal('overview.shortcut', 'Win+Up')).toBe('"Win+Up" cannot be the shortcut for All Windows');
    expect(shortcutRefusal('overview.appShortcut', 'Alt+F4')).toBe('"Alt+F4" cannot be the shortcut for the windows of an app');
  });

  it('has nothing to say about a setting that holds no shortcut', () => {
    expect(shortcutRefusal('search.webEngine', 'Ctrl+K')).toBeNull();
    expect(shortcutRefusal('constructor', 'Ctrl+K')).toBeNull();
  });

  it('leaves a value that is not text to the check of its type', () => {
    for (const value of [null, undefined, 4, true, [], {}]) expect(shortcutRefusal('search.shortcut', value)).toBeNull();
  });
});
