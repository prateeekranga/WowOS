import { describe, expect, it } from 'vitest';
import { bump, ICONS_CHANGED, keysTold, told, versionOf } from './icon-version.svelte';

// The record is kept for the life of the page, so each test uses keys of its own.

describe('the version of an icon key', () => {
  it('is 0 for a key the core never told', () => {
    expect(versionOf('never-told-app')).toBe(0);
    expect(versionOf('')).toBe(0);
    expect(versionOf('ext:never')).toBe(0);
  });

  it('goes up by one each time the key is told, and only for that key', () => {
    bump(['one-key']);
    expect(versionOf('one-key')).toBe(1);
    expect(versionOf('another-key')).toBe(0);
    bump(['one-key']);
    bump(['another-key']);
    expect(versionOf('one-key')).toBe(2);
    expect(versionOf('another-key')).toBe(1);
  });

  it('takes many keys in one telling, each once', () => {
    const keys = Array.from({ length: 130 }, (_, i) => `many-${i}`);
    bump(keys);
    expect(keys.every((key) => versionOf(key) === 1)).toBe(true);
    bump(keys.slice(0, 10));
    expect(versionOf('many-0')).toBe(2);
    expect(versionOf('many-9')).toBe(2);
    expect(versionOf('many-10')).toBe(1);
    expect(versionOf('many-129')).toBe(1);
  });

  it('counts a key named twice in one telling twice', () => {
    bump(['twice-key', 'twice-key']);
    expect(versionOf('twice-key')).toBe(2);
  });

  it('does nothing for an empty telling', () => {
    bump([]);
    expect(versionOf('empty-telling')).toBe(0);
  });

  it('keeps keys that look like paths or types apart, letter for letter', () => {
    bump(['ext:txt', 'folder', ':files', 'C:\\Apps\\Tool.exe']);
    expect(versionOf('ext:txt')).toBe(1);
    expect(versionOf('ext:TXT')).toBe(0);
    expect(versionOf('folder')).toBe(1);
    expect(versionOf(':files')).toBe(1);
    expect(versionOf('C:\\Apps\\Tool.exe')).toBe(1);
    expect(versionOf('c:\\apps\\tool.exe')).toBe(0);
  });
});

describe('what the core sends on icons://changed', () => {
  it('is named as the core names it', () => {
    expect(ICONS_CHANGED).toBe('icons://changed');
  });

  it('is read when it is { keys: string[] }', () => {
    expect(keysTold({ keys: ['a', 'b'] })).toEqual(['a', 'b']);
    expect(keysTold({ keys: [] })).toEqual([]);
    expect(keysTold({ keys: ['x'], more: 1 })).toEqual(['x']);
  });

  it('is ignored when it is anything else', () => {
    const wrong: unknown[] = [
      undefined,
      null,
      'keys',
      42,
      true,
      [],
      ['a'],
      {},
      { key: ['a'] },
      { keys: 'a' },
      { keys: null },
      { keys: { 0: 'a', length: 1 } },
      { keys: ['a', 1] },
      { keys: [null] },
      { keys: [['a']] },
    ];
    for (const payload of wrong) expect(keysTold(payload)).toBeNull();
  });

  it('bumps the keys of a good payload and nothing for a wrong one', () => {
    told({ keys: ['told-a', 'told-b'] });
    expect(versionOf('told-a')).toBe(1);
    expect(versionOf('told-b')).toBe(1);
    told({ keys: ['told-c', 7] });
    told('told-d');
    told(null);
    told({ keys: 'told-e' });
    expect(versionOf('told-c')).toBe(0);
    expect(versionOf('told-d')).toBe(0);
    expect(versionOf('told-e')).toBe(0);
  });
});
