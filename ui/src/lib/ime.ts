/**
 * True for a key press that belongs to an input method that is composing text (Japanese, Chinese,
 * Korean and others). Such a press ends or steers the composition; it is not a command for the page,
 * so a handler of Enter, Escape, Tab or the arrow keys returns first thing when this is true.
 * 229 is the key code browsers give to a key the input method has taken.
 * Korean can deliver one Enter as two events, one while composing and one after it ends: the first is
 * dropped here and the second acts, which is the wanted result.
 */
export function composing(e: Pick<KeyboardEvent, 'isComposing' | 'keyCode'>): boolean {
  return e.isComposing || e.keyCode === 229;
}
