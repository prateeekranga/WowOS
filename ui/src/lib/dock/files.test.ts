import { describe, expect, it } from 'vitest';
import { NOTHING_TAKES, filesEvent, takenBy } from './files';

describe('filesEvent', () => {
  it('reads where something is dragged and which question that is', () => {
    expect(filesEvent({ phase: 'over', ask: 3, x: 12.5, y: 80 })).toEqual({ phase: 'over', ask: 3, x: 12.5, y: 80, folders: false });
    expect(filesEvent({ phase: 'drop', ask: 4, x: 0, y: -1 })).toEqual({ phase: 'drop', ask: 4, x: 0, y: -1, folders: false });
  });

  it('knows folders, which can stay in the dock, only when the core says so', () => {
    expect(filesEvent({ phase: 'over', ask: 3, x: 1, y: 1, folders: true })).toMatchObject({ folders: true });
    for (const folders of [false, 'true', 1, null]) expect(filesEvent({ phase: 'over', ask: 3, x: 1, y: 1, folders })).toMatchObject({ folders: false });
  });

  it('reads that it has gone, which has no place', () => {
    expect(filesEvent({ phase: 'leave' })).toEqual({ phase: 'leave' });
    expect(filesEvent({ phase: 'leave', ask: 9, x: 1, y: 1 })).toEqual({ phase: 'leave' });
  });

  it('makes nothing of a message of another shape', () => {
    for (const odd of [null, undefined, 'over', 7, {}, { phase: 'enter', ask: 1, x: 1, y: 1 }]) expect(filesEvent(odd)).toBeNull();
    for (const ask of [undefined, null, '1', 1.5, -1, Number.NaN, 2 ** 60]) expect(filesEvent({ phase: 'over', ask, x: 1, y: 1 })).toBeNull();
    for (const x of [undefined, null, '1', Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(filesEvent({ phase: 'over', ask: 1, x, y: 1 })).toBeNull();
      expect(filesEvent({ phase: 'drop', ask: 1, x: 1, y: x })).toBeNull();
    }
  });
});

describe('takenBy', () => {
  it('is the item that takes what is dragged, or none', () => {
    expect(takenBy({ id: 'notes', place: null })).toEqual({ id: 'notes', place: false });
    for (const none of [{ id: null, place: null }, { id: 5 }, { place: true }, {}, null, undefined, 'notes']) expect(takenBy(none)).toEqual(NOTHING_TAKES);
  });

  it('is a place between the folders of the dock', () => {
    for (const before of [null, 'folder:1']) expect(takenBy({ id: null, place: { before } })).toEqual({ id: '', place: true });
  });
});
