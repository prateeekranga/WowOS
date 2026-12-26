import { describe, expect, it } from 'vitest';
import { blocksOf } from './hub';
import { boardOf } from './hub-board';

const COMPUTER = { brightness: 0.7, battery: { present: true } } as Parameters<typeof blocksOf>[1];

/** The rows of the Board for a list of modules, as `kind:part,part` for each block, the blocks of a row joined by ` | `. */
function rows(modules: string[], status = COMPUTER): string[] {
  return boardOf(blocksOf(modules, status)).map((band) => band.map((block) => `${block.kind}:${block.parts.join(',')}`).join(' | '));
}

describe('the rows of the Board', () => {
  it('puts the keys and the faders in one row, and the track and the battery in one, for the usual modules', () => {
    expect(rows(['connections', 'switches', 'display', 'sound', 'playing', 'battery'])).toEqual([
      'toggles:connections,switches | levels:display,sound',
      'playing:playing | figures:battery',
    ]);
  });

  it('gives the readings a row of their own, below the track and the battery', () => {
    expect(rows(['connections', 'switches', 'display', 'sound', 'playing', 'battery', 'readings'])[1]).toBe('playing:playing | figures:battery');
    expect(rows(['connections', 'switches', 'display', 'sound', 'playing', 'battery', 'readings'])[2]).toBe('figures:readings');
  });

  it('keeps the faders at the right of the keys wherever the person put them', () => {
    expect(rows(['display', 'sound', 'connections', 'switches'])).toEqual(['toggles:connections,switches | levels:display,sound']);
    expect(rows(['sound', 'connections', 'display'])).toEqual(['toggles:connections | levels:sound,display']);
  });

  it('gathers keys and faders that are apart into the row of the first of them, and keeps what lies between in its own order', () => {
    expect(rows(['playing', 'connections', 'battery', 'display', 'switches'])).toEqual([
      'playing:playing',
      'toggles:connections,switches | levels:display',
      'figures:battery',
    ]);
  });

  it('puts only the faders, or only the keys, in a row of their own', () => {
    expect(rows(['display', 'sound'])).toEqual(['levels:display,sound']);
    expect(rows(['switches', 'connections'])).toEqual(['toggles:switches,connections']);
  });

  it('puts the track and the battery in one row in whichever order they stand, and leaves them apart when something lies between', () => {
    expect(rows(['battery', 'playing'])).toEqual(['figures:battery | playing:playing']);
    expect(rows(['playing', 'readings', 'battery'])).toEqual(['playing:playing', 'figures:readings', 'figures:battery']);
    expect(rows(['playing', 'battery', 'readings'])).toEqual(['playing:playing | figures:battery', 'figures:readings']);
    expect(rows(['readings', 'battery', 'playing'])).toEqual(['figures:readings', 'figures:battery | playing:playing']);
  });

  it('leaves out what the computer lacks, as the blocks do, and leaves nothing in a hub with nothing in it', () => {
    const none = { brightness: null, battery: { present: false } } as Parameters<typeof blocksOf>[1];
    expect(rows(['display', 'sound', 'playing', 'battery'], none)).toEqual(['levels:sound', 'playing:playing']);
    expect(rows([])).toEqual([]);
  });

  it('draws every part once, and does not change the blocks it was given', () => {
    const blocks = blocksOf(['connections', 'playing', 'display', 'switches', 'sound', 'readings', 'battery'], COMPUTER);
    const before = JSON.stringify(blocks);
    const parts = boardOf(blocks).flatMap((band) => band.flatMap((block) => block.parts));
    expect(parts.sort()).toEqual(['battery', 'connections', 'display', 'playing', 'readings', 'sound', 'switches']);
    expect(JSON.stringify(blocks)).toBe(before);
  });
});
