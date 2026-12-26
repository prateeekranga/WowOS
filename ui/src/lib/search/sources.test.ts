import { describe, expect, it } from 'vitest';
import { isPage } from '../settings/pages';
import type { DockApp, DockItem } from '../types';
import { asWebAddress, search, searchParts, webSearchUrl, type SearchContext } from './sources';

const dock: DockItem[] = [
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
    windows: [
      { id: 7, title: 'Holiday plans', minimized: false, focused: true },
      { id: 8, title: 'Browser', minimized: false, focused: false },
    ],
  },
  { kind: 'separator', id: 'sep-1' },
];

const context: SearchContext = {
  apps: [
    { id: 'paint', name: 'Paint' },
    { id: 'notes', name: 'Notes' },
    { id: 'notepad', name: 'Notepad' },
    { id: 'browser', name: 'Browser' },
  ],
  dock,
  engine: 'bing',
  theme: 'dark',
  // Numbers are read the English way, so these tests do not depend on the machine's language.
  locale: 'en-US',
};

const titles =(query: string) => search(query, context).map((r) => `${r.kind}:${r.title}`);

describe('search', () => {
  it('finds nothing for nothing', () => {
    expect(search('', context)).toEqual([]);
    expect(search('   ', context)).toEqual([]);
  });

  it('puts the app that best matches first and the web last', () => {
    const found = titles('note');
    expect(found[0]).toBe('app:Notes');
    expect(found[1]).toBe('app:Notepad');
    expect(found.at(-1)).toBe('web:note');
  });

  it('lists each app once, even when it is also running', () => {
    expect(titles('browser').filter((t) => t === 'app:Browser')).toHaveLength(1);
  });

  it('finds windows by their titles, but not ones named like their app', () => {
    const found = search('holiday', context);
    expect(found[0]).toMatchObject({ kind: 'window', title: 'Holiday plans', detail: 'Browser', run: { do: 'window', id: 7 } });
    expect(titles('browser').some((t) => t.startsWith('window:'))).toBe(false);
  });

  it('answers a sum before anything else', () => {
    const found = search('12 * 12', context);
    expect(found[0]).toMatchObject({ kind: 'sum', title: '144', run: { do: 'copy', text: '144' } });
  });

  it('answers a unit conversion the same way, and copies the answer with its unit', () => {
    const found = search('12 km in miles', context);
    expect(found[0]).toMatchObject({ kind: 'sum', title: '7.456454 mi', detail: '12 km', glyph: 'equals', run: { do: 'copy', text: '7.456454 mi' } });
    expect(found.at(-1)).toMatchObject({ kind: 'web', title: '12 km in miles' });
    // The commas that group digits are for reading; what is copied can be pasted anywhere.
    expect(search('1.5 gb in mb', context)[0]).toMatchObject({ kind: 'sum', title: '1,500 MB', run: { do: 'copy', text: '1500 MB' } });
    expect(search('72 f in c', context)[0]).toMatchObject({ kind: 'sum', title: '22.22222 \u00b0C' });
    expect(search('90 km/h to mph', context)[0]).toMatchObject({ kind: 'sum', title: '55.92341 mph' });
  });

  it('keeps answering sums as before', () => {
    expect(search('2 + 2', context)[0]).toMatchObject({ key: 'sum', kind: 'sum', title: '4', detail: '2 + 2', run: { do: 'copy', text: '4' } });
    expect(search('1,250 + 750', context)[0]).toMatchObject({ kind: 'sum', title: '2,000', run: { do: 'copy', text: '2000' } });
    expect(search('15% of 80', context)[0]).toMatchObject({ kind: 'sum', title: '12' });
    expect(search('12 * 12', context).filter((r) => r.kind === 'sum')).toHaveLength(1);
  });

  it('does not mistake an ordinary search for a conversion', () => {
    for (const query of ['word in windows', '2 in 1 laptop', 'm in mumbai', '10 things to do', '5 km', '5 km in kg', 'notes in 5', 'note']) {
      expect(
        search(query, context).some((r) => r.kind === 'sum'),
        query,
      ).toBe(false);
    }
    // What is typed is still searched for, and the web is still offered last.
    expect(search('2 in 1 laptop', context).at(-1)).toMatchObject({ kind: 'web', title: '2 in 1 laptop' });
    expect(titles('note')[0]).toBe('app:Notes');
  });

  it('finds settings pages and actions by other words for them', () => {
    expect(titles('wallpaper')).toContain('setting:Background');
    expect(titles('reboot')).toContain('action:Restart…');
    expect(titles('light')).toContain('action:Switch to Light Mode');
  });

  it('finds what people type for a setting of Windows, and not only the web', () => {
    const asked: [string, string][] = [
      ['device manager', 'action:Device Manager'],
      ['add or remove programs', 'setting:Installed Apps'],
      ['programs and features', 'setting:Installed Apps'],
      ['disk management', 'action:Disk Management'],
      ['environment variables', 'action:Advanced System Settings'],
      ['network connections', 'setting:Advanced Network Settings'],
      ['power options', 'setting:Power & Battery'],
      ['default browser', 'setting:Default Apps'],
      ['recovery', 'setting:Recovery'],
      ['reset this pc', 'setting:Recovery'],
      ['proxy', 'setting:Proxy'],
      ['game mode', 'setting:Game Mode'],
      ['refresh rate', 'setting:Advanced Display'],
      ['firewall', 'setting:Windows Security'],
      ['find my device', 'setting:Find My Device'],
      ['remote desktop', 'setting:Remote Desktop'],
      ['text size', 'setting:Text Size'],
      ['check for updates', 'setting:Windows Update'],
      ['sticky keys', 'setting:Keyboard'],
      ['bitlocker', 'setting:Device Encryption'],
    ];
    for (const [typed, first] of asked) expect(titles(typed)[0], typed).toBe(first);
  });

  it('sees past the words that only say that a setting is wanted', () => {
    expect(titles('sound settings')[0]).toBe('setting:Sound');
    expect(titles('open mouse settings')[0]).toBe('setting:Mouse');
    expect(titles('change resolution')[0]).toBe('setting:Display');
    expect(titles('add printer')[0]).toBe('setting:Printers & Scanners');
    // They are never all there is: "settings" alone does not bring up every page.
    expect(titles('settings')[0]).toBe('action:WowOS Settings');
    expect(titles('settings').filter((title) => title.startsWith('setting:')).length).toBeLessThanOrEqual(1);
    expect(titles('change')).toEqual(['web:change']);
  });

  it('opens the pages of its own Settings, ahead of the page of Windows that is about the same thing', () => {
    expect(titles('wallpaper').slice(0, 2)).toEqual(['setting:Wallpaper', 'setting:Background']);
    expect(search('wallpaper', context)[0]).toMatchObject({ key: 'own:wallpaper', run: { do: 'action', id: 'settings:wallpaper' } });
    expect(search('dock settings', context)[0]).toMatchObject({ title: 'Dock', run: { do: 'action', id: 'settings:dock' } });
    for (const words of ['menu bar settings', 'menu bar', 'bar settings']) {
      expect(search(words, context)[0], words).toMatchObject({ run: { do: 'action', id: 'settings:bar' } });
    }
    expect(search('wowos appearance', context)[0]).toMatchObject({ run: { do: 'action', id: 'settings:appearance' } });
    expect(search('liquid', context)[0]).toMatchObject({ run: { do: 'action', id: 'settings:appearance' } });
    // Every one of them is a page the Settings window has.
    for (const word of ['appearance', 'wallpaper', 'menu bar', 'dock', 'search', 'app grid', 'control hub', 'screen corners']) {
      const own = search(word, context, 20).filter((r) => r.key.startsWith('own:'));
      expect(own.length, word).toBeGreaterThan(0);
      for (const row of own) expect(row.run.do === 'action' && isPage(row.run.id.slice('settings:'.length)), row.key).toBe(true);
    }
  });

  it('puts an app before a page of the same name', () => {
    const withApp: SearchContext = { ...context, apps: [{ id: 'dock', name: 'Dock' }, { id: 'graphics', name: 'Graphics Studio' }] };
    expect(search('dock', withApp)[0]).toMatchObject({ kind: 'app' });
    expect(search('graph', withApp)[0]).toMatchObject({ kind: 'app' });
  });

  it('names every page of Windows once, by an address of its own', () => {
    const rows = 'abcdefghijklmnopqrstuvwxyz'.split('').flatMap((letter) => search(letter, { ...context, apps: [], dock: [] }, 200));
    const addresses = new Map(rows.flatMap((row) => (row.kind === 'setting' && row.run.do === 'uri' ? [[row.run.uri, row.title] as const] : [])));
    expect(addresses.size).toBeGreaterThan(70);
    for (const uri of addresses.keys()) expect(uri).toMatch(/^ms-settings:[a-z-]+$/);
    expect(new Set(addresses.values()).size).toBe(addresses.size);
  });

  it('takes the names of its pages and actions from the strings, so they read as they always did', () => {
    expect(titles('display')[0]).toBe('setting:Display');
    expect(titles('night light')[0]).toBe('setting:Night Light');
    expect(titles('windows update')[0]).toBe('setting:Windows Update');
    expect(titles('lock screen')).toEqual(expect.arrayContaining(['action:Lock Screen', 'setting:Lock Screen']));
    expect(titles('empty recycle')).toContain('action:Empty Recycle Bin…');
    expect(titles('wowos settings')[0]).toBe('action:WowOS Settings');
    expect(titles('app grid')).toContain('action:App Grid');
    expect(titles('launcher')).toContain('action:App Grid');
    // The theme action names the mode it would switch to.
    expect(search('dark mode', { ...context, theme: 'light' }).map((r) => r.title)).toContain('Switch to Dark Mode');
    expect(search('light mode', { ...context, theme: 'dark' }).map((r) => r.title)).toContain('Switch to Light Mode');
  });

  it('reads and writes numbers the way the person\u2019s language does', () => {
    const german: SearchContext = { ...context, locale: 'de-DE' };
    // Where the decimal mark is a comma, "3,14" is a number and not 314.
    expect(search('3,14*2', german)[0]).toMatchObject({ kind: 'sum', title: '6,28', run: { do: 'copy', text: '6,28' } });
    expect(search('1.250,5 + 1', german)[0]).toMatchObject({ kind: 'sum', title: '1.251,5', run: { do: 'copy', text: '1251,5' } });
    expect(search('2,5 km in miles', german)[0]).toMatchObject({ kind: 'sum', title: '1,553428 mi', run: { do: 'copy', text: '1,553428 mi' } });
    // Where it is a point, the same text is no sum and no conversion, rather than a wrong one.
    expect(search('3,14*2', context).some((r) => r.kind === 'sum')).toBe(false);
    expect(search('2,5 km in miles', context).some((r) => r.kind === 'sum')).toBe(false);
    expect(search('3.14*2', context)[0]).toMatchObject({ kind: 'sum', title: '6.28' });
  });

  it('reads a decimal that starts with 0 in a comma language as a decimal', () => {
    const german: SearchContext = { ...context, locale: 'de-DE' };
    // 0.125 was 125 here, so "0.125 * 8" answered 1.000 and copied 1000.
    expect(search('0.125*8', german)[0]).toMatchObject({ kind: 'sum', title: '1', run: { do: 'copy', text: '1' } });
    expect(search('0.250 kg in g', german)[0]).toMatchObject({ kind: 'sum', title: '250 g', detail: '0,25 kg', run: { do: 'copy', text: '250 g' } });
    // And "0,500" in English is no number, where it was 500.
    expect(search('0,500 kg in g', context).some((r) => r.kind === 'sum')).toBe(false);
  });

  it('keeps how a conversion was read in its detail, and tells it from a sum by its key', () => {
    const [conversion] = search('90 m to h', context);
    expect(conversion).toMatchObject({ key: 'conversion', kind: 'sum', title: '1.5 h', detail: '90 min' });
    expect(search('2 + 2', context)[0]).toMatchObject({ key: 'sum', kind: 'sum' });
    expect(search('8 oz in ml', context)[0]).toMatchObject({ detail: '8 US fl oz' });
  });

  it('offers to open something that looks like an address', () => {
    expect(search('example.com/path', context)[0]).toMatchObject({ kind: 'web', run: { do: 'uri', uri: 'https://example.com/path' } });
  });

  it('does not offer to open a file name as an address', () => {
    for (const name of ['build.sh', 'main.rs', 'script.py', 'app.js', 'index.ts', 'style.css', 'Program.cs', 'gem.rb', 'config.yml']) {
      const found = search(name, context);
      expect(found.some((r) => r.key === 'address'), name).toBe(false);
      // Only the web search is left, and it is still offered.
      expect(found[0], name).toMatchObject({ kind: 'web', key: 'web', title: name });
    }
  });

  it('puts an address written with a scheme or www. first, and a guessed one after what matches by name', () => {
    const windows = [
      { id: 9, title: 'example.com docs', minimized: false, focused: false },
      { id: 10, title: 'www.example.com notes', minimized: false, focused: false },
    ];
    const open: SearchContext = { ...context, dock: [{ ...(dock[0] as DockApp), windows }] };
    // Nothing to compete with: the guess comes first, as it always did.
    expect(search('example.com', context)[0]).toMatchObject({ key: 'address', run: { do: 'uri', uri: 'https://example.com' } });
    // Windows that already show it are better answers than a guess, and the guess is still there.
    expect(search('example.com', open).map((r) => r.key)).toEqual(['window:9', 'window:10', 'address', 'web']);
    // Said outright, it can only be an address, whatever else matches.
    expect(search('www.example.com', open).map((r) => r.key)).toEqual(['address', 'window:10', 'web']);
    expect(search('https://example.com', open)[0]).toMatchObject({ key: 'address', run: { do: 'uri', uri: 'https://example.com' } });
  });

  it('never returns more than it was asked for', () => {
    expect(search('s', context, 5)).toHaveLength(5);
    expect(search('s', context, 5).at(-1)?.kind).toBe('web');
  });
});

describe('asWebAddress', () => {
  it('accepts addresses and bare host names only', () => {
    expect(asWebAddress('https://example.com')).toBe('https://example.com');
    expect(asWebAddress('example.co.uk')).toBe('https://example.co.uk');
    expect(asWebAddress('notepad')).toBeNull();
    expect(asWebAddress('two words.com')).toBeNull();
    expect(asWebAddress('file.txt.')).toBeNull();
    expect(asWebAddress('3.14')).toBeNull();
    expect(asWebAddress('notes.txt')).toBeNull();
    expect(asWebAddress('javascript:alert(1)')).toBeNull();
  });

  it('takes the endings of data, certificates, packages and a few more sources for files', () => {
    for (const name of [
      'data.db', 'cache.sqlite', 'cert.pem', 'root.crt', 'site.cer', 'key.pfx', 'pkg.rpm', 'pkg.deb', 'pkg.whl', 'backup.xz',
      'index.htm', 'clip.mpg', 'app.vue', 'main.dart', 'build.zig', 'mod.wasm', 'mod.pyc', 'a.diff', 'a.patch', 'disk.vhd',
      'disk.vhdx', 'disk.vmdk', 'readme.rst', 'notes.ipynb', 'page.mdx',
    ]) {
      expect(asWebAddress(name), name).toBeNull();
    }
    // Written with www. or a scheme, any of them is a site.
    expect(asWebAddress('www.backup.xz')).toBe('https://www.backup.xz');
    expect(asWebAddress('https://data.db')).toBe('https://data.db');
  });

  it('leaves .so, .cc and .pl alone: real sites, and the author\u2019s stated trade-off', () => {
    expect(asWebAddress('notion.so')).toBe('https://notion.so');
    expect(asWebAddress('wp.pl')).toBe('https://wp.pl');
    expect(asWebAddress('main.cc')).toBe('https://main.cc');
  });

  it('takes source and settings files for files, even where the ending is also a country', () => {
    for (const name of ['build.sh', 'main.rs', 'lib.rs', 'script.py', 'app.js', 'index.ts', 'App.tsx', 'style.css', 'Program.cs', 'gem.rb', 'main.go', 'config.yml', 'data.csv', 'clip.mov']) {
      expect(asWebAddress(name), name).toBeNull();
    }
  });

  it('still takes a real site, and anything written with a scheme or www.', () => {
    expect(asWebAddress('docs.python.org')).toBe('https://docs.python.org');
    expect(asWebAddress('github.io')).toBe('https://github.io');
    expect(asWebAddress('wp.pl')).toBe('https://wp.pl');
    expect(asWebAddress('example.dev/guide')).toBe('https://example.dev/guide');
    expect(asWebAddress('https://docs.rs')).toBe('https://docs.rs');
    expect(asWebAddress('www.docs.rs')).toBe('https://www.docs.rs');
  });
});

describe('webSearchUrl', () => {
  it('escapes what was typed', () => {
    expect(webSearchUrl('duckduckgo', 'a b&c')).toBe('https://duckduckgo.com/?q=a%20b%26c');
  });
});

// The bar and the dock never take the keyboard, so everything they offer is also a row of Search.
describe('the door to what the bar and the dock offer', () => {
  const app = (id: string, name: string, over: Partial<DockApp> = {}): DockApp => ({
    kind: 'app',
    id,
    name,
    icon: id,
    pinned: false,
    running: false,
    attention: false,
    launching: false,
    elevated: false,
    windows: [],
    ...over,
  });
  const door: SearchContext = {
    ...context,
    // Names the stand-in core would not give an installed app, so that only the dock's rows can answer.
    apps: [],
    dock: [
      { kind: 'files', id: 'files', name: 'Files', icon: 'files' },
      { kind: 'grid', id: 'grid', name: 'Everything', icon: 'grid' },
      { kind: 'folder', id: 'folder:1', name: 'Blueprints', icon: 'folder:1' },
      { kind: 'downloads', id: 'downloads', name: 'Downloads', icon: 'downloads' },
      { kind: 'bin', id: 'bin', name: 'Recycle Bin', icon: 'bin', full: false },
      { kind: 'separator', id: 'sep-1' },
      app('mail', 'Mail', { pinned: true, running: true }),
      app('chat', 'Chat', { pinned: true }),
      app('vault', 'Vault', { running: true, elevated: true }),
      app('paint', 'Paint', { running: true }),
    ],
    status: { volume: { level: 0.5, muted: false }, media: null, wifi: 'on', bluetooth: 'off', awake: false },
  };
  const rows = (query: string, context: SearchContext = door) => search(query, context, 20);
  const find = (query: string, title: string, context: SearchContext = door) => rows(query, context).find((r) => r.title === title);

  it('opens the Control Hub and Today from the keyboard, by their names and by what they hold', () => {
    expect(rows('control hub')[0]).toMatchObject({ kind: 'action', title: 'Control Hub', run: { do: 'action', id: 'open-hub' } });
    expect(rows('brightness').map((r) => r.title)).toContain('Control Hub');
    expect(rows('today')[0]).toMatchObject({ kind: 'action', title: 'Today', run: { do: 'action', id: 'open-today' } });
    expect(rows('calendar')[0]).toMatchObject({ title: 'Today' });
  });

  it('offers About, the shortcuts and Quit, and never Quit for a few letters', () => {
    expect(rows('about')[0]).toMatchObject({ title: 'About WowOS', run: { do: 'action', id: 'about' } });
    expect(rows('keyboard shortcuts')[0]).toMatchObject({ title: 'WowOS Keyboard Shortcuts', run: { do: 'action', id: 'shortcuts' } });
    expect(find('quit', 'Quit WowOS')).toMatchObject({ run: { do: 'action', id: 'quit' } });
    expect(find('exit', 'Quit WowOS')).toBeDefined();
    // "q", "qu" and "qui" are the start of many things: Enter must never end the shell on one of them.
    for (const typed of ['q', 'qu', 'qui']) expect(find(typed, 'Quit WowOS'), typed).toBeUndefined();
  });

  it('offers the way to the Windows taskbar and away from it as the logo menu does, and none where that leads to Settings, whose row is found by itself', () => {
    const way = (typed: string, taskbar?: SearchContext['taskbar']) => search(typed, { ...door, taskbar }).filter((r) => /askbar$/.test(r.title) && r.kind === 'action');
    for (const typed of ['taskbar', 'show windows taskbar', 'tray', 'clock icons']) expect(way(typed, 'show-taskbar'), typed).toMatchObject([{ title: 'Show Windows Taskbar', run: { do: 'action', id: 'show-taskbar' } }]);
    expect(way('hide windows taskbar', 'hide-taskbar')).toMatchObject([{ title: 'Hide Windows Taskbar', run: { do: 'action', id: 'hide-taskbar' } }]);
    for (const none of [undefined, null, 'settings:general.inPlace', 'settings:general.hideTaskbar'] as const) expect(way('taskbar', none), String(none)).toEqual([]);
  });

  it('has a symbol of its own for the desktop, the App Grid, all windows and the Control Hub', () => {
    for (const [typed, title, glyph] of [['show desktop', 'Show Desktop', 'desktop'], ['app grid', 'App Grid', 'grid'], ['all windows', 'All Windows', 'windows'], ['control hub', 'Control Hub', 'hub']] as const) {
      expect(find(typed, title), typed).toMatchObject({ kind: 'action', glyph });
    }
  });

  it('says Mute or Unmute for what the sound is doing, and has neither without a status', () => {
    expect(find('mute', 'Mute')).toMatchObject({ kind: 'action', glyph: 'offline', run: { do: 'status', command: 'toggle-mute' } });
    expect(find('mute', 'Unmute')).toBeUndefined();
    const muted: SearchContext = { ...door, status: { ...door.status!, volume: { level: 0.5, muted: true } } };
    expect(find('mute', 'Unmute', muted)).toMatchObject({ run: { do: 'status', command: 'toggle-mute' } });
    expect(find('mute', 'Mute', muted)).toBeUndefined();
    expect(rows('mute', { ...door, status: undefined }).some((r) => r.run.do === 'status')).toBe(false);
  });

  it('has the media rows only while something plays or waits, and names Play or Pause for what it would do', () => {
    expect(rows('next track').some((r) => r.run.do === 'status')).toBe(false);
    const media = { title: 'Song', artist: 'Band', app: 'Player', canPrevious: true, canNext: true };
    const playing: SearchContext = { ...door, status: { ...door.status!, media: { ...media, playing: true } } };
    expect(find('pause', 'Pause', playing)).toMatchObject({ run: { do: 'status', command: 'media-toggle' } });
    expect(find('play', 'Play', playing)).toBeUndefined();
    expect(find('next', 'Next Track', playing)).toMatchObject({ run: { do: 'status', command: 'media-next' } });
    expect(find('previous', 'Previous Track', playing)).toMatchObject({ run: { do: 'status', command: 'media-previous' } });
    const paused: SearchContext = { ...door, status: { ...door.status!, media: { ...media, playing: false } } };
    expect(find('play', 'Play', paused)).toMatchObject({ run: { do: 'status', command: 'media-toggle' } });
    // Found by what it is for, as well as by its name.
    expect(find('song', 'Play', paused)).toBeDefined();
    expect(find('song', 'Pause', paused)).toBeUndefined();
  });

  it('turns a radio to what it is not, below the page of Windows\u2019 Settings that has the same name', () => {
    expect(rows('turn wi-fi off')[0]).toMatchObject({ kind: 'action', title: 'Turn Wi-Fi Off', glyph: 'wifi', run: { do: 'radio', radio: 'wifi', on: false } });
    expect(rows('wifi off')[0]).toMatchObject({ title: 'Turn Wi-Fi Off' });
    expect(rows('turn off wifi')[0]).toMatchObject({ title: 'Turn Wi-Fi Off' });
    expect(rows('turn on bluetooth')[0]).toMatchObject({ title: 'Turn Bluetooth On', glyph: 'wireless', run: { do: 'radio', radio: 'bluetooth', on: true } });
    expect(find('turn wi-fi', 'Turn Wi-Fi On')).toBeUndefined();
    // The name of the thing and Enter must not cut the connection.
    for (const typed of ['wifi', 'wi-fi', 'wi fi', 'blue', 'bluetooth', 'wireless']) {
      expect(rows(typed)[0]!.run.do, typed).not.toBe('radio');
      expect(rows(typed).some((r) => r.run.do === 'radio'), typed).toBe(true);
    }
    for (const typed of ['w', 'wi', 'tur', 'blu']) expect(rows(typed).some((r) => r.run.do === 'radio'), typed).toBe(false);
  });

  it('offers no switch for a radio that is not there or is held off by the computer', () => {
    const without: SearchContext = { ...door, status: { ...door.status!, wifi: null, bluetooth: 'blocked' } };
    for (const typed of ['turn wi-fi off', 'turn wi-fi on', 'turn bluetooth on', 'turn bluetooth off']) {
      expect(rows(typed, without).some((r) => r.run.do === 'radio'), typed).toBe(false);
    }
  });

  it('keeps the computer awake, and stops', () => {
    expect(rows('keep awake')[0]).toMatchObject({ kind: 'action', title: 'Keep Awake', glyph: 'cup', run: { do: 'awake', on: true } });
    expect(find('awake', 'Keep Awake')).toBeDefined();
    const on: SearchContext = { ...door, status: { ...door.status!, awake: true } };
    expect(find('awake', 'Keep Awake', on)).toBeUndefined();
    expect(rows('keep awake', on)[0]).toMatchObject({ title: 'Stop Keeping Awake', run: { do: 'awake', on: false } });
    expect(find('ke', 'Keep Awake')).toBeUndefined();
  });

  it('opens the dock\u2019s places, and not the grid, which has its own action', () => {
    expect(rows('downloads')[0]).toMatchObject({ kind: 'action', title: 'Downloads', icon: 'downloads', run: { do: 'item', id: 'downloads' } });
    expect(rows('blueprints')[0]).toMatchObject({ kind: 'action', title: 'Blueprints', icon: 'folder:1', run: { do: 'item', id: 'folder:1' } });
    expect(rows('recycle')[0]).toMatchObject({ title: 'Recycle Bin', run: { do: 'item', id: 'bin' } });
    expect(rows('files')[0]).toMatchObject({ title: 'Files', run: { do: 'item', id: 'files' } });
    expect(rows('everything').some((r) => r.run.do === 'item')).toBe(false);
    expect(rows('sep').some((r) => r.key === 'item:sep-1')).toBe(false);
  });

  it('quits and hides a running app, and keeps or removes it from the dock, as its dock menu does', () => {
    expect(rows('quit mail')[0]).toMatchObject({ kind: 'action', title: 'Quit Mail', icon: 'mail', run: { do: 'app-command', command: 'quit', id: 'mail' } });
    expect(rows('hide mail')[0]).toMatchObject({ title: 'Hide Mail', run: { do: 'app-command', command: 'hide', id: 'mail' } });
    expect(rows('remove mail')[0]).toMatchObject({ title: 'Remove Mail from Dock', run: { do: 'app-command', command: 'unpin', id: 'mail' } });
    expect(rows('keep paint')[0]).toMatchObject({ title: 'Keep Paint in Dock', run: { do: 'app-command', command: 'pin', id: 'paint' } });
  });

  it('leaves out what the dock menu would not offer', () => {
    // Not running: nothing to quit or hide. It can still be taken off the dock.
    expect(find('quit chat', 'Quit Chat')).toBeUndefined();
    expect(find('hide chat', 'Hide Chat')).toBeUndefined();
    expect(find('remove chat', 'Remove Chat from Dock')).toBeDefined();
    // Elevated: it cannot be controlled from here.
    expect(find('quit vault', 'Quit Vault')).toBeUndefined();
    expect(find('hide vault', 'Hide Vault')).toBeUndefined();
    expect(find('keep vault', 'Keep Vault in Dock')).toBeDefined();
    // The file manager, which has the first place while it has a window: it is always in the dock.
    const open: SearchContext = { ...door, dock: [app('explorer', 'Files', { pinned: true, running: true }), ...door.dock.slice(1)] };
    expect(find('quit files', 'Quit Files', open)).toBeDefined();
    for (const typed of ['remove files', 'keep files', 'files']) {
      expect(rows(typed, open).some((r) => r.run.do === 'app-command' && ['pin', 'unpin'].includes(r.run.command)), typed).toBe(false);
    }
  });

  it('puts an app above what can be done to it, and waits for three letters before offering any command', () => {
    const found = rows('mail');
    expect(found[0]).toMatchObject({ kind: 'app', title: 'Mail' });
    expect(found.findIndex((r) => r.title === 'Quit Mail')).toBeGreaterThan(0);
    // "q" and "h" or "k" and one more are the start of too many words for a command to be first.
    for (const typed of ['q', 'h', 'k', 'qu', 'ke']) expect(rows(typed).some((r) => r.run.do === 'app-command'), typed).toBe(false);
    expect(rows('qui').some((r) => r.run.do === 'app-command')).toBe(true);
  });

  it('gives every row of one list its own key', () => {
    for (const typed of ['quit', 'mail', 'keep', 'hide', 'remove']) {
      const keys = rows(typed).map((r) => r.key);
      expect(new Set(keys).size, typed).toBe(keys.length);
    }
  });
});

describe('search with files', () => {
  const files = [
    { row: 0, name: 'Notes.txt', place: '~\\Documents', path: 'C:\\Users\\someone\\Documents\\Notes.txt', folder: false, modified: 1_700_000_000, ext: 'txt', runs: false, icon: 'ext:txt' },
    { row: 1, name: 'Reports', place: '~\\Documents', path: 'C:\\Users\\someone\\Documents\\Reports', folder: true, modified: null, ext: '', runs: false, icon: 'folder' },
  ];
  const withFiles = (query: string, extra: Partial<SearchContext> = {}) => search(query, { ...context, files, fileSet: 4, ...extra });

  it('puts the files after what matched by name and before the guessed address and the web row', () => {
    const found = withFiles('notes.txt');
    // Order: fixed rows (a sum, an address typed with a scheme), ranked rows, files, a guessed address, the web row.
    const kinds = found.map((r) => r.kind);
    expect(kinds.slice(-3)).toEqual(['file', 'file', 'web']);
    const guessed = withFiles('example.com').map((r) => `${r.kind}:${r.key}`);
    expect(guessed.slice(-4)).toEqual(['file:file:4:0', 'file:file:4:1', 'web:address', 'web:web']);
    const typedAddress = withFiles('https://example.com').map((r) => r.key);
    expect(typedAddress[0]).toBe('address');
    expect(typedAddress.slice(-3)).toEqual(['file:4:0', 'file:4:1', 'web']);
  });

  it('keeps the apps ahead of them, and lets the list be as long as the limit and the files together', () => {
    const found = search('o', { ...context, apps: Array.from({ length: 12 }, (_, i) => ({ id: `o${i}`, name: `Oo ${i}` })), files, fileSet: 4 }, 8);
    expect(found.map((r) => r.kind)).toEqual([...Array<string>(7).fill('app'), 'file', 'file', 'web']);
  });

  it('names the set and the row in what Enter runs, and gives each file its own key', () => {
    const found = withFiles('notes').filter((r) => r.kind === 'file');
    expect(found.map((r) => r.run)).toEqual([
      { do: 'file', set: 4, row: 0 },
      { do: 'file', set: 4, row: 1 },
    ]);
    expect(found.map((r) => r.key)).toEqual(['file:4:0', 'file:4:1']);
    const keys = withFiles('notes').map((r) => r.key);
    expect(new Set(keys).size).toBe(keys.length);
  });

  it('shows no files for no text, and no more than five', () => {
    expect(withFiles('')).toEqual([]);
    const many = Array.from({ length: 9 }, (_, i) => ({ ...files[0]!, row: i, name: `File ${i}.txt` }));
    expect(search('zzzz', { ...context, files: many, fileSet: 1 }).filter((r) => r.kind === 'file')).toHaveLength(5);
  });

  it('is the old list when there are no files', () => {
    expect(search('note', { ...context, files: [] }).map((r) => r.key)).toEqual(search('note', context).map((r) => r.key));
  });

  it('keeps the pieces apart for the page: what comes before the files, the files, and the web row and a guessed address', () => {
    const { head, files: rows, tail } = searchParts('example.com', { ...context, files, fileSet: 4 });
    expect(head).toEqual([]);
    expect(rows.map((r) => r.key)).toEqual(['file:4:0', 'file:4:1']);
    expect(tail.map((r) => r.key)).toEqual(['address', 'web']);
    expect(searchParts('', context)).toEqual({ head: [], files: [], tail: [] });
  });
});

describe('the kinds of result that can be switched off', () => {
  const app = (id: string, name: string, over: Partial<DockApp> = {}): DockApp => ({
    kind: 'app',
    id,
    name,
    icon: id,
    pinned: false,
    running: false,
    attention: false,
    launching: false,
    elevated: false,
    windows: [],
    ...over,
  });
  const room: SearchContext = {
    ...context,
    dock: [
      { kind: 'files', id: 'files', name: 'Files', icon: 'files' },
      { kind: 'downloads', id: 'downloads', name: 'Downloads', icon: 'downloads' },
      { kind: 'bin', id: 'bin', name: 'Recycle Bin', icon: 'bin', full: false },
      app('browser', 'Browser', { pinned: true, running: true, windows: [{ id: 7, title: 'Holiday plans', minimized: false, focused: true }] }),
    ],
    status: { volume: { level: 0.5, muted: false }, media: null, wifi: 'on', bluetooth: 'off', awake: false },
  };
  const keys = (query: string, over: Partial<SearchContext> = {}) => search(query, { ...room, ...over }, 40).map((r) => r.key);

  it('has every kind when nothing is said, and when all are on', () => {
    for (const query of ['holiday', 'display', 'lock', '12 * 12', 'note', 'control hub']) {
      expect(keys(query, { kinds: { windows: true, pages: true, actions: true, answers: true, web: true } }), query).toEqual(keys(query));
    }
  });

  it('leaves out open windows, and only them', () => {
    expect(keys('holiday')).toContain('window:7');
    expect(keys('holiday', { kinds: { windows: false } })).toEqual(keys('holiday').filter((key) => key !== 'window:7'));
    expect(keys('browser', { kinds: { windows: false } })).toEqual(keys('browser'));
  });

  it('leaves out the pages of Windows Settings, and keeps the pages of WowOS\u2019s own', () => {
    expect(keys('display')).toContain('setting:ms-settings:display');
    const found = keys('display', { kinds: { pages: false } });
    expect(found.some((key) => key.startsWith('setting:'))).toBe(false);
    expect(found).toEqual(keys('display').filter((key) => !key.startsWith('setting:')));
    expect(keys('dock', { kinds: { pages: false } })).toContain('own:dock');
  });

  it('leaves out the actions, but not the rows that open a part of WowOS, nor the dock\u2019s places, nor an app', () => {
    const off = { kinds: { actions: false } };
    const ofWowOS = ['action:open-settings', 'action:open-grid', 'action:open-overview', 'action:open-hub', 'action:open-today', 'action:about', 'action:shortcuts'];
    for (const query of ['lock', 'shut down', 'sleep', 'task manager', 'device manager', 'empty bin', 'mute', 'wi-fi', 'dark', 'desktop', 'quit', 'keep awake']) {
      // "lock" is also a word of the Today row ("clock"), which opens a part of WowOS and stays.
      expect(keys(query, off).filter((key) => key.startsWith('action:') && !ofWowOS.includes(key)), query).toEqual([]);
    }
    expect(keys('lock')).toContain('action:lock');
    expect(keys('lock', off)).not.toContain('action:lock');
    // The keyboard has no other way to these.
    for (const [query, key] of [
      ['control hub', 'action:open-hub'],
      ['today', 'action:open-today'],
      ['app grid', 'action:open-grid'],
      ['all windows', 'action:open-overview'],
      ['wowos settings', 'action:open-settings'],
      ['about', 'action:about'],
      ['shortcuts', 'action:shortcuts'],
      ['downloads', 'item:downloads'],
      ['recycle', 'item:bin'],
      ['browser', 'app:browser'],
    ] as const) {
      expect(keys(query, off), query).toContain(key);
    }
  });

  it('leaves out what the dock\u2019s menu would do to an app with the actions', () => {
    expect(keys('quit browser')).toContain('app-quit:browser');
    expect(keys('quit browser', { kinds: { actions: false } })).not.toContain('app-quit:browser');
    expect(keys('hide browser', { kinds: { actions: false } }).some((key) => key.startsWith('app-'))).toBe(false);
  });

  it('leaves out sums and conversions, and answers nothing else for them', () => {
    expect(keys('12 * 12')).toContain('sum');
    expect(keys('12 km in miles')).toContain('conversion');
    expect(keys('12 * 12', { kinds: { answers: false } })).not.toContain('sum');
    expect(keys('12 km in miles', { kinds: { answers: false } })).not.toContain('conversion');
    expect(keys('note', { kinds: { answers: false } })).toEqual(keys('note'));
  });

  it('leaves out the web row and the guessed address, and keeps an address that was written as one', () => {
    expect(keys('note')).toContain('web');
    expect(keys('note', { kinds: { web: false } })).toEqual(keys('note').filter((key) => key !== 'web'));
    expect(keys('example.com')).toEqual(['address', 'web']);
    expect(keys('example.com', { kinds: { web: false } })).toEqual([]);
    // Typed with a scheme or www., it can only be an address, and opening it is no search.
    expect(keys('https://example.com', { kinds: { web: false } })).toEqual(['address']);
    expect(keys('www.example.com', { kinds: { web: false } })).toEqual(['address']);
  });

  it('keeps the room of the list when the web row is gone: its place goes to a match', () => {
    const many: SearchContext = { ...room, apps: Array.from({ length: 12 }, (_, i) => ({ id: `o${i}`, name: `Oo ${i}` })) };
    expect(search('o', many, 8).filter((r) => r.kind === 'app')).toHaveLength(7);
    expect(search('o', { ...many, kinds: { web: false } }, 8).filter((r) => r.kind === 'app')).toHaveLength(8);
  });

  it('shows nothing at all for text that nothing answers, when the web row is off', () => {
    expect(search('zzzz qqqq', { ...room, kinds: { web: false } })).toEqual([]);
  });
});

describe('what is opened often', () => {
  const used = [
    { what: 'app:notepad', weight: 6 },
    { what: 'app:paint', weight: 2 },
    { what: 'setting:ms-settings:display', weight: 3 },
    { what: 'action:toggle-theme', weight: 1 },
  ];
  const keys = (query: string, over: Partial<SearchContext> = {}, limit = 8) => search(query, { ...context, used, ...over }, limit).map((r) => r.key);

  it('puts what is opened a lot ahead of a name that matches about as well, and leaves the rest as it was', () => {
    // "Notes" is the shorter name and so the better match by itself.
    expect(keys('note', { used: [] }).slice(0, 2)).toEqual(['app:notes', 'app:notepad']);
    expect(keys('note').slice(0, 2)).toEqual(['app:notepad', 'app:notes']);
    expect(keys('pa', { used: [] })).toEqual(keys('pa', { used: undefined }));
  });

  it('never lets an app that only has the text inside it pass one whose name begins with it', () => {
    const apps = [
      { id: 'paint', name: 'Paint' },
      { id: 'repaint', name: 'Repaint Studio' },
      { id: 'super', name: 'Super Paint Pro' },
    ];
    const heavy = [{ what: 'app:repaint', weight: 1e9 }, { what: 'app:super', weight: 1e9 }];
    const found = keys('pai', { apps, used: heavy });
    expect(found.indexOf('app:paint')).toBeLessThan(found.indexOf('app:super'));
    expect(found.indexOf('app:paint')).toBeLessThan(found.indexOf('app:repaint'));
    // Among names that do not begin with it and match about equally well, habit is allowed to decide.
    const inside = [
      { id: 'unpaint', name: 'Unpaint' },
      { id: 'repaint', name: 'Repaint Studio' },
    ];
    const apps2 = (over: Partial<SearchContext>) => keys('pai', { apps: inside, ...over }).filter((key) => key.startsWith('app:'));
    expect(apps2({ used: [] })).toEqual(['app:unpaint', 'app:repaint']);
    expect(apps2({ used: [{ what: 'app:repaint', weight: 5 }] })).toEqual(['app:repaint', 'app:unpaint']);
  });

  it('gives no points to what may not be learned, however often the core says it was used', () => {
    const power = [{ what: 'action:shut-down', weight: 1e9 }, { what: 'action:restart', weight: 1e9 }, { what: 'file:1:0', weight: 1e9 }];
    expect(keys('s', { used: power })).toEqual(keys('s', { used: [] }));
    expect(keys('re', { used: power })).toEqual(keys('re', { used: [] }));
  });

  it('shows nothing before anything is typed unless it was asked for, and then what was opened most', () => {
    expect(search('', { ...context, used })).toEqual([]);
    expect(search('', { ...context, used, often: false })).toEqual([]);
    const rows = search('', { ...context, used, often: true });
    expect(rows.map((r) => r.key)).toEqual(['app:notepad', 'setting:ms-settings:display', 'app:paint', 'action:toggle-theme']);
    expect(rows[0]).toMatchObject({ kind: 'app', title: 'Notepad', icon: 'notepad', run: { do: 'app', id: 'notepad' } });
    expect(rows[1]).toMatchObject({ kind: 'setting', title: 'Display', run: { do: 'uri', uri: 'ms-settings:display' } });
    expect(rows[3]).toMatchObject({ kind: 'action', run: { do: 'action', id: 'toggle-theme' } });
    expect(searchParts('  ', { ...context, used, often: true }).head).toHaveLength(4);
    expect(searchParts('', { ...context, used, often: true })).toMatchObject({ files: [], tail: [] });
  });

  it('shows nothing when nothing has been learned, and no more than six rows', () => {
    expect(search('', { ...context, used: [], often: true })).toEqual([]);
    expect(search('', { ...context, used: undefined, often: true })).toEqual([]);
    const apps = Array.from({ length: 9 }, (_, i) => ({ id: `a${i}`, name: `App ${i}` }));
    const many = apps.map((one, i) => ({ what: `app:${one.id}`, weight: 20 - i }));
    const rows = search('', { ...context, apps, used: many, often: true });
    expect(rows.map((r) => r.key)).toEqual(['app:a0', 'app:a1', 'app:a2', 'app:a3', 'app:a4', 'app:a5']);
  });

  it('leaves out an app that is gone, and a kind that was switched off', () => {
    const asked = [{ what: 'app:removed', weight: 9 }, ...used];
    expect(search('', { ...context, used: asked, often: true }).map((r) => r.key)).not.toContain('app:removed');
    expect(search('', { ...context, used, often: true, kinds: { pages: false } }).map((r) => r.key)).not.toContain('setting:ms-settings:display');
    expect(search('', { ...context, used, often: true, kinds: { actions: false } }).map((r) => r.key)).not.toContain('action:toggle-theme');
    // An action that opens a part of WowOS stays, as it does in a search.
    const hub = [{ what: 'action:open-hub', weight: 4 }];
    expect(search('', { ...context, used: hub, often: true, kinds: { actions: false } }).map((r) => r.key)).toEqual(['action:open-hub']);
  });

  it('finds an app that the dock shows and Windows does not list, and a place of the dock', () => {
    const asked = [{ what: 'app:vault', weight: 3 }, { what: 'item:downloads', weight: 2 }];
    const withDock: DockItem[] = [
      { kind: 'downloads', id: 'downloads', name: 'Downloads', icon: 'downloads' },
      { ...(dock[0] as DockApp), id: 'vault', name: 'Vault', icon: 'vault' },
    ];
    const rows = search('', { ...context, dock: withDock, used: asked, often: true });
    expect(rows.map((r) => `${r.title}:${r.key}`)).toEqual(['Vault:app:vault', 'Downloads:item:downloads']);
  });
});

describe('Another Wallpaper', () => {
  it('is offered while WowOS draws the wallpaper, and not otherwise', () => {
    const keys = (drawn: boolean | undefined) => search('wallpaper', { ...context, drawn }).map((r) => r.key);
    expect(keys(true)).toContain('action:next-wallpaper');
    expect(keys(false)).not.toContain('action:next-wallpaper');
    expect(keys(undefined)).not.toContain('action:next-wallpaper');
    expect(search('another', { ...context, drawn: true })[0]).toMatchObject({ kind: 'action', title: 'Another Wallpaper', run: { do: 'action', id: 'next-wallpaper' } });
  });

  it('can be learned, and is one of the actions that goes with the others when they are switched off', () => {
    const rows = search('', { ...context, drawn: true, used: [{ what: 'action:next-wallpaper', weight: 2 }], often: true });
    expect(rows.map((r) => r.key)).toEqual(['action:next-wallpaper']);
    expect(search('another wallpaper', { ...context, drawn: true, kinds: { actions: false } }).map((r) => r.key)).not.toContain('action:next-wallpaper');
  });
});

describe('a word that nothing knows', () => {
  it('does not empty the list when the others fit well: "notes zzz" is "notes"', () => {
    const found = search('notes zzz', context).map((r) => r.key);
    expect(found[0]).toBe('app:notes');
    expect(found.at(-1)).toBe('web');
    expect(search('zzz notes', context).map((r) => r.key)).toEqual(found.map((key) => key));
  });

  it('is not let go of when two words are unknown, when all are known, or when what is left fits badly', () => {
    expect(search('notes zzz qqq', context).map((r) => r.key)).toEqual(['web']);
    expect(search('zzz qqq', context).map((r) => r.key)).toEqual(['web']);
    // "pnt" is only letters in order: no word start, no text inside it.
    expect(search('pnt zzz', context).map((r) => r.key)).toEqual(['web']);
  });

  it('takes the rows after the ones that answer by themselves, and not when a sum or a conversion already answers', () => {
    expect(search('notes zzz', context).slice(0, -1).every((r) => r.kind === 'app' || r.kind === 'setting' || r.kind === 'action')).toBe(true);
    expect(search('2 + zzz', context).map((r) => r.kind)).toEqual(['web']);
  });
});

describe('the web row of an engine of one\u2019s own', () => {
  it('names the host of a good address, and says that Bing stands in where there is none', () => {
    const own = (address: string) => search('cats', { ...context, engine: 'own', address }).at(-1)!;
    expect(own('https://kagi.com/search?q=%s')).toMatchObject({ detail: 'kagi.com', run: { do: 'uri', uri: 'https://kagi.com/search?q=cats' } });
    expect(own('')).toMatchObject({ detail: 'Bing, no address set', run: { do: 'uri', uri: 'https://www.bing.com/search?q=cats' } });
    expect(own('http://nope.example/?q=%s').detail).toBe('Bing, no address set');
    expect(search('cats', { ...context, engine: 'google' }).at(-1)).toMatchObject({ detail: 'Google' });
  });
});

describe('a source that fails', () => {
  const { warn } = console;
  const quiet = () => {
    console.warn = () => {};
  };
  const restore = () => {
    console.warn = warn;
  };
  const rowsOf = (query: string, more: Partial<SearchContext> = {}) => searchParts(query, { ...context, ...more }, 8);
  const keysOf = (query: string, more: Partial<SearchContext> = {}) => {
    const { head, files, tail } = rowsOf(query, more);
    return [...head, ...files, ...tail].map((row) => row.key);
  };

  it('does not empty the list when the address of the person\u2019s own engine is one that no browser can open', () => {
    const baseline = keysOf('mail');
    expect(baseline.at(-1)).toBe('web');
    expect(baseline.length).toBeGreaterThan(1);
    for (const address of ['https://example.com:99999/?q=%s', 'https://example.123/?q=%s', 'https://1.2.3.4.5/?q=%s', 'https://999.999.999.999/%s', 'https://a.0xzz.0x1/?q=%s']) {
      expect(keysOf('mail', { engine: 'own', address }), address).toEqual(baseline);
    }
  });

  it('keeps every other row when one source throws, and says nothing to the person', () => {
    quiet();
    try {
      const baseline = keysOf('note', { files: [{ row: 0, name: 'note.txt', place: 'Documents', path: 'C:\\Documents\\note.txt', folder: false, modified: null, ext: 'txt', runs: false, icon: 'ext:txt' }], fileSet: 3 });
      expect(baseline).toContain('file:3:0');
      const broken = <K extends keyof SearchContext>(key: K, value: unknown) => ({ [key]: value }) as unknown as Partial<SearchContext>;
      // The web row: an engine that throws when it is read.
      const bad = new Proxy({}, { get: () => { throw new Error('no'); } });
      const withoutWeb = keysOf('note', { ...broken('engine', bad), files: [], fileSet: 0 });
      expect(withoutWeb).toEqual(baseline.filter((key) => key !== 'web' && !key.startsWith('file:')));
      // The files: a row that is not one.
      expect(keysOf('note', { files: [null as never], fileSet: 3 })).toEqual(baseline.filter((key) => !key.startsWith('file:')));
      // The apps, the dock and the settings of WowOS: each gives no rows and the rest stands.
      expect(keysOf('note', broken('apps', [null]))).toContain('web');
      expect(keysOf('note', broken('dock', [null]))).toContain('app:notes');
      expect(keysOf('note', broken('settings', [null]))).toContain('app:notes');
      // The answer to a sum: an unreadable language tag is a fault of that source and of no other.
      expect(keysOf('2 + 2', { locale: 'not a tag' })).toContain('web');
      expect(keysOf('note', { locale: 'not a tag' })).toEqual(baseline.filter((key) => !key.startsWith('file:')));
    } finally {
      restore();
    }
  });
});
