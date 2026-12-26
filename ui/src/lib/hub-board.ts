// How the Board arranges what the person chose, kept apart from its drawing so that it can be tested. The Board is a desk: the keys (the connections
// and the quick switches) stand at the left of the faders (display and sound) whatever place the person gave them in the list, and what is left
// stands in rows below, in the person's order.

import type { Block } from './hub';

/** The row of the board that a block stands in. */
export type Band = Block[];

/**
 * Whether two bands are the playing track and the battery, which share a row when the person put them side by side. The keys and faders stand in a
 * band of their own, and no other band has more than one block, so the first part of the first block says what a band is.
 */
function pair(a: Band, b: Band): boolean {
  const [one, two] = [a[0]!.parts[0], b[0]!.parts[0]];
  return (one === 'playing' && two === 'battery') || (one === 'battery' && two === 'playing');
}

/**
 * The rows of the Board, top to bottom. All connections and quick switches stand in ONE row with all levels (the keys first, the faders after), at the
 * place of whichever of them comes first in the person's list. Every other module is a row of its own, in the person's order; only the track and the
 * battery, when they stand next to each other, share one. A row is a list of blocks (keys and faders, or the track and the battery), each with the parts
 * the person chose of it, in the person's order. The blocks that come in are not changed.
 */
export function boardOf(blocks: readonly Block[]): Band[] {
  const bands: Band[] = [];
  let desk: Band | null = null;
  for (const block of blocks) {
    if (block.kind === 'toggles' || block.kind === 'levels') {
      if (!desk) {
        desk = [];
        bands.push(desk);
      }
      const same = desk.find((one) => one.kind === block.kind);
      if (same) same.parts.push(...block.parts);
      else desk.push({ kind: block.kind, parts: [...block.parts] });
    } else {
      for (const part of block.parts) bands.push([{ kind: block.kind, parts: [part] }]);
    }
  }
  // The keys are at the left of the faders, in whichever order the person gave them.
  desk?.sort((a, b) => (a.kind === 'toggles' ? -1 : 0) - (b.kind === 'toggles' ? -1 : 0));
  const rows: Band[] = [];
  for (const band of bands) {
    const last = rows[rows.length - 1];
    if (last && pair(last, band)) last.push(...band);
    else rows.push(band);
  }
  return rows;
}
