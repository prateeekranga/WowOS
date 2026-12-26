import { describe, expect, it } from 'vitest';
import { t } from '../strings';
import { isConversion, kindKey, spokenOf, titleOf } from './describe';
import { search, type SearchContext } from './sources';

const context: SearchContext = {
  apps: [{ id: 'notes', name: 'Notes' }],
  dock: [
    {
      kind: 'app',
      id: 'browser',
      name: 'Browser',
      icon: 'browser',
      pinned: true,
      running: true,
      attention: false,
      launching: false,
      elevated: false,
      windows: [{ id: 7, title: 'Holiday plans', minimized: false, focused: true }],
    },
  ],
  engine: 'bing',
  theme: 'dark',
  locale: 'en-US',
};

const first = (query: string) => search(query, context)[0]!;

describe('titleOf', () => {
  it('reads a sum as "= answer"', () => {
    expect(titleOf(first('2 + 2'))).toBe('= 4');
  });

  it('puts how a conversion was read in front of its answer', () => {
    expect(titleOf(first('12 km in miles'))).toBe('12 km = 7.456454 mi');
    // The reading that matters most: a bare "m" is the minute here, and "oz" the fluid ounce.
    expect(titleOf(first('90 m to h'))).toBe('90 min = 1.5 h');
    expect(titleOf(first('8 oz in ml'))).toBe('8 US fl oz = 236.5882 mL');
    expect(titleOf(first('1 pint in ml'))).toBe('1 US pt = 473.1765 mL');
  });

  it('says what the web row will search for, and leaves the other rows as they are', () => {
    const found = search('holiday', context);
    expect(titleOf(found.at(-1)!)).toBe(t('search.web', { query: 'holiday' }));
    expect(titleOf(found[0]!)).toBe('Holiday plans');
    expect(titleOf(first('note'))).toBe('Notes');
  });

  it('gives the address row its own address, not the web search words', () => {
    const address = search('example.com', context)[0]!;
    expect(address.key).toBe('address');
    expect(titleOf(address)).toBe('example.com');
  });
});

describe('kindKey', () => {
  it('labels a conversion "Conversion" and a sum "Calculator"', () => {
    expect(t(kindKey(first('12 km in miles')))).toBe('Conversion');
    expect(t(kindKey(first('2 + 2')))).toBe('Calculator');
    expect(isConversion(first('12 km in miles'))).toBe(true);
    expect(isConversion(first('2 + 2'))).toBe(false);
  });

  it('labels every other kind as before', () => {
    expect(t(kindKey(first('note')))).toBe('App');
    expect(t(kindKey(first('holiday')))).toBe('Window');
    expect(t(kindKey(first('night light')))).toBe('Windows Settings');
    expect(t(kindKey(first('wallpaper')))).toBe('WowOS Settings');
    expect(t(kindKey(first('reboot')))).toBe('Action');
    expect(t(kindKey(search('zzzz', context)[0]!))).toBe('Web');
  });
});

describe('spokenOf', () => {
  it('says a sum and a conversion in words, with no "=" for a screen reader to drop or misread', () => {
    expect(spokenOf(first('0.125 * 8'))).toBe('result 1');
    expect(spokenOf(first('2^40'))).toBe('result 1,099,511,627,776');
    expect(spokenOf(first('90 m to h'))).toBe('90 min equals 1.5 h');
    expect(spokenOf(first('12 km in miles'))).toBe('12 km equals 7.456454 mi');
    expect(spokenOf(first('0.125 * 8'))).not.toContain('=');
    expect(spokenOf(first('90 m to h'))).not.toContain('=');
  });

  it('says every other row as it is drawn', () => {
    expect(spokenOf(first('note'))).toBe(titleOf(first('note')));
    expect(spokenOf(first('holiday'))).toBe('Holiday plans');
    expect(spokenOf(search('zzzz', context).at(-1)!)).toBe(t('search.web', { query: 'zzzz' }));
  });
});

describe('a file row', () => {
  const found = search('zzzz', {
    ...context,
    fileSet: 2,
    files: [
      { row: 0, name: 'Budget.xlsx', place: '~\\Documents', path: 'C:\\Users\\someone\\Documents\\Budget.xlsx', folder: false, modified: null, ext: 'xlsx', runs: false, icon: 'ext:xlsx' },
      { row: 1, name: 'Reports', place: 'D:\\Work', path: 'D:\\Work\\Reports', folder: true, modified: null, ext: '', runs: false, icon: 'folder' },
      { row: 2, name: 'setup\u202Etxt.exe', place: '~\\Downloads', path: 'C:\\Users\\someone\\Downloads\\setup.exe', folder: false, modified: null, ext: 'exe', runs: true, icon: 'ext:exe' },
    ],
  }).filter((r) => r.kind === 'file');

  it('is titled by its name, with what could turn its ending around made visible', () => {
    expect(titleOf(found[0]!)).toBe('Budget.xlsx');
    expect(titleOf(found[2]!)).toBe('setup\ufffdtxt.exe');
  });

  it('has the plain word for its kind, as a string key', () => {
    expect(t(kindKey(found[0]!))).toBe('File');
    expect(t(kindKey(found[1]!))).toBe('Folder');
  });

  it('is said as its name, its kind and its place', () => {
    expect(spokenOf(found[0]!)).toBe('Budget.xlsx, File, in ~\\Documents');
    expect(spokenOf(found[1]!)).toBe('Reports, Folder, in D:\\Work');
    expect(spokenOf(found[2]!)).toContain(t('search.files.revealSpoken'));
  });
});
