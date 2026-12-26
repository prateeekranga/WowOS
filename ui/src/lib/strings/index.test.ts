import { describe, expect, it } from 'vitest';
import { t } from '.';

describe('t', () => {
  it('fills a placeholder and leaves one without a value as it is', () => {
    expect(t('search.web', { query: 'cats' })).toContain('cats');
    expect(t('forceQuit.shared')).toContain('{others}');
    expect(t('forceQuit.shared', { name: 'x' })).toContain('{others}');
  });

  it('writes a value as it is, whatever characters it holds', () => {
    // Replacement patterns of String.replace: $$ is one dollar, $& the matched text.
    expect(t('search.web', { query: 'price $$$ cheap' })).toContain('price $$$ cheap');
    expect(t('search.web', { query: '$& and $` and $\'' })).toContain('$& and $` and $\'');
    expect(t('search.web', { query: '$1' })).toContain('$1');
  });

  it('does not fill a placeholder that came in with a value', () => {
    // The first value looks like the second placeholder: it must stay as typed.
    expect(t('grid.page', { page: '{pages}', pages: 5 })).toBe('Page {pages} of 5');
    expect(t('grid.page', { pages: 5, page: '{pages}' })).toBe('Page {pages} of 5');
    expect(t('grid.page', { page: 2, pages: 5 })).toBe('Page 2 of 5');
  });

  it('does not take a name from the prototype', () => {
    expect(t('forceQuit.question', {})).toContain('{name}');
  });
});
