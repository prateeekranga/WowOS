/**
 * What the core says about something that is dragged over the dock from another program (`dock://files`). The engine reports no
 * pointer then: the program the drag began in holds the mouse. `over` and `drop` say where the pointer is, in the window, and
 * are questions with a number: the answer (`files_aim`) is the item that is there, or a place between the folders of the dock. After
 * `drop` nothing is dragged any more, and after `leave` it has gone from the dock. What is dragged is not said, only whether all of
 * it is `folders`, which can stay in the dock.
 */
export type FilesEvent = { phase: 'over' | 'drop'; ask: number; x: number; y: number; folders: boolean } | { phase: 'leave' };

/** Reads what the core sent; null for anything of another shape. */
export function filesEvent(payload: unknown): FilesEvent | null {
  if (typeof payload !== 'object' || payload === null) return null;
  const { phase, ask, x, y, folders } = payload as Record<string, unknown>;
  if (phase === 'leave') return { phase };
  if (phase !== 'over' && phase !== 'drop') return null;
  if (typeof ask !== 'number' || !Number.isSafeInteger(ask) || ask < 0) return null;
  if (typeof x !== 'number' || typeof y !== 'number' || !Number.isFinite(x) || !Number.isFinite(y)) return null;
  return { phase, ask, x, y, folders: folders === true };
}

/** What takes that which is dragged: the item with this id, or a place between the folders. */
export interface Taker {
  id: string;
  place: boolean;
}

export const NOTHING_TAKES: Taker = { id: '', place: false };

/** The same from `dock://files-takes`. Another shape means that nothing does. */
export function takenBy(payload: unknown): Taker {
  if (typeof payload !== 'object' || payload === null) return NOTHING_TAKES;
  const { id, place } = payload as { id?: unknown; place?: unknown };
  return { id: typeof id === 'string' ? id : '', place: typeof place === 'object' && place !== null };
}
