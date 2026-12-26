import { describe, expect, it } from 'vitest';
import { entryOf, wordsOf } from '../settings/table';
import type { BarItem, MediaStatus, SystemStatus } from '../types';
import { HOLD_MS, NAME, PRESS, USUAL, holdEnds, holdPlaying, shownItems, thereOf, type Held } from './items';

const media = (more: Partial<MediaStatus> = {}): MediaStatus => ({ title: 'Blue in Green', artist: 'Bill Evans', app: 'Music', playing: true, canPrevious: true, canNext: true, ...more });
const status = (more: Partial<Pick<SystemStatus, 'awake' | 'language' | 'battery'>> = {}) => ({
  awake: false,
  language: '',
  battery: { present: true, percent: 80, charging: false, saver: false },
  ...more,
});
const everywhere = () => true;

describe('the words of the items', () => {
  it('are the table`s, in the table`s order: the bar and the core cannot drift apart', () => {
    expect([...USUAL]).toEqual(wordsOf('bar.items'));
  });

  it('have a name in the common table`s keys and a press, each', () => {
    expect(Object.keys(NAME).sort()).toEqual([...USUAL].sort());
    expect(Object.keys(PRESS).sort()).toEqual([...USUAL].sort());
    for (const key of Object.values(NAME)) expect(key).toMatch(/^bar\.item\.[a-z]+$/);
  });

  it('start as today`s bar has them: the usual list without what plays', () => {
    expect(entryOf('bar.items')?.default).toEqual(USUAL.filter((item) => item !== 'playing'));
  });

  it('press into the Control Hub, Search, or nothing, and only the language is only to be read', () => {
    expect(USUAL.filter((item) => PRESS[item] === null)).toEqual(['language']);
    expect(PRESS.search).toBe('search');
    expect(USUAL.filter((item) => PRESS[item] === 'hub')).toEqual(['awake', 'playing', 'battery', 'network', 'volume', 'hub']);
  });
});

describe('what is drawn, in whose order', () => {
  const usual = ['awake', 'language', 'battery', 'network', 'volume', 'search', 'hub'];

  it('is the person`s order, and the usual one when nobody chose', () => {
    expect(shownItems(usual, everywhere)).toEqual(usual);
    expect(shownItems(['hub', 'search', 'battery'], everywhere)).toEqual(['hub', 'search', 'battery']);
  });

  it('may be empty: then only the clock stands at the right', () => {
    expect(shownItems([], everywhere)).toEqual([]);
  });

  it('leaves out a word that this version does not know, and shows a word once', () => {
    expect(shownItems(['hub', 'weather', 'hub', 'search'], everywhere)).toEqual(['hub', 'search']);
  });

  it('leaves out what is not there: no keep-awake while it is off, no language with one, no battery on a desktop, no title while nothing plays', () => {
    const there = thereOf(status({ awake: false, language: '', battery: { present: false, percent: 0, charging: false, saver: false } }), null);
    expect(shownItems(USUAL, there)).toEqual(['network', 'volume', 'search', 'hub']);
  });

  it('draws what is there, keeping each where the person put it', () => {
    const held: Held = { title: 'x', artist: 'y', app: 'z', live: true, at: 0 };
    const there = thereOf(status({ awake: true, language: 'ENG' }), held);
    expect(shownItems(USUAL, there)).toEqual(USUAL);
    expect(shownItems(['hub', 'playing', 'awake'], there)).toEqual(['hub', 'playing', 'awake']);
  });
});

describe('what is playing', () => {
  const at = 1_000_000;
  const heard = (more: Partial<Held> = {}): Held => ({ title: 'Blue in Green', artist: 'Bill Evans', app: 'Music', live: true, at, ...more });

  it('is shown while it plays, whatever the time', () => {
    expect(holdPlaying(media(), null, at)).toEqual(heard());
    // A song of ten minutes that the core has said nothing new about is still shown at its end.
    expect(holdPlaying(media(), holdPlaying(media(), null, at), at + 10 * 60_000)).toEqual(heard({ at: at + 10 * 60_000 }));
  });

  it('is held for a minute after it stops, counted from the moment the bar was told, and then gone', () => {
    const playing = holdPlaying(media(), null, at);
    const stopped = holdPlaying(null, playing, at + 600_000);
    expect(stopped).toEqual(heard({ live: false, at: at + 600_000 }));
    expect(holdPlaying(null, stopped, at + 600_000 + HOLD_MS - 1)).toBe(stopped);
    expect(holdPlaying(media({ playing: false }), stopped, at + 600_000 + 10_000)).toBe(stopped);
    expect(holdPlaying(null, stopped, at + 600_000 + HOLD_MS)).toBeNull();
    expect(holdPlaying(null, stopped, at + 600_000 + 10 * HOLD_MS)).toBeNull();
  });

  it('is the minute of a song that was stopped for a pause and played again: it begins again each time it is heard', () => {
    const first = holdPlaying(media(), null, at);
    const paused = holdPlaying(media({ playing: false }), first, at + 5_000);
    expect(paused?.live).toBe(false);
    const again = holdPlaying(media(), paused, at + 50_000);
    expect(again).toEqual(heard({ at: at + 50_000 }));
  });

  it('shows the new title as soon as the song changes', () => {
    const first = holdPlaying(media(), null, at);
    expect(holdPlaying(media({ title: 'Peace Piece' }), first, at + 5000)?.title).toBe('Peace Piece');
  });

  it('is not shown for something that was only ever paused, or that has no title', () => {
    expect(holdPlaying(media({ playing: false }), null, at)).toBeNull();
    expect(holdPlaying(media({ title: '   ' }), null, at)).toBeNull();
    expect(holdPlaying(null, null, at)).toBeNull();
  });

  it('says when it ends, so that a timer can take it away, and never while it plays', () => {
    expect(holdEnds(null, at)).toBeNull();
    expect(holdEnds(heard(), at)).toBeNull();
    const stopped = heard({ live: false });
    expect(holdEnds(stopped, at)).toBe(HOLD_MS);
    expect(holdEnds(stopped, at + 20_000)).toBe(HOLD_MS - 20_000);
    expect(holdEnds(stopped, at + HOLD_MS + 5)).toBe(1);
  });

  it('is an item like the others: in the list when the person puts it there, and there while something is held', () => {
    const items: BarItem[] = ['playing', 'volume'];
    expect(shownItems(items, thereOf(status(), null))).toEqual(['volume']);
    expect(shownItems(items, thereOf(status(), holdPlaying(media(), null, at)))).toEqual(['playing', 'volume']);
  });
});
