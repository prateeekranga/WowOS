import { bridge } from './bridge';

/**
 * To be called for a click that chooses something in a window that goes away for it, before the core is asked for what was chosen.
 *
 * Many people double-click out of habit. The first click opens the file, the app or the window, and the second one would then go to
 * whatever is behind the window that has gone: another program would come forward, or one of its buttons would be pressed. The core
 * keeps that click for itself (`second_click.rs`).
 */
export function keepSecondClick(e: MouseEvent): void {
  // A click that was made by a key or by an assistive tool has no second one, and the pointer may be anywhere.
  if (e.type === 'click' && e.detail === 0) return;
  void bridge().invoke('keep_second_click');
}
