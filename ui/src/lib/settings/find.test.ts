import { describe, expect, it } from 'vitest';
import { initialState } from '../mock/data';
import type { AppInfo, ShellState } from '../types';
import { findPlaces, wordsOf } from './find';
import { allPlaces, here } from './places';

const info: AppInfo = {
  version: '1.0.0',
  safe: false,
  mode: 'full',
  taskbar: 'hidden',
  shortcut: 'on',
  overviewShortcut: 'on',
  appShortcut: 'on',
  winKey: true,
  undo: null,
};

/** A state in which every row that can be missing is there, and one in which each is missing. */
function full(): ShellState {
  const s = initialState();
  s.displays = [...s.displays, { ...s.displays[0]!, id: 'second', primary: false }];
  // Magnification on with sizes that are neither Subtle nor Large: the row of the largest size and the row of the reach are there only with Custom.
  s.settings.dock.magnify = true;
  s.settings.dock.magnifyScale = 1.5;
  s.settings.dock.magnifyReach = 2.4;
  return s;
}
function bare(): ShellState {
  const s = initialState();
  s.displays = s.displays.slice(0, 1);
  s.settings.dock.magnify = false;
  return s;
}

/** Magnification on at one of its two ready-made sets (Large, as the dock comes): the sliders of the largest size and the reach are not there. */
function preset(): ShellState {
  const s = full();
  s.settings.dock.magnifyScale = 1.7;
  s.settings.dock.magnifyReach = 2.6;
  return s;
}
/** The wallpaper is the slideshow of a folder of the person's own pictures: how often, in what order and how it fits are there. */
function folder(): ShellState {
  const s = full();
  s.settings.wallpaper.source = 'folder';
  return s;
}

const names = (text: string, s: ShellState = full(), i: AppInfo | null = info) => findPlaces(text, s, i).map((found) => found.name);

describe('what a person types', () => {
  it('leaves out the small words and the single letters, and keeps a number', () => {
    expect(wordsOf('Make the dock smaller')).toEqual(['dock', 'smaller']);
    expect(wordsOf('I want to turn it on')).toEqual([]);
    expect(wordsOf('turn it off')).toEqual([]);
    expect(wordsOf('24')).toEqual(['24']);
    expect(wordsOf('  Clock, seconds! ')).toEqual(['clock', 'seconds']);
  });
});

describe('finding a row', () => {
  it('finds the size of the dock for "make the dock smaller", first', () => {
    expect(names('make the dock smaller')[0]).toBe('dock.size');
  });

  it('finds the seconds of the clock', () => {
    expect(names('clock seconds')[0]).toBe('bar.clockSeconds');
  });

  it('finds the 24 hour clock for "24"', () => {
    expect(names('24')).toContain('bar.clock24h');
    expect(names('24')[0]).toBe('bar.clock24h');
  });

  it('finds the row about transparency of Windows for "transparent"', () => {
    expect(names('transparent')).toContain('windows.transparency');
  });

  it('finds a row by a word of its title, in any order, and by a word of its note', () => {
    expect(names('size dock')).toContain('dock.size');
    expect(names('seconds clock')[0]).toBe('bar.clockSeconds');
    // "sign in" is in the note of the start-up row and not in its title.
    expect(names('sign in')).toContain('general.startAtLogin');
  });

  it('finds a row with one letter wrong in a word of four letters or more, and with two neighbouring letters swapped', () => {
    expect(names('magnifikation')).toContain('dock.magnify');
    expect(names('magnifcation')).toContain('dock.magnify');
    expect(names('secnods')).toContain('bar.clockSeconds');
  });

  it('puts a row whose title has the word before one that only has it in a note', () => {
    expect(names('magnify')[0]).toBe('dock.magnify');
  });

  it('finds nothing for nonsense, for words that are all small, and for nothing', () => {
    expect(names('qwzxv plmk')).toEqual([]);
    expect(names('what is the')).toEqual([]);
    expect(names('')).toEqual([]);
    expect(names('   ')).toEqual([]);
  });

  it('wants every word that counts to be found in the row', () => {
    expect(names('dock seconds')).not.toContain('bar.clockSeconds');
  });

  it('lets go of one word that nothing knows, and of no more than one', () => {
    // "zebra" is in no row: it is a slip, and the rows of "clock" answer.
    expect(names('clock zebra')).toEqual(names('clock'));
    expect(names('clock zebra')).toContain('bar.clockSeconds');
    expect(names('zebra dock size')).toEqual(names('dock size'));
    // Two words that nothing knows are no slip, and a word that some other row has is not let go of.
    expect(names('clock zebra yak')).toEqual([]);
    expect(names('qwzxv plmk')).toEqual([]);
    expect(names('dock seconds')).not.toContain('bar.clockSeconds');
  });

  it('answers the same for capitals and accents', () => {
    expect(names('DOCK SIZE')).toEqual(names('dock size'));
    expect(names('dock sízé')).toEqual(names('dock size'));
  });
});

describe('a sentence in a person\'s own words', () => {
  it('finds the row that has most of the words when no row has all of them', () => {
    // "put" and "when" and "goes" are in no row on the page of the dock: the others are in one.
    expect(names('put the dock on the left')[0]).toBe('dock.position');
    expect(names('icons grow when the mouse goes over')[0]).toBe('dock.magnify');
    expect(names('stop the dock from getting in the way')[0]).toBe('dock.autoHide');
    expect(names('change the hotkey for search')[0]).toBe('search.shortcut');
  });

  it('lets a word go only from a sentence of three words or more, and only while half of it or more is found', () => {
    expect(names('qwzxv plmk lorem')).toEqual([]);
    // One of four words found is less than half.
    expect(names('qwzxv plmk lorem dock')).toEqual([]);
    expect(names('qwzxv plmk dock size')).toContain('dock.size');
  });

  it('does not look for part of a sentence when a row has all of it', () => {
    // The seconds row has the three words, so the date row (which has "clock" and "show") is not offered beside it.
    expect(names('clock seconds show')).toEqual(['bar.clockSeconds']);
    expect(names('dock size icons')[0]).toBe('dock.size');
    expect(names('dock size icons')).not.toContain('dock.spacing');
  });

  it('knows a word by its stem: "searching" is "search", "icons" are "icon"', () => {
    expect(names('change the shortcut for searching')[0]).toBe('search.shortcut');
    expect(names('exit the program')[0]).toBe('general.quit');
    expect(names('hide the date')[0]).toBe('bar.clockDate');
  });

  it('does not lead to a row that is not shown now, whole or in part', () => {
    const s = bare();
    const none = { ...info, mode: 'safe' as const };
    for (const text of ['put the dock on the left', 'which of the displays shows the bar', 'make the largest size of the dock bigger']) {
      for (const name of names(text, s, none)) expect(here(name, s, none), `${text} -> ${name}`).toBe(true);
    }
  });
});

describe('only what is there', () => {
  it('does not lead to a row that is not shown now', () => {
    const s = bare();
    const none = { ...info, mode: 'safe' as const };
    for (const text of ['displays', 'display', 'dock', 'magnify', 'taskbar', 'windows key', 'bar', 'search']) {
      for (const name of names(text, s, none)) expect(here(name, s, none), `${text} -> ${name}`).toBe(true);
    }
    expect(names('which displays', s, none)).not.toContain('bar.displays');
    expect(names('largest size', s, none)).not.toContain('dock.magnifyScale');
    expect(names('hide taskbar', s, none)).not.toContain('general.hideTaskbar');
  });

  it('leads to them when they are there', () => {
    expect(names('which displays')).toContain('bar.displays');
    expect(names('largest size')).toContain('dock.magnifyScale');
    expect(names('largest size', preset())).toEqual(['dock.magnify']);
    expect(names('hide taskbar')).toContain('general.hideTaskbar');
  });

  it('leads to the switch of the taskbar that the start has: its own in a plain start, with a trial beside the taskbar, none in safe mode', () => {
    const beside = { ...info, mode: 'beside' as const, taskbar: 'shown' as const };
    const safe = { ...info, mode: 'safe' as const };
    for (const text of ['hide the windows taskbar', 'taskbar', 'hide taskbar', 'remove taskbar', 'start menu', 'tray']) {
      if (text !== 'tray') expect(names(text, full(), beside), `${text}, beside`).toContain('general.inPlace');
      expect(names(text, full(), beside), `${text}, beside`).not.toContain('general.hideTaskbar');
      expect(names(text, full(), info), `${text}, plain`).toContain('general.hideTaskbar');
      expect(names(text, full(), info), `${text}, plain`).not.toContain('general.inPlace');
      expect(names(text, full(), safe), `${text}, safe`).not.toContain('general.inPlace');
      expect(names(text, full(), safe), `${text}, safe`).not.toContain('general.hideTaskbar');
    }
    expect(names('hide the windows taskbar', full(), beside)[0]).toBe('general.inPlace');
    expect(names('windows key opens search', full(), beside)[0]).toBe('search.winKey');
    expect(names('windows key opens search', full(), safe)).not.toContain('search.winKey');
    // Nothing is led to that is not shown.
    for (const text of ['taskbar', 'windows key', 'hide the windows taskbar']) {
      for (const own of [beside, info, safe]) for (const name of names(text, full(), own)) expect(here(name, full(), own), `${text} -> ${name}`).toBe(true);
    }
  });

  it('knows no row of a setting that has no row yet (the wallpaper and the Control Hub come with their pages)', () => {
    for (const text of ['wallpaper', 'drawn', 'hub modules', 'palette']) {
      for (const name of names(text)) expect(allPlaces().map(([own]) => own), name).toContain(name);
    }
  });
});

describe('twenty things a person might type, and the row each is for', () => {
  // Written as people say it, not from the words of the rows. The row asked for must come first (these are the rows of the pages that are there
  // as they are; a page that is added brings its own).
  const wanted: [string, string][] = [
    ['open at login', 'general.startAtLogin'],
    ['hide the windows taskbar', 'general.hideTaskbar'],
    ['bluetooth', 'general.windowsSettings'],
    ['quit', 'general.quit'],
    ['windows accent color', 'windows.accent'],
    ['make the menu bar taller', 'bar.height'],
    ['file edit view menus', 'bar.standardMenus'],
    ['show the date in the clock', 'bar.clockDate'],
    ['seconds', 'bar.clockSeconds'],
    ['military time', 'bar.clock24h'],
    ['make the dock smaller', 'dock.size'],
    ['zoom icons when hovering', 'dock.magnify'],
    ['move the dock to the left', 'dock.position'],
    ['hide the dock automatically', 'dock.autoHide'],
    ['window thumbnails', 'dock.previews'],
    ['add a folder to the dock', 'dock.folders'],
    ['change the search hotkey', 'search.shortcut'],
    ['windows key opens search', 'search.winKey'],
    ['use google', 'search.webEngine'],
    ['hot corner top left', 'corners.topLeft'],
    ['press space to preview files', 'general.quickPreview'],
    ['mission control shortcut', 'overview.shortcut'],
    ['open the log files', 'about.logs'],
  ];

  for (const [typed, row] of wanted) {
    it(`finds ${row} first for "${typed}"`, () => {
      expect(names(typed)[0]).toBe(row);
    });
  }

  it('has a row for each of them that exists on a page the window draws', () => {
    for (const [, row] of wanted) expect(allPlaces().map(([name]) => name), row).toContain(row);
  });
});

describe('a word that is a little wrong', () => {
  it('finds the row it was meant for when no row has the word as it was typed', () => {
    expect(names('clik')).toContain('dock.minimizeOnClick');
    expect(names('dok size')).toContain('dock.size');
  });

  it('does not find rows by a word that is only like it, once a row has the word itself: "clock" is not "click"', () => {
    expect(names('clock')).toEqual(expect.arrayContaining(['bar.clockDate', 'bar.clockSeconds', 'bar.clock24h']));
    expect(names('clock')).not.toContain('dock.minimizeOnClick');
    expect(names('seconds')).toContain('bar.clockSeconds');
  });
});

describe('a word with another ending than the row has', () => {
  // [typed, the row that has to come first]
  const wanted: [string, string][] = [
    ['stop the dock hiding', 'dock.autoHide'],
    ['stop dock hiding', 'dock.autoHide'],
    ['dock hides', 'dock.autoHide'],
    ['hidden dock', 'dock.autoHide'],
    ['logs', 'about.logs'],
    ['bigger icons', 'dock.size'],
    ['searching files', 'search.files'],
  ];
  for (const [typed, row] of wanted) it(`finds ${row} first for "${typed}"`, () => expect(names(typed)[0]).toBe(row));

  it('finds the strength of the glass for "make the glass clearer"', () => {
    expect(names('make the glass clearer')).toEqual(expect.arrayContaining(['appearance.glass', 'bar.glass', 'dock.glass']));
  });

  it('never looks for a word that is nearly like it in a note, which is a sentence: "reset" is not "Rest the pointer on ..."', () => {
    expect(names('reset')).not.toContain('dock.previews');
    expect(names('rests the pointer')[0]).toBe('dock.previews');
  });

  it('takes no scattered letters of a line of words for the word: "left" does not end the program', () => {
    expect(names('logs')[0]).not.toBe('general.startAtLogin');
    expect(names('previews')).toContain('dock.previews');
  });
});

describe('what a person says as it stands', () => {
  // Several words that are written down for a row together are worth more than each of them by itself in another.
  const wanted: [string, string][] = [
    ['start with windows', 'general.startAtLogin'],
    ['autostart', 'general.startAtLogin'],
    ['launch on boot', 'general.startAtLogin'],
    ['hard to read', 'appearance.glass'],
    ['hills', 'wallpaper.design'],
    ['cloth', 'wallpaper.design'],
    ['pink wallpaper', 'wallpaper.palette'],
    ['8k', 'wallpaper.save'],
    ['hue', 'wallpaper.hue'],
    ['change wallpaper daily', 'wallpaper.change'],
    ['different picture on each monitor', 'wallpaper.displays'],
    ['slideshow of my own pictures', 'wallpaper.folder'],
    ['bouncy', 'appearance.motion'],
    ['slow animations', 'appearance.motion'],
    // Both the symbol of the bar and the part of the Control Hub answer; the bar's is what is usually meant.
    ['hide battery', 'bar.items'],
    ['old look', 'appearance.material'],
    ['12 hour', 'bar.clock24h'],
    ['12-hour', 'bar.clock24h'],
    ['quick look', 'general.quickPreview'],
    ['version', 'about.version'],
    ['update', 'about.version'],
    ['turn off animations', 'appearance.motion'],
    ['welcome', 'about.welcome'],
    ['tour', 'about.welcome'],
    ['tutorial', 'about.welcome'],
    ['introduction', 'about.welcome'],
    ['getting started', 'about.welcome'],
  ];
  for (const [typed, row] of wanted) it(`finds ${row} first for "${typed}"`, () => expect(names(typed)[0]).toBe(row));

  it('offers both cures for words that are hard to read: denser glass, and the colour of the text', () => {
    expect(names('hard to read').slice(0, 2)).toEqual(['appearance.glass', 'appearance.text']);
  });
});

describe('the rows that came with 0.3.0', () => {
  // [typed, the row that has to come first]
  const wanted: [string, string][] = [
    ['rounded menu bar', 'bar.look'],
    ['floating menu bar', 'bar.look'],
    ['menu bar icons', 'bar.items'],
    ['battery percentage', 'bar.batteryPercent'],
    ['space between menu bar symbols', 'bar.spacing'],
    ['date format', 'bar.clockForm'],
    ['date under the time', 'bar.clockStacked'],
    ['logo', 'bar.logo'],
    ['click on the logo', 'bar.logoOpens'],
    ['dock shelf', 'dock.shelf'],
    ['dock distance from the edge', 'dock.edgeGap'],
    ['round corners of the dock', 'dock.roundness'],
    ['space between icons', 'dock.spacing'],
    ['magnification reach', 'dock.magnifyReach'],
    ['dock indicator', 'dock.mark'],
    ['recycle bin', 'dock.items.bin'],
    ['trash', 'dock.items.bin'],
    ['launchpad', 'dock.items.grid'],
    ['calendar tile', 'dock.items.today'],
    ['middle click', 'dock.middleClick'],
    ['several windows', 'dock.severalWindows'],
    ['dock delay', 'dock.showDelay'],
    ['app grid columns', 'appGrid.columns'],
    ['app grid rows', 'appGrid.rows'],
    ['app grid plain color', 'appGrid.background'],
    ['app grid names', 'appGrid.names'],
    ['launchpad size', 'appGrid.size'],
    ['app grid window', 'appGrid.frame'],
    ['app grid full screen', 'appGrid.frame'],
    ['app grid darker', 'appGrid.darkness'],
    ['hidden apps', 'grid.hidden'],
    ['show hidden app again', 'grid.hidden'],
    ['app grid remember page', 'appGrid.page'],
    ['search preview', 'search.look'],
    ['search results rows', 'search.rows'],
    ['calculator', 'search.answers'],
    ['search engine', 'search.webEngine'],
    ['duckduckgo', 'search.webEngine'],
    ['learn what i open', 'search.learn'],
    ['forget history', 'search.forget'],
    ['folders that are searched', 'search.folders'],
    ['which folders does search look in', 'search.folders'],
    ['search indexed locations', 'search.folders'],
    ['calendar in the control hub', 'hub.today'],
  ];
  for (const [typed, row] of wanted) it(`finds ${row} first for "${typed}"`, () => expect(names(typed)[0]).toBe(row));

  it('finds the address of an own engine for "search address" while the engine is that, and not while it is another', () => {
    const own = full();
    own.settings.search.webEngine = 'own';
    expect(names('search address', own)[0]).toBe('search.webAddress');
    expect(names('search address')).not.toContain('search.webAddress');
  });

  it('still finds a row that is dimmed, since it is there and says why', () => {
    const s = full();
    s.settings.dock.shelf = 'edge';
    expect(names('dock distance from the edge', s)[0]).toBe('dock.edgeGap');
  });
});

describe('what the person sees for a word', () => {
  it('gives the rows of the clock, and only those, for "clock"', () => {
    const rows = names('clock');
    for (const row of rows) expect(row, row).toMatch(/^bar\.clock/);
    expect(rows.length).toBeGreaterThanOrEqual(3);
  });

  it('gives the rows that are about see-through glass for "transparent", those that change it first and the one that only shows Windows\' own last', () => {
    for (const typed of ['transparent', 'see through', 'see-through', 'transparency']) {
      const rows = names(typed);
      expect(rows[0], typed).toMatch(/^appearance\.(material|glass)$/);
      expect(rows, typed).toEqual(expect.arrayContaining(['appearance.glass', 'bar.glass', 'dock.glass']));
      expect(rows.at(-1), typed).toBe('windows.transparency');
    }
  });

  it('gives the switch of dark mode for "dark mode", and not the wallpaper that follows it', () => {
    for (const typed of ['dark mode', 'night mode', 'dark', 'light mode']) expect(names(typed)[0], typed).toBe('windows.theme');
  });

  it('gives the pages to choose from for "reset", and the one that is named', () => {
    const resets = allPlaces().map(([name]) => name).filter((name) => name.endsWith('.reset'));
    for (const typed of ['reset', 'reset all', 'restore defaults', 'factory reset', 'default settings', 'reset everything']) {
      // The row of the hidden apps says that Reset leaves them hidden, so it answers "reset" too, after the pages.
      const found = names(typed);
      expect(found.slice(0, resets.length), typed).toEqual(resets);
      expect(found.slice(resets.length), typed).toSatisfy((rest: string[]) => rest.every((name) => name === 'grid.hidden'));
    }
    expect(names('reset dock')).toEqual(['dock.reset']);
    expect(names('undo')).toEqual(expect.arrayContaining(resets));
  });

  it('gives each row once', () => {
    for (const text of ['clock', 'transparent', 'dock', 'glass', 'windows']) {
      const rows = names(text);
      expect(new Set(rows).size, text).toBe(rows.length);
    }
  });
});

describe('the errands of a person who does not know what the rows are called', () => {
  // [typed, the row that has to come first]
  const wanted: [string, string][] = [
    ['search should not show web results', 'search.web'],
    ['no web results', 'search.web'],
    ['web results', 'search.web'],
    ['give my settings to a friend', 'general.saveSettings'],
    ['share settings', 'general.saveSettings'],
    ['send settings to a friend', 'general.saveSettings'],
    ['move to another computer', 'general.saveSettings'],
    ['calm', 'appearance.styles'],
    ['simple', 'appearance.styles'],
    ['minimal', 'appearance.styles'],
    ['make the dock like a pill', 'dock.look'],
    ['the clock should show the date below', 'bar.clockStacked'],
    ['holiday pictures', 'wallpaper.folder'],
    ['new picture every morning', 'wallpaper.change'],
    ['dock shelf', 'dock.shelf'],
    ['pill', 'dock.look'],
    ['capsule', 'dock.look'],
    ['hub', 'hub.look'],
    ['control hub', 'hub.look'],
    ['corners', 'corners.topLeft'],
    ['menu bar pill', 'bar.look'],
  ];
  for (const [typed, row] of wanted) it(`finds ${row} first for "${typed}"`, () => expect(names(typed)[0]).toBe(row));

  it('does not offer Downloads, Quit or Actions for a word that is only a piece of theirs: "calm down" is no download', () => {
    expect(names('calm down')).toEqual([]);
  });

  it('gives the pages of Reset for "reset everything" too', () => {
    expect(names('reset everything').slice(0, 3)).toEqual(['appearance.reset', 'wallpaper.reset', 'bar.reset']);
  });

  it('leads to the row of the largest size and of the reach while they are drawn, and to the row of Magnification (which has their words) while they are not', () => {
    expect(names('magnification reach')[0]).toBe('dock.magnifyReach');
    expect(names('largest size')[0]).toBe('dock.magnifyScale');
    for (const typed of ['magnification reach', 'largest size', 'how far the icons grow']) expect(names(typed, preset())[0], typed).toBe('dock.magnify');
  });

  it('leads to the row of the folder for how often, in what order and how the pictures fit, while those rows are not drawn, and to them once they are', () => {
    for (const typed of ['slideshow interval', 'shuffle', 'stretch to fit the screen']) expect(names(typed)[0], typed).toBe('wallpaper.folder');
    expect(names('slideshow interval', folder())[0]).toBe('wallpaper.every');
    expect(names('shuffle', folder())[0]).toBe('wallpaper.shuffle');
    expect(names('stretch to fit the screen', folder())[0]).toBe('wallpaper.fit');
  });

  it('leads to the cards of the designs for another picture and an earlier one while WowOS does not draw the wallpaper, and to the buttons while it does', () => {
    const drawn = full();
    drawn.settings.wallpaper.source = 'drawn';
    for (const typed of ['another picture', 'previous picture']) expect(names(typed)[0], typed).toBe('wallpaper.design');
    expect(names('another picture', drawn)[0]).toBe('wallpaper.another');
    expect(names('previous picture', drawn)[0]).toBe('wallpaper.previous');
  });
});
