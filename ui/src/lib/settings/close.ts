// What the keys that belong to the window as a whole do, kept apart from the window so that a test can ask it.

import { composing } from '../ime';

/**
 * Whether a key press closes the window: Escape, and Ctrl+W as in any window. Escape that something else has already used does not (a line
 * pulled in a list is put back by it, and the window stays open until the next one). The key is compared in lower case, so that Caps Lock
 * does not make Ctrl+W stop working.
 */
export function closesWindow(e: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'defaultPrevented'>): boolean {
  if (e.defaultPrevented) return false;
  return e.key === 'Escape' || (e.ctrlKey && e.key.toLowerCase() === 'w');
}

/** What a key press does in the window: goes to the find field, puts the taskbar back, empties the field, or closes the window. */
export type KeyDoes = 'find' | 'putBack' | 'clear' | 'close' | null;

type Press = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'defaultPrevented' | 'isComposing' | 'keyCode'>;

/**
 * What a key press does, given whether the find field holds something and whether the question of the taskbar's trial is up and to be seen (not
 * while another page is open or results stand in its place: the window says so). Ctrl+F goes to the field from anywhere. Escape is Put It Back while that
 * question is there, wherever the focus is: that is the safe answer, as in the box that Windows shows after a change of the resolution. Otherwise
 * it empties the field first (as in Search), and with nothing to empty it closes the window, as Ctrl+W always does. A key that something else has
 * used, or that belongs to an input method that is composing text (it ends the composition), does nothing here.
 */
export function keyDoes(e: Press, searching: boolean, asking = false): KeyDoes {
  if (e.defaultPrevented || composing(e)) return null;
  if (e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'f') return 'find';
  if (e.key === 'Escape') return asking ? 'putBack' : searching ? 'clear' : 'close';
  return closesWindow(e) ? 'close' : null;
}

/** How things stand in the welcome when a key is pressed. */
export interface AtWelcome {
  /** A button has the keyboard: it takes Enter itself. */
  onButton: boolean;
  /** The question of the taskbar's trial is up (its row is in the fourth step). */
  asking: boolean;
}

/**
 * What a key press does while the welcome is up. Escape and Ctrl+W leave it, which is an answer like Skip; while the question of the taskbar's trial
 * is up, Escape is Put It Back, as in the window, and only the next one leaves. Enter goes on (Continue, and Done at the last step) as long as no
 * button has the keyboard, which takes Enter itself; held down it does nothing more, so that nobody is run through all the steps, and it does nothing
 * while that question is up, which it would seem to answer. There is no find field to go to or to empty. A key that something else has used, or that
 * belongs to an input method that is composing text, does nothing here.
 */
export function welcomeKeyDoes(e: Press & Pick<KeyboardEvent, 'repeat'>, { onButton, asking }: AtWelcome): 'leave' | 'putBack' | 'on' | null {
  if (e.defaultPrevented || composing(e)) return null;
  if (asking && e.key === 'Escape') return 'putBack';
  if (closesWindow(e)) return 'leave';
  return e.key === 'Enter' && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.repeat && !onButton && !asking ? 'on' : null;
}
