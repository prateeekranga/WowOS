// Radio groups the way the platform's own are: one tab stop for the whole group, and the arrow keys
// move through it, checking each as they go.

/**
 * Where an arrow key goes in a radio group of `count`, or null when the key is not one that moves
 * (or there is nothing to move to). Down and Right go on, Up and Left go back, both wrap round.
 * `at` is the index of the radio that has the focus, or -1 when it is not one of them.
 */
export function radioAfter(key: string, at: number, count: number): number | null {
  if (count <= 0) return null;
  const by = key === 'ArrowRight' || key === 'ArrowDown' ? 1 : key === 'ArrowLeft' || key === 'ArrowUp' ? -1 : 0;
  if (by === 0) return null;
  if (at < 0 || at >= count) return by > 0 ? 0 : count - 1;
  return (at + by + count) % count;
}

/**
 * The one radio of a group that Tab stops on: the checked one, or the first when none is checked.
 * A setting file can hold a value that is not among the choices on offer (a shortcut typed by hand);
 * without this the group would then have no tab stop at all.
 */
export function tabStop(checked: readonly boolean[]): number {
  const at = checked.indexOf(true);
  return at < 0 ? 0 : at;
}
