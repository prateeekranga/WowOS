import { isFixed } from '../dock/reorder';
import { t, type StringKey } from '../strings';
import type { TaskbarWay } from '../taskbar';
import type { Radio } from '../hub';
import type { GlyphName } from '../ui/Glyph.svelte';
import type { AppEntry, DockApp, DockItem, DockSpecial, FileRow, Scheme, SystemStatus, UsedEntry, WebEngine } from '../types';
import { calculate, copyNumber, formatNumber, numberStyle } from './calc';
import { engineName, ownFallsBack, webSearchUrl } from './engines';
import { fileResult, MAX_ROWS } from './files';
import { fromSource } from './guard';
import { LEAST_TEXT, MOST_SETTINGS, type OwnSetting } from './own';
import { fold, leaveUnknown, score } from './rank';
import { convertUnits } from './units';
import { heaviest, learnedPoints, MOST_OFTEN, weightsOf } from './used';

// Everything Search can find, and how the finds are ordered. No access to the core from here:
// this module only turns a query and a few lists into results, so it can be tested on its own.

/** What happens when a result is chosen. */
export type Run =
  | { do: 'app'; id: string }
  | { do: 'window'; id: number }
  | { do: 'uri'; uri: string }
  | { do: 'action'; id: string }
  /** One of the dock's own items (Files, Downloads, Recycle Bin): the command `open_item`. */
  | { do: 'item'; id: string }
  /** What the dock's menu offers an app, as a command of its own: quit it, hide it, keep it in the dock or not. */
  | { do: 'app-command'; command: 'quit' | 'hide' | 'pin' | 'unpin'; id: string }
  /** What the Control Hub's own buttons do, without opening it: the commands `toggle_mute` and `media_control`. */
  | { do: 'status'; command: 'toggle-mute' | 'media-toggle' | 'media-next' | 'media-previous' }
  /** Two more of the Control Hub's: the commands `set_radio` and `keep_awake`. */
  | { do: 'radio'; radio: Radio; on: boolean }
  | { do: 'awake'; on: boolean }
  | { do: 'copy'; text: string }
  /** A file or folder found by name: the command `open_file`. It names a row of the core's own list and never carries a path. */
  | { do: 'file'; set: number; row: number };

export type ResultKind = 'app' | 'window' | 'setting' | 'action' | 'sum' | 'web' | 'file';

/** What a file row shows besides its name. */
export interface FileInfo {
  /** The folder it is in, as the core wants it shown. */
  place: string;
  /** The full path, to show as a tooltip. */
  path: string;
  folder: boolean;
  /** Seconds since 1 January 1970 (UTC). */
  modified: number | null;
  /** Lower case, no dot. */
  ext: string;
  /** Enter shows it in its folder: it is never started from Search. */
  runs: boolean;
}

export interface Result {
  /** Unique within one list of results. */
  key: string;
  kind: ResultKind;
  title: string;
  /** A second, quieter line of text. */
  detail?: string;
  /** Key for `bridge.iconUrl`, when the result has a picture. */
  icon?: string;
  /** A symbol to draw when it has none. */
  glyph?: GlyphName;
  /** For a file or folder: where it is, when it changed, and what Enter does with it. */
  file?: FileInfo;
  run: Run;
}

export interface SearchContext {
  apps: AppEntry[];
  dock: DockItem[];
  engine: WebEngine;
  /** The person's own address for `own`, where `engine` is that: empty or one that `webAddressFits`. */
  address?: string;
  theme: Scheme;
  /**
   * The language tag numbers are read and written in, such as "de-DE". It decides whether "3,14"
   * is a number. The Search page gives the regional format Windows reports (`appearance.region`,
   * see lib/locale.ts), which is what the numeric keypad's decimal key follows. Left out, the
   * browser's own is used; tests give one so they never depend on the machine they run on.
   */
  locale?: string;
  /**
   * What the bar's status side shows, for the rows that do what the Control Hub's buttons do: whether
   * the sound is muted decides "Mute" or "Unmute", nothing playing means no media rows, and a radio
   * has a row that turns it to what it is not. Left out, there are none of those rows (tests that do
   * not care about them leave it out).
   */
  status?: Pick<SystemStatus, 'volume' | 'media' | 'wifi' | 'bluetooth' | 'awake'>;
  /**
   * Files and folders the core found for exactly this text, best first. They stand after the ranked rows and before
   * a guessed address and the web row, and they do not use up the room of the ranked rows. Left out, there are none.
   */
  files?: FileRow[];
  /** Names the list `files` is from, for `open_file`. */
  fileSet?: number;
  /** Which kinds of result are offered (`search.windows` and the rest). A kind that is left out is on. Apps, files and the places of the dock are not a choice. */
  kinds?: Partial<SearchKinds>;
  /** What Search is used to open, as the core told it when Search was shown: empty while learning is off. It decides among matches that are about equally good. */
  used?: UsedEntry[];
  /** Before anything is typed the rows are what is opened often (`search.start`), and not none. */
  often?: boolean;
  /** WowOS draws the wallpaper (`wallpaper.source` is `drawn`), so that Another Wallpaper is offered. */
  drawn?: boolean;
  /** What can be done about the Windows taskbar now (`lib/taskbar.ts`), as the logo menu offers it. Its row in Settings is found by its own words. */
  taskbar?: TaskbarWay | null;
  /** Settings of WowOS that answer the text, best first (`lib/search/own.ts`): they open a part of WowOS, so no switch takes them away. */
  settings?: readonly OwnSetting[];
}

/** The kinds of result that can be switched off in Settings, by the name of the setting. */
export interface SearchKinds {
  windows: boolean;
  pages: boolean;
  actions: boolean;
  answers: boolean;
  web: boolean;
}

/** `kinds` as it is read: what the context leaves out is on. */
const kindsOf = (kinds: SearchContext['kinds']): SearchKinds => ({ windows: true, pages: true, actions: true, answers: true, web: true, ...kinds });

/** A page of the Windows Settings app. */
interface Page {
  /** Strings: the name shown, and other words people look for the page by. */
  name: StringKey;
  also: StringKey;
  uri: string;
}

type PageId =
  | 'display' | 'nightLight' | 'sound' | 'notifications' | 'focus' | 'power' | 'storage' | 'multitasking'
  | 'clipboard' | 'about' | 'bluetooth' | 'printers' | 'mouse' | 'touchpad' | 'wifi' | 'network' | 'vpn'
  | 'hotspot' | 'airplane' | 'personalization' | 'background' | 'colors' | 'themes' | 'lockScreen'
  | 'taskbar' | 'fonts' | 'installedApps' | 'defaultApps' | 'startupApps' | 'account' | 'signIn'
  | 'dateTime' | 'languageRegion' | 'typing' | 'accessibility' | 'visualEffects' | 'privacy' | 'windowsUpdate'
  | 'advancedDisplay' | 'graphics' | 'volumeMixer' | 'disks' | 'nearbySharing' | 'recovery' | 'troubleshoot'
  | 'activation' | 'remoteDesktop' | 'optionalFeatures' | 'developers' | 'cameras' | 'mobileDevices' | 'pen'
  | 'autoPlay' | 'proxy' | 'advancedNetwork' | 'start' | 'lighting' | 'otherUsers' | 'emailAccounts' | 'workOrSchool'
  | 'backup' | 'gameMode' | 'gameBar' | 'textSize' | 'pointerLook' | 'contrast' | 'colorFilters' | 'captions'
  | 'keyboard' | 'security' | 'findMyDevice' | 'encryption' | 'location' | 'cameraAccess' | 'microphoneAccess'
  | 'updateHistory' | 'optionalUpdates' | 'insider';

/** The words come from en.ts as `search.page.<id>` and `search.page.<id>.also`; a missing key is a type error. */
const page = (id: PageId, address: string): Page => ({ name: `search.page.${id}`, also: `search.page.${id}.also`, uri: `ms-settings:${address}` });

/** Pages of the Windows Settings app, by the addresses Windows documents for them. */
const pages: Page[] = [
  page('display', 'display'),
  page('nightLight', 'nightlight'),
  page('sound', 'sound'),
  page('notifications', 'notifications'),
  page('focus', 'quiethours'),
  page('power', 'powersleep'),
  page('storage', 'storagesense'),
  page('multitasking', 'multitasking'),
  page('clipboard', 'clipboard'),
  page('about', 'about'),
  page('bluetooth', 'bluetooth'),
  page('printers', 'printers'),
  page('mouse', 'mousetouchpad'),
  page('touchpad', 'devices-touchpad'),
  page('wifi', 'network-wifi'),
  page('network', 'network-status'),
  page('vpn', 'network-vpn'),
  page('hotspot', 'network-mobilehotspot'),
  page('airplane', 'network-airplanemode'),
  page('personalization', 'personalization'),
  page('background', 'personalization-background'),
  page('colors', 'colors'),
  page('themes', 'themes'),
  page('lockScreen', 'lockscreen'),
  page('taskbar', 'taskbar'),
  page('fonts', 'fonts'),
  page('installedApps', 'appsfeatures'),
  page('defaultApps', 'defaultapps'),
  page('startupApps', 'startupapps'),
  page('account', 'yourinfo'),
  page('signIn', 'signinoptions'),
  page('dateTime', 'dateandtime'),
  page('languageRegion', 'regionlanguage'),
  page('typing', 'typing'),
  page('accessibility', 'easeofaccess'),
  page('visualEffects', 'easeofaccess-visualeffects'),
  page('privacy', 'privacy'),
  page('windowsUpdate', 'windowsupdate'),
  page('advancedDisplay', 'display-advanced'),
  page('graphics', 'display-advancedgraphics'),
  page('volumeMixer', 'apps-volume'),
  page('disks', 'disksandvolumes'),
  page('nearbySharing', 'crossdevice'),
  page('recovery', 'recovery'),
  page('troubleshoot', 'troubleshoot'),
  page('activation', 'activation'),
  page('remoteDesktop', 'remotedesktop'),
  page('optionalFeatures', 'optionalfeatures'),
  page('developers', 'developers'),
  page('cameras', 'camera'),
  page('mobileDevices', 'mobile-devices'),
  page('pen', 'pen'),
  page('autoPlay', 'autoplay'),
  page('proxy', 'network-proxy'),
  page('advancedNetwork', 'network-advancedsettings'),
  page('start', 'personalization-start'),
  page('lighting', 'personalization-lighting'),
  page('otherUsers', 'otherusers'),
  page('emailAccounts', 'emailandaccounts'),
  page('workOrSchool', 'workplace'),
  page('backup', 'backup'),
  page('gameMode', 'gaming-gamemode'),
  page('gameBar', 'gaming-gamebar'),
  page('textSize', 'easeofaccess-display'),
  page('pointerLook', 'easeofaccess-mousepointer'),
  page('contrast', 'easeofaccess-highcontrast'),
  page('colorFilters', 'easeofaccess-colorfilter'),
  page('captions', 'easeofaccess-closedcaptioning'),
  page('keyboard', 'easeofaccess-keyboard'),
  page('security', 'windowsdefender'),
  page('findMyDevice', 'findmydevice'),
  page('encryption', 'deviceencryption'),
  page('location', 'privacy-location'),
  page('cameraAccess', 'privacy-webcam'),
  page('microphoneAccess', 'privacy-microphone'),
  page('updateHistory', 'windowsupdate-history'),
  page('optionalUpdates', 'windowsupdate-optionalupdates'),
  page('insider', 'windowsinsider'),
];

/** The pages of WowOS's own Settings, by the word the core opens them with (`settings:dock`). General is what "WowOS Settings" opens, and About
 * and the shortcuts are actions of their own. */
const OWN_PAGES = ['appearance', 'wallpaper', 'bar', 'dock', 'search', 'grid', 'hub', 'corners'] as const;

interface Action {
  id: string;
  /** Strings, as for a page. Most are the menu's own words. */
  name: StringKey;
  also: StringKey;
  glyph: GlyphName;
  /** What Enter does; by default, the core's own action of the same `id`. */
  run?: Run;
  /**
   * How many characters must be typed before the action is offered at all. For one that cannot be
   * taken back and has no question of its own: "q" is not "quit", and a short start of a word must
   * never put such a row where Enter finds it.
   */
  minimum?: number;
  /** Points taken off, for one that must stand below what has nearly the same name. */
  below?: number;
  /**
   * It opens a part of WowOS, and the keyboard has no other way there (CONTRIBUTING.md): it stays when the person has switched actions off, which
   * takes away the rest (power, the look, the tools of Windows, the controls of the Hub).
   */
  own?: boolean;
}

/** Points taken off a command, so that what it is about always ranks above what can be done to it. */
const COMMAND_PENALTY = 12;

function actions({ theme, status, drawn, taskbar }: Pick<SearchContext, 'theme' | 'status' | 'drawn' | 'taskbar'>): Action[] {
  const list: Action[] = [
    { id: 'lock', name: 'logo.lock', also: 'search.action.lock.also', glyph: 'shield' },
    { id: 'sleep', name: 'logo.sleep', also: 'search.action.sleep.also', glyph: 'moon' },
    { id: 'restart', name: 'logo.restart', also: 'search.action.restart.also', glyph: 'bolt' },
    { id: 'shut-down', name: 'logo.shutDown', also: 'search.action.shutDown.also', glyph: 'bolt' },
    { id: 'sign-out', name: 'logo.signOut', also: 'search.action.signOut.also', glyph: 'back' },
    theme === 'dark'
      ? { id: 'toggle-theme', name: 'logo.theme.light', also: 'search.action.toLight.also', glyph: 'sun' }
      : { id: 'toggle-theme', name: 'logo.theme.dark', also: 'search.action.toDark.also', glyph: 'moon' },
    { id: 'show-desktop', name: 'logo.showDesktop', also: 'search.action.showDesktop.also', glyph: 'desktop' },
    { id: 'task-manager', name: 'logo.taskManager', also: 'search.action.taskManager.also', glyph: 'gear' },
    // Tools of Windows that are in no list of apps, so that nothing else would find them.
    { id: 'device-manager', name: 'search.action.deviceManager', also: 'search.action.deviceManager.also', glyph: 'gear' },
    { id: 'disk-management', name: 'search.action.diskManagement', also: 'search.action.diskManagement.also', glyph: 'gear' },
    { id: 'system-properties', name: 'search.action.systemProperties', also: 'search.action.systemProperties.also', glyph: 'gear' },
    { id: 'empty-bin', name: 'dock.emptyBin', also: 'search.action.emptyBin.also', glyph: 'gear' },
    { id: 'open-settings', name: 'search.action.openSettings', also: 'search.action.openSettings.also', glyph: 'logo', own: true },
    { id: 'open-grid', name: 'logo.grid', also: 'search.action.openGrid.also', glyph: 'grid', own: true },
    { id: 'open-overview', name: 'logo.overview', also: 'search.action.openOverview.also', glyph: 'windows', own: true },
    // The bar and the dock never take the keyboard, so what they offer is also found here. The two panels are
    // opened by the bar itself, under its own buttons: the core only tells it which (`act` in `commands.rs`).
    { id: 'open-hub', name: 'status.hub', also: 'search.action.openHub.also', glyph: 'hub', own: true },
    { id: 'open-today', name: 'status.today', also: 'search.action.openToday.also', glyph: 'sun', own: true },
    { id: 'about', name: 'logo.about', also: 'search.action.about.also', glyph: 'logo', own: true },
    { id: 'shortcuts', name: 'help.shortcuts', also: 'search.action.shortcuts.also', glyph: 'gear', own: true },
    { id: 'quit', name: 'logo.quit', also: 'search.action.quit.also', glyph: 'bolt', minimum: 4 },
  ];
  // The bar never takes the keyboard, so the way to the taskbar that stands in its logo menu is here too.
  if (taskbar === 'show-taskbar' || taskbar === 'hide-taskbar') {
    list.push({ id: taskbar, name: taskbar === 'show-taskbar' ? 'logo.taskbar.show' : 'logo.taskbar.hide', also: 'search.action.taskbar.also', glyph: 'desktop' });
  }
  // Only while WowOS draws the wallpaper: when it leaves the picture to Windows there is no other one to ask for.
  if (drawn) list.push({ id: 'next-wallpaper', name: 'search.action.nextWallpaper', also: 'search.action.nextWallpaper.also', glyph: 'picture' });
  if (status) {
    list.push({
      id: 'toggle-mute',
      name: status.volume.muted ? 'hub.unmute' : 'hub.mute',
      also: 'search.action.mute.also',
      glyph: 'offline',
      run: { do: 'status', command: 'toggle-mute' },
    });
    // "wifi" and Enter opens the page of Windows' Settings with the networks. That it cuts the connection has to be said.
    for (const radio of ['wifi', 'bluetooth'] as const) {
      const state = status[radio];
      if (state !== 'on' && state !== 'off') continue;
      const on = state === 'off';
      const name = `search.action.${radio}${on ? 'On' : 'Off'}` as const;
      list.push({
        id: `${radio}-${on ? 'on' : 'off'}`,
        name,
        also: `${name}.also`,
        glyph: radio === 'wifi' ? 'wifi' : 'wireless',
        run: { do: 'radio', radio, on },
        minimum: 4,
        below: COMMAND_PENALTY,
      });
    }
    list.push({
      id: 'keep-awake',
      name: status.awake ? 'search.action.stopAwake' : 'hub.keepAwake',
      also: 'search.action.awake.also',
      glyph: 'cup',
      run: { do: 'awake', on: !status.awake },
      minimum: 3,
    });
    if (status.media) {
      list.push(
        { id: 'media-toggle', name: status.media.playing ? 'hub.pause' : 'hub.play', also: 'search.action.media.also', glyph: status.media.playing ? 'pause' : 'play', run: { do: 'status', command: 'media-toggle' } },
        { id: 'media-next', name: 'search.action.nextTrack', also: 'search.action.media.also', glyph: 'next', run: { do: 'status', command: 'media-next' } },
        { id: 'media-previous', name: 'search.action.previousTrack', also: 'search.action.media.also', glyph: 'previous', run: { do: 'status', command: 'media-previous' } },
      );
    }
  }
  return list;
}

export { engineName, webSearchUrl };

// Endings that mean a file when someone types "name.ending", so that "notes.txt" is never offered
// as a place on the web. A few are also real country endings: .sh, .rs, .py, .md, .zip and .mov.
// For those the file is the likelier meaning ("build.sh", "main.rs"), and being wrong costs more
// in that direction: Enter would open a website nobody meant, perhaps a stranger's, whereas a real
// site such as docs.rs costs one more step, since searching the web is always offered and an
// address written with https:// or www. is always taken as one. Endings that are mostly
// websites (.pl, .cc, .io, .ai, .dev, .app) are deliberately not here, and nor is .so (a shared
// library on Linux, but also Somalia's ending and the home of notion.so).
const fileEndings = new Set([
  // Documents, pictures, sound, video and archives.
  ...['txt', 'pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx', 'rtf', 'odt', 'ods', 'odp', 'epub', 'tex', 'md', 'csv', 'tsv'],
  ...['png', 'jpg', 'jpeg', 'gif', 'bmp', 'ico', 'svg', 'webp', 'tiff', 'psd', 'heic', 'raw'],
  ...['mp3', 'mp4', 'wav', 'flac', 'ogg', 'mkv', 'avi', 'mov', 'webm', 'wmv'],
  ...['zip', 'rar', 'tar', 'gz', 'cab', 'iso', 'img', 'dmg', 'jar', 'apk', 'msix', 'appx'],
  // Programs and what is kept beside them.
  ...['exe', 'dll', 'lnk', 'bat', 'cmd', 'vbs', 'msi', 'sys', 'reg', 'inf', 'pdb', 'bin', 'dat', 'tmp', 'bak', 'log', 'ttf', 'otf', 'woff'],
  // Source and settings files.
  ...['json', 'html', 'xml', 'yml', 'yaml', 'toml', 'ini', 'cfg', 'conf', 'lock', 'sql', 'css', 'scss'],
  ...['py', 'js', 'mjs', 'cjs', 'ts', 'tsx', 'jsx', 'rs', 'go', 'cs', 'sln', 'csproj', 'java', 'kt', 'cpp', 'hpp', 'rb', 'php', 'lua', 'swift', 'sh', 'bash'],
  ...['vue', 'dart', 'zig', 'wasm', 'pyc', 'diff', 'patch', 'rst', 'ipynb', 'mdx'],
  // Data, certificates, packages and disk images.
  ...['db', 'sqlite', 'pem', 'crt', 'cer', 'pfx', 'rpm', 'deb', 'whl', 'xz', 'vhd', 'vhdx', 'vmdk'],
  // Older and rarer spellings of the documents and videos above.
  ...['htm', 'mpg'],
]);

/**
 * If the text is a web address, the address to open; otherwise null. A name that ends like a file
 * is not one, unless it starts with "www." or a scheme, which can only mean a website.
 */
export function asWebAddress(text: string): string | null {
  const typed = text.trim();
  if (typed === '' || /\s/.test(typed)) return null;
  if (/^https?:\/\/[^/]+\.[^/]+/i.test(typed) || /^https?:\/\/localhost\b/i.test(typed)) return typed;
  // A bare host name: letters, digits and hyphens, a dot, and an ending that is a word.
  const host = /^((?:[a-z0-9-]+\.)+)([a-z]{2,})(:\d+)?(\/\S*)?$/i.exec(typed);
  if (!host) return null;
  // "notes.txt" is a file, not a place on the web.
  if (fileEndings.has(host[2]!.toLowerCase()) && !/^www\./i.test(typed)) return null;
  return `https://${typed}`;
}

/**
 * A name scored by itself or, a little lower, by the other words it is known by. Of several words typed, some may be in the name and some
 * among the others: "default browser" is Default Apps, which knows "browser".
 */
function scoreWithWords(query: string, name: string, also: string): number {
  const together = /\s/.test(query) ? score(query, `${name} ${also}`) : 0;
  return Math.max(score(query, name), score(query, also) - 18, together - 18);
}

/** What is left of the text without the words that only say that a setting is wanted: "change sound settings" is "sound". '' when that is nothing or all. */
function subjectOf(typed: string, idle: string): string {
  const words = typed.split(/\s+/);
  const known = new Set(fold(idle).split(' '));
  const left = words.filter((word) => !known.has(fold(word)));
  return left.length === words.length ? '' : left.join(' ');
}

/**
 * What the dock's menu offers an app, as results of their own: quit it, hide it, keep it in the dock or
 * take it out. Only what the menu would offer: a program that is not running cannot be quit or hidden,
 * one that runs as administrator cannot be controlled from here, and the file manager is always in the dock
 * (`fixed`). Force Quit and Hide Others act on windows the person has not picked, so they are left to the
 * menus (Task Manager is one search away).
 */
function appCommands(item: DockApp, fixed: boolean, typed: string, add: (points: number, bonus: number, result: Result) => void): void {
  // One stray letter and Enter must not quit or hide anything.
  if (typed.length < 3) return;
  const offer = (command: 'quit' | 'hide' | 'pin' | 'unpin', words: StringKey) => {
    const title = t(words, { name: item.name });
    add(score(typed, title), -COMMAND_PENALTY, { key: `app-${command}:${item.id}`, kind: 'action', title, icon: item.icon, run: { do: 'app-command', command, id: item.id } });
  };
  if (item.running && !item.elevated) {
    offer('quit', 'app.quit');
    offer('hide', 'app.hide');
  }
  if (!fixed) offer(item.pinned ? 'unpin' : 'pin', item.pinned ? 'search.app.remove' : 'search.app.keep');
}

// The rows, one function for each kind, so that a row looks the same whether a search or the list of what is opened often makes it. -----------------

const appRow = (id: string, name: string, icon: string): Result => ({ key: `app:${id}`, kind: 'app', title: name, icon, run: { do: 'app', id } });

/** One of the dock's own places: what a click on it opens. */
const placeRow = (item: DockSpecial): Result => ({ key: `item:${item.id}`, kind: 'action', title: item.name, icon: item.icon, run: { do: 'item', id: item.id } });

const isPlace = (item: DockItem): item is DockSpecial => item.kind === 'files' || item.kind === 'folder' || item.kind === 'downloads' || item.kind === 'bin';

const actionRow = (action: Action): Result => ({
  key: `action:${action.id}`,
  kind: 'action',
  title: t(action.name),
  glyph: action.glyph,
  run: action.run ?? { do: 'action', id: action.id },
});

const ownRow = (id: (typeof OWN_PAGES)[number]): Result => ({
  key: `own:${id}`,
  kind: 'setting',
  title: t(`search.own.${id}`),
  glyph: 'logo',
  run: { do: 'action', id: `settings:${id}` },
});

/** A single setting of WowOS: it opens Settings at its row, and is never learned. */
const settingRow = (one: OwnSetting): Result => ({
  key: `own:${one.name}`,
  kind: 'setting',
  title: t('search.own.setting', { page: one.page, setting: one.title }),
  glyph: 'logo',
  run: { do: 'action', id: `settings:${one.name}` },
});

const pageRow = (one: Page): Result => ({ key: `setting:${one.uri}`, kind: 'setting', title: t(one.name), glyph: 'gear', run: { do: 'uri', uri: one.uri } });

/**
 * The row that stands for something that was opened from Search, found by what the core keeps (`app:<id>`, `item:<id>`, `setting:<uri>`,
 * `action:<id>`), or null when that is not there any more (an app that was removed) or its kind has been switched off.
 */
function learnedRow(what: string, context: SearchContext, on: SearchKinds): Result | null {
  const [kind, ...rest] = what.split(':');
  const id = rest.join(':');
  if (kind === 'app') {
    const listed = context.apps.find((app) => app.id === id);
    if (listed) return appRow(listed.id, listed.name, listed.id);
    const running = context.dock.find((item): item is DockApp => item.kind === 'app' && item.id === id);
    return running ? appRow(running.id, running.name, running.icon) : null;
  }
  if (kind === 'item') {
    const place = context.dock.find((item) => isPlace(item) && item.id === id);
    return place && isPlace(place) ? placeRow(place) : null;
  }
  if (kind === 'setting') {
    const one = pages.find((page) => page.uri === id);
    return one && on.pages ? pageRow(one) : null;
  }
  if (kind === 'action') {
    const action = actions(context).find((one) => one.id === id);
    return action && (on.actions || action.own === true) ? actionRow(action) : null;
  }
  return null;
}

/** What was opened most, at most `MOST_OFTEN` rows, the heaviest first: what Search shows before anything is typed, when the person asked for that. */
function oftenRows(context: SearchContext, on: SearchKinds): Result[] {
  const weights = weightsOf(context.used);
  const rows: Result[] = [];
  for (const what of weights.keys()) {
    const row = learnedRow(what, context, on);
    if (row) rows.push(row);
  }
  return heaviest(rows, weights, MOST_OFTEN);
}

/**
 * What a sum or a conversion in the text answers, as the one row it is, or none. A conversion is only looked for when the text is not a sum, and it needs a
 * number and two known units of one kind, so ordinary searches such as "2 in 1 laptop" never turn into one.
 */
function answerRows(typed: string, locale: string | undefined): Result[] {
  // Numbers are read and written the way the person's own language does.
  const style = numberStyle(locale ?? (typeof navigator === 'undefined' ? undefined : navigator.language));
  const sum = calculate(typed, style);
  if (sum !== null) {
    const shown = formatNumber(sum, style);
    return [{ key: 'sum', kind: 'sum', title: shown, detail: typed, glyph: 'equals', run: { do: 'copy', text: copyNumber(sum, style) } }];
  }
  // A conversion is answered like a sum: the same kind of result, copied the same way.
  const conversion = convertUnits(typed, style);
  return conversion === null
    ? []
    : [{ key: 'conversion', kind: 'sum', title: conversion.shown, detail: conversion.from, glyph: 'equals', run: { do: 'copy', text: conversion.copy } }];
}

/**
 * Finds everything that answers `query`, best first.
 *
 * In order:
 * 1. A sum, or failing that a unit conversion such as "12 km in miles", since typing one can mean
 *    nothing else; then an address written with a scheme or "www.", which can only be one.
 * 2. Apps, windows, actions and settings pages by how well their names match, apps a little ahead. What is opened
 *    often counts for a little, among names that match about equally well.
 * 3. Files and folders found by name (up to five, from `context.files`), after apps and windows and
 *    before a guessed address. They do not use up the room of the rows above, so the list can be
 *    five longer than `limit`.
 * 4. A bare name that looks like an address ("example.com"): a guess, so it never outranks
 *    something that matched by name, and Enter opening the browser is never the first thing
 *    offered for a name that an app or an open window answers.
 * 5. Searching the web, always last.
 */
export function search(query: string, context: SearchContext, limit = 8): Result[] {
  const { head, files, tail } = searchParts(query, context, limit);
  return [...head, ...files, ...tail];
}

/** The list of `search` in the three pieces it is made of: what comes before the file rows, the file rows, and what comes after. */
export interface SearchParts {
  head: Result[];
  files: Result[];
  tail: Result[];
}

/** How many points are taken off a row that answers only what is left of the text once a word that nothing knows was let go of. */
const LET_GO = 12;
/** What the rest of such a text must at least score to be an answer: the start of a word, or the text inside a name. Scattered letters are no answer. */
const WELL_ENOUGH = 60;

/**
 * `search`, with the file rows kept apart from the rest. The page needs the place where they stand: to draw the
 * heading over them, or the one line that says why there are none, and never to let one of them be the row
 * that Enter takes on its own.
 */
export function searchParts(query: string, context: SearchContext, limit = 8): SearchParts {
  const typed = query.trim();
  const on = kindsOf(context.kinds);
  // Every source is read apart (`fromSource`): one that fails gives no rows, and the others are still there.
  if (typed === '') return { head: context.often === true ? fromSource('often', () => oftenRows(context, on), []) : [], files: [], tail: [] };

  const fixed: Result[] = on.answers ? fromSource('answers', () => answerRows(typed, context.locale), []) : [];
  const guessed: Result[] = [];
  const address = asWebAddress(typed);
  if (address !== null) {
    const result: Result = { key: 'address', kind: 'web', title: address.replace(/^https:\/\//, ''), glyph: 'globe', run: { do: 'uri', uri: address } };
    // What is written as an address can only be one, and opening it is no search. A guess is the web row's business and goes with it.
    if (/^(?:https?:\/\/|www\.)/i.test(typed)) fixed.push(result);
    else if (on.web) guessed.push(result);
  }

  const weights = weightsOf(context.used);
  const ranking = (text: string): { points: number; result: Result }[] => {
    const ranked: { points: number; result: Result }[] = [];
    const add = (points: number, bonus: number, result: Result) => {
      if (points > 0) ranked.push({ points: learnedPoints(points, weights.get(result.key)) + bonus, result });
    };

    // Apps: the installed ones, and any running app Windows does not list.
    const listed = new Set<string>();
    fromSource('apps', () => {
      for (const app of context.apps) {
        listed.add(app.id);
        add(score(text, app.name), 8, appRow(app.id, app.name, app.id));
      }
    }, undefined);
    fromSource('dock', () => {
      for (const item of context.dock) {
        if (item.kind !== 'app') {
          // The dock's own places: what a click on them opens.
          if (isPlace(item)) add(score(text, item.name), 0, placeRow(item));
          continue;
        }
        if (!listed.has(item.id)) add(score(text, item.name), 8, appRow(item.id, item.name, item.icon));
        if (on.actions) appCommands(item, isFixed(context.dock, item.id), text, add);
        // Windows are found by their titles, which say what is in them.
        if (!on.windows) continue;
        for (const win of item.windows) {
          if (win.title === '' || win.title === item.name) continue;
          add(score(text, win.title), 2, {
            key: `window:${win.id}`,
            kind: 'window',
            title: win.title,
            detail: item.name,
            icon: item.icon,
            run: { do: 'window', id: win.id },
          });
        }
      }
    }, undefined);
    // The words are looked up now and not when the module loads, so they follow the language in use.
    fromSource('actions', () => {
      for (const action of actions(context)) {
        if (text.length < (action.minimum ?? 0) || !(on.actions || action.own)) continue;
        const row = actionRow(action);
        add(scoreWithWords(text, row.title, t(action.also)), -(action.below ?? 0), row);
      }
    }, undefined);
    const scorePage = (name: string, also: string, subject: string) =>
      Math.max(scoreWithWords(text, name, also), subject === '' ? 0 : scoreWithWords(subject, name, also) - 4);
    const idle = t('search.page.idle');
    fromSource('wowos pages', () => {
      const ownSubject = subjectOf(text, `${idle} wowos`);
      for (const id of OWN_PAGES) {
        const row = ownRow(id);
        // A little ahead of the page of Windows with the same score, which is no place where WowOS is set up.
        add(scorePage(row.title, t(`search.own.${id}.also`), ownSubject), -1, row);
      }
    }, undefined);
    if (on.pages) {
      fromSource('pages', () => {
        const subject = subjectOf(text, idle);
        for (const one of pages) add(scorePage(t(one.name), t(one.also), subject), -2, pageRow(one));
      }, undefined);
    }
    // Equal scores keep the order they were found in: apps by name, then the rest.
    return ranked.sort((a, b) => b.points - a.points);
  };

  let ranked = ranking(typed);
  // One word that nothing knows does not empty the list when the others fit well: "chrome zzz" is "chrome". Not beside an answer to a sum.
  if (ranked.length === 0 && fixed.length === 0) {
    const rest = leaveUnknown(typed, (word) => ranking(word).length > 0);
    const kept = rest === null ? [] : ranking(rest);
    if (kept.length > 0 && kept[0]!.points >= WELL_ENOUGH) ranked = kept.map((one) => ({ ...one, points: one.points - LET_GO }));
  }

  const web: Result[] = on.web ? fromSource('web', () => [webRow(typed, context)], []) : [];
  const room = Math.max(0, limit - fixed.length - guessed.length - web.length);
  // Settings of WowOS stand below what matched by name, and have the room that is left, but never none: the best of them always has its place.
  const own = typed.length >= LEAST_TEXT ? fromSource('settings', () => (context.settings ?? []).slice(0, MOST_SETTINGS).map(settingRow), []) : [];
  const seats = Math.min(own.length, Math.max(room > 0 ? 1 : 0, room - ranked.length));
  const set = context.fileSet ?? 0;
  return {
    head: [...fixed, ...ranked.slice(0, Math.max(0, room - seats)).map((r) => r.result), ...own.slice(0, seats)],
    files: fromSource('files', () => (context.files ?? []).slice(0, MAX_ROWS).map((row) => fileResult(row, set)), []),
    tail: [...guessed, ...web],
  };
}

/** The row that searches the web for what was typed, with the engine it goes to. */
function webRow(typed: string, context: SearchContext): Result {
  // An own engine without an address that fits is Bing, and the row says so.
  const engine = engineName(context.engine, context.address);
  return {
    key: 'web',
    kind: 'web',
    title: typed,
    detail: ownFallsBack(context.engine, context.address ?? '') ? t('search.web.noAddress', { engine }) : engine,
    glyph: 'search',
    run: { do: 'uri', uri: webSearchUrl(context.engine, typed, context.address) },
  };
}
