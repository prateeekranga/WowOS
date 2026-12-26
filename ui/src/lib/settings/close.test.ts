import { describe, expect, it } from 'vitest';
import { closesWindow, keyDoes, welcomeKeyDoes } from './close';

const press = (key: string, more: { ctrlKey?: boolean; defaultPrevented?: boolean } = {}) => closesWindow({ key, ctrlKey: false, defaultPrevented: false, ...more });

describe('what closes the window', () => {
  it('is Escape, and Ctrl+W', () => {
    expect(press('Escape')).toBe(true);
    expect(press('w', { ctrlKey: true })).toBe(true);
  });

  it('is Ctrl+W with Caps Lock on, or with Shift, as well', () => {
    expect(press('W', { ctrlKey: true })).toBe(true);
  });

  it('is not W alone, nor another key, nor Ctrl with another key', () => {
    expect(press('w')).toBe(false);
    expect(press('Enter')).toBe(false);
    expect(press('q', { ctrlKey: true })).toBe(false);
    expect(press('Tab')).toBe(false);
  });

  it('is not an Escape that something has already used, such as a line being pulled in a list, which is put back by it', () => {
    expect(press('Escape', { defaultPrevented: true })).toBe(false);
    expect(press('w', { ctrlKey: true, defaultPrevented: true })).toBe(false);
  });
});

/** A key press, as `keyDoes` reads it. */
const key = (name: string, more: { ctrlKey?: boolean; altKey?: boolean; shiftKey?: boolean; defaultPrevented?: boolean; isComposing?: boolean; keyCode?: number } = {}) =>
  ({ key: name, ctrlKey: false, altKey: false, shiftKey: false, defaultPrevented: false, isComposing: false, keyCode: 0, ...more });

describe('what a key does in the window', () => {
  it('takes Ctrl+F to the find field, from anywhere, with Caps Lock on as well', () => {
    expect(keyDoes(key('f', { ctrlKey: true }), false)).toBe('find');
    expect(keyDoes(key('F', { ctrlKey: true }), false)).toBe('find');
    expect(keyDoes(key('f', { ctrlKey: true }), true)).toBe('find');
  });

  it('leaves F alone, and Ctrl+F with Alt or Shift, which other things may use', () => {
    expect(keyDoes(key('f'), false)).toBeNull();
    expect(keyDoes(key('f', { ctrlKey: true, altKey: true }), false)).toBeNull();
    expect(keyDoes(key('f', { ctrlKey: true, shiftKey: true }), false)).toBeNull();
  });

  it('empties the find field with Escape while it holds something, and closes the window with the next one', () => {
    expect(keyDoes(key('Escape'), true)).toBe('clear');
    expect(keyDoes(key('Escape'), false)).toBe('close');
  });

  it('puts the taskbar back with Escape while its question is up, before it closes the window, and not otherwise', () => {
    expect(keyDoes(key('Escape'), false, true)).toBe('putBack');
    // A few spaces in the field find nothing, so the question is still there to be seen, and goes first. (Under results the window says that it is not.)
    expect(keyDoes(key('Escape'), true, true)).toBe('putBack');
    expect(keyDoes(key('Escape'), false, false)).toBe('close');
    expect(keyDoes(key('Escape'), true, false)).toBe('clear');
    // The answer is Escape's alone: Ctrl+W still closes the window, and a key that was used or is an input method's is nobody's.
    expect(keyDoes(key('w', { ctrlKey: true }), false, true)).toBe('close');
    expect(keyDoes(key('f', { ctrlKey: true }), false, true)).toBe('find');
    expect(keyDoes(key('Escape', { defaultPrevented: true }), false, true)).toBeNull();
    expect(keyDoes(key('Escape', { isComposing: true }), false, true)).toBeNull();
    expect(keyDoes(key('Enter'), false, true)).toBeNull();
  });

  it('closes the window with Ctrl+W whether or not the field holds something', () => {
    expect(keyDoes(key('w', { ctrlKey: true }), false)).toBe('close');
    expect(keyDoes(key('W', { ctrlKey: true }), true)).toBe('close');
  });

  it('does nothing for the other keys, and nothing for a key that something has used or an input method has taken', () => {
    expect(keyDoes(key('Enter'), false)).toBeNull();
    expect(keyDoes(key('ArrowDown'), true)).toBeNull();
    expect(keyDoes(key('Escape', { defaultPrevented: true }), true)).toBeNull();
    expect(keyDoes(key('Escape', { defaultPrevented: true }), false)).toBeNull();
    expect(keyDoes(key('f', { ctrlKey: true, defaultPrevented: true }), false)).toBeNull();
    // Escape of an input method that is composing ends the composition; it is not for the window.
    expect(keyDoes(key('Escape', { isComposing: true }), true)).toBeNull();
    expect(keyDoes(key('Escape', { keyCode: 229 }), false)).toBeNull();
  });
});

describe('what a key does while the welcome is up', () => {
  /** A key press with the keyboard on the heading or on nothing, and one with it on a button. */
  const does = (name: string, more: Parameters<typeof key>[1] & { repeat?: boolean } = {}) => welcomeKeyDoes({ repeat: false, ...key(name, more) }, { onButton: false, asking: false });
  const onButton = (name: string, more: Parameters<typeof key>[1] = {}) => welcomeKeyDoes({ repeat: false, ...key(name, more) }, { onButton: true, asking: false });

  it('leaves with Escape and with Ctrl+W, whatever Caps Lock says and wherever the keyboard is', () => {
    for (const press of [does, onButton]) {
      expect(press('Escape')).toBe('leave');
      expect(press('w', { ctrlKey: true })).toBe('leave');
      expect(press('W', { ctrlKey: true })).toBe('leave');
    }
  });

  it('goes on with Enter, as the filled button does, and leaves Enter to a button that has the keyboard', () => {
    expect(does('Enter')).toBe('on');
    expect(onButton('Enter')).toBeNull();
  });

  it('goes on once for an Enter that is held down, and not for one with Ctrl, Alt or Shift', () => {
    expect(does('Enter', { repeat: true })).toBeNull();
    for (const more of [{ ctrlKey: true }, { altKey: true }, { shiftKey: true }]) expect(does('Enter', more), JSON.stringify(more)).toBeNull();
  });

  it('puts the taskbar back with Escape while its question is up, and leaves with the next one', () => {
    /** The same key while the question is up, wherever the keyboard is. */
    for (const onButton of [true, false]) {
      const asked = (name: string, more: Parameters<typeof key>[1] = {}) => welcomeKeyDoes({ repeat: false, ...key(name, more) }, { onButton, asking: true });
      expect(asked('Escape')).toBe('putBack');
      // Ctrl+W is no answer to the question: it leaves, and leaving gives the safe one. Enter would seem to be one, and does nothing.
      expect(asked('w', { ctrlKey: true })).toBe('leave');
      expect(asked('Enter')).toBeNull();
      expect(asked('Escape', { defaultPrevented: true })).toBeNull();
      expect(asked('Escape', { isComposing: true })).toBeNull();
    }
    expect(does('Escape')).toBe('leave');
  });

  it('has no find field, so Ctrl+F and every other key does nothing', () => {
    expect(does('f', { ctrlKey: true })).toBeNull();
    for (const name of ['Tab', ' ', 'w', 'ArrowRight']) expect(does(name), name).toBeNull();
  });

  it('leaves a key that something has used, or that an input method is composing with, alone', () => {
    for (const name of ['Escape', 'Enter']) {
      expect(does(name, { defaultPrevented: true }), name).toBeNull();
      expect(does(name, { isComposing: true }), name).toBeNull();
      expect(does(name, { keyCode: 229 }), name).toBeNull();
    }
  });
});
