import { describe, expect, it } from 'vitest';
import { FILE_MANAGER } from './data';
import { isApp, mockIconUrl } from './icons';

const svg = (url: string) => decodeURIComponent(url.slice(url.indexOf(',') + 1));

describe('the stand-in pictures of apps in the two looks', () => {
  it('are on a tile in one shape, which is how they have always been drawn and what is asked for when nothing is said', () => {
    for (const key of ['browser', 'mail', FILE_MANAGER, 'some-app-nobody-drew']) {
      expect(svg(mockIconUrl(key, 64, 'shape'))).toContain('rx="27"');
      expect(mockIconUrl(key)).toBe(mockIconUrl(key, 64, 'shape'));
    }
  });

  it('are the bare drawing with no tile as they are, and each one another picture than on its tile', () => {
    for (const key of ['browser', 'mail', 'terminal', FILE_MANAGER, 'some-app-nobody-drew']) {
      const bare = svg(mockIconUrl(key, 64, 'plain'));
      expect(bare, key).not.toContain('<rect x="8"');
      expect(bare, key).not.toContain('linearGradient');
      expect(mockIconUrl(key, 64, 'plain'), key).not.toBe(mockIconUrl(key, 64, 'shape'));
    }
  });

  it('keeps the two looks of one key apart in what it remembers, whichever is asked first', () => {
    const first = mockIconUrl('chat', 64, 'plain');
    const second = mockIconUrl('chat', 64, 'shape');
    expect(first).not.toBe(second);
    expect(mockIconUrl('chat', 64, 'plain')).toBe(first);
    expect(mockIconUrl('chat', 64, 'shape')).toBe(second);
  });

  it('are the only pictures that have a look: the dock’s own, folders, kinds of file and pictures of files do not change', () => {
    for (const key of ['files', 'grid', 'downloads', 'bin', 'folder', 'folder:abc', 'ext:txt', 'file:0123456789abcdef']) {
      expect(isApp(key), key).toBe(false);
      expect(mockIconUrl(key, 64, 'plain'), key).toBe(mockIconUrl(key, 64, 'shape'));
    }
    for (const key of ['browser', FILE_MANAGER, 'C:\\Apps\\tool.exe', 'pid:7']) expect(isApp(key), key).toBe(true);
  });
});
