import { MOCK_CHANNEL, type MockMessage } from '../bridge/mock';
import { dockGeometry, reservedDepth } from '../dock/metrics';
import { MOST_FOLDERS, folderIds, movePin } from '../dock/reorder';
import { isUpright, opensOn } from '../dock/side';
import { EDGE, GAP_ABOVE, GAP_BELOW, placePanel } from '../panel-place';
import { searchBox } from '../search/box';
import { MIN_CHARS, queryOf } from '../search/files';
import type {
  Anchor,
  AppEntry,
  AppGridInfo,
  ChooseDone,
  DockApp,
  DockSpecial,
  FilesAnswer,
  FilesNote,
  Appearance,
  GlassStrip,
  GridItem,
  OverviewShow,
  Pane,
  PanelClosed,
  PanelPage,
  PanelPlacement,
  PanelRequest,
  PanelShow,
  Peek,
  PreviewPlace,
  PreviewsShow,
  Rect,
  QuickShow,
  Scheme,
  Settings,
  ShellState,
  StatePatch,
  SurfaceName,
  SurfaceShow,
  SwitcherItem,
  SwitcherShow,
  UsedEntry,
} from '../types';
import { FILE_MANAGER, MOCK_FOLDERS, desktopFront, initialState, mockApp, mockFolder, mockInstalled, newWindowId } from './data';
import { NEWEST_ALL, findMockItems, isGone, mockNewest, mockRow, type MockItem } from './files';
import { tidyGrid } from './grid';
import { CONNECT_MS, HOME, LOAD_MS, SWITCH_MS, mockCanReadLoad, mockLoad, mockOutputs, mockRadios, mockSounds, withRadio } from './hub';
import { overlayPane, restPane, stripPane } from './pane';
import { mockSwitcherApps } from './switcher';
import { moveOn } from '../switcher';
import { MOCK_FILES, mockFound, mockLike } from './quick';
import {
  IN_PLACE_REFUSED,
  PINS_REFUSED,
  applySetting,
  entryOf,
  fileText,
  isObject,
  judgeBatch,
  parseFile,
  pinsDiffer,
  record,
  resetSettings,
  takeFile,
  takesPlace,
  undoSettings,
  whatOfWord,
  withoutFolder,
  type Journal,
} from './settings';
import { modeAsked, refusalAsked, startTaskbar } from './taskbar';
import { WALLPAPER_CHANGED, nextSeed, sizeOf, startWallpapers, wallpaperAccentOf } from './wallpaper';

/** Where the previews at the dock are, and the pictures Windows would draw there. Everything is in CSS pixels on the stage. */
export interface MockPreviews {
  /** What the page drew, without the room for the shadow. */
  content: Rect;
  pad: number;
  /** The pane they were opened with: the kind and the strength of the glass that the stage should draw behind them. */
  pane: Pane;
  pictures: { id: number; icon: string; minimized: boolean; rect: Rect }[];
}

/** Where Quick Preview is on the stage, without the room for its shadow. */
export interface MockQuick {
  content: Rect;
  pad: number;
  /** The pane it was opened with. */
  pane: Pane;
}

/** Where the App Switcher is on the stage, without the room for its shadow. */
export interface MockSwitcher {
  content: Rect;
  pad: number;
  /** The pane it was opened with. */
  pane: Pane;
}

/** What someone does on the stage's keyboard for the App Switcher: Alt and Tab are the computer's, so the stage has its own keys (see the stage). */
export type SwitcherKey = 'begin' | 'beginBack' | 'next' | 'back' | 'first' | 'last' | 'go' | 'letGo' | 'escape';

/** What someone does in the stand-in's File Explorer: Space, Escape, or an arrow that goes on to another file. */
export type ExplorerKey = 'space' | 'escape' | 'next' | 'previous';

/** What Windows would draw over the page of the view of all windows. Everything is in CSS pixels on the stage. */
export interface MockOverview {
  /** The one in front last. */
  pictures: { id: number; home: Rect; place: Rect; strength: number }[];
  /** The picture of the desktop behind them. */
  desktop: { rect: Rect; strength: number };
  /** How long they take to there from where they are, in milliseconds. */
  lasts: number;
}

/** What the stage page provides so the mock core can show things. */
export interface MockHost {
  /**
   * Places and shows the panel. Returns a blurred picture of what is behind it, if it has one. `pane` is the one it was opened with; the core
   * leaves the picture out for a solid one, whatever is answered.
   */
  showPanel(info: { from: SurfaceName; anchor: Anchor; width: number; height: number; pad: number; pane: Pane }): string | null;
  hidePanel(): void;
  /** How large the stage is, and where on it the dock's frame is. */
  screen(): { width: number; height: number; dock: Rect };
  /** Shows the previews at the dock, or none. Returns a blurred picture of what is behind them, if there is one. */
  showPreviews(previews: MockPreviews | null): string | null;
  /** Where a window is on the stage, or would be if it were not minimized, and the part of the stage that windows may use. */
  windowRect(id: number): Rect;
  workArea(): Rect;
  /** Shows Quick Preview there, or puts it away. Returns a blurred picture of what is behind it, if there is one. */
  showQuick(quick: MockQuick | null): string | null;
  /** The same for the App Switcher. A host that has none of its own shows it where its page says. */
  showSwitcher?(switcher: MockSwitcher | null): string | null;
  showOverview(overview: MockOverview | null): void;
  /** Makes sure a surface's frame exists. Search, the App Grid and the view of all windows stay hidden until `showSurface`. */
  openSurface(name: SurfaceName): void;
  /** Makes a surface visible. Returns a blurred picture of what is behind it, if there is one. */
  showSurface(name: SurfaceName): void;
  /** The picture a surface should draw behind itself, for its pane. It is not asked for a solid one, which has none. */
  backdropFor(name: SurfaceName, pane: Pane): string | null;
  closeSurface(name: SurfaceName): void;
  /** Called when the theme changes so the stage can redraw the glass strips. */
  themeChanged(): void;
  /** What letting go of the dragged file would do ("Open with Notes"); empty for nothing. Windows shows this beside the pointer. */
  fileWords(words: string): void;
}

/** What becomes of something that is let go over the dock: a folder can be `kept` there. */
export type FileFate = 'opened' | 'moved' | 'kept' | 'nothing';

export interface MockCore {
  readonly state: ShellState;
  /** Sets what is behind the menu bar (the stand-in draws the main display's only) or the dock. */
  setGlass(surface: 'bar' | 'dock', strip: Partial<GlassStrip>): void;
  patch(p: StatePatch): void;
  panelDismissed(): void;
  /** The person clicked somewhere else while Search was open. */
  overlayDismissed(): void;
  /** Where the pointer is, for a dock that hides itself: over the dock, or pushed against the edge of the screen that the dock is on. */
  dockPointer(where: { over?: boolean; edge?: boolean }): void;
  /** Where the pointer is on the stage, for the previews at the dock; null when it is off the stage. */
  pointerAt(at: { x: number; y: number } | null, onDock?: boolean): void;
  /** A file of the fake desktop, or the folder of this name, is being dragged and is at this point of the dock's frame, or no longer over it (null). */
  fileOver(at: { x: number; y: number } | null, folder?: string): void;
  /** It was let go at this point of the dock's frame. */
  fileDropped(at: { x: number; y: number }, folder?: string): Promise<FileFate>;
  /** Pressed where no page has the keyboard. */
  explorerKey(key: ExplorerKey): void;
  /** Alt+Tab on the stage's own keys: opens the App Switcher, moves its choice, goes to the app that is chosen, or gives it up. */
  switcherKey(key: SwitcherKey): void;
  /**
   * What the person does in Windows' own window for choosing a file or a folder (`folders::choose`), which the stand-in has none of, and what is on its
   * disk: the settings file that `load_settings_file` reads and `save_settings_file` writes, as text, or none; and the folder of pictures that
   * `choose_pictures` takes, by its name, or none while none was chosen.
   */
  readonly choosing: { answer: 'choose' | 'cancel' | 'busy'; file: string | null; folder: string | null };
}

/** How long a surface that has been closed stays, for its page to fade: the same as `TIME` in `goodbye.rs`. */
const GOODBYE_MS = 180;

/** The folder of pictures that the stand-in's person chooses, by its name: the core never tells a page where one is. */
const MOCK_PICTURES = 'Wallpapers';

/** The dock's own places that Search may learn (`used::PLACES`) and the actions it may (`used::ACTIONS`). */
const LEARNED_PLACES = ['files', 'downloads', 'bin'];
const LEARNED_ACTIONS = ['toggle-theme', 'show-desktop', 'open-grid', 'open-overview', 'open-app-overview', 'open-hub', 'open-today', 'next-wallpaper'];
/** The most that is kept of what Search is used to open, and the most it is told (`used::MOST_KEPT`, `MOST_SHOWN`). */
const MOST_USED = 300;
const MOST_USED_SHOWN = 100;
/** The longest id of an app, and the most apps that can be hidden (`settings::MAX_PIN_LEN`, `MAX_GRID_APPS`). */
const MOST_ID = 1024;
const MOST_HIDDEN = 2000;

/** How long a dock that hides itself is in view for something it has to say: the same as `pointer::SAYING`. */
const SAYING_MS = 5000;

/** How long the dock has to slide out of sight before it is moved to another edge: the same as `dock_follow::LEAVE_MS`. */
const MOVE_MS = 300;

/** How long the previews at the dock stay when the pointer has gone from them, and on to another icon: as in `previews.rs`. */
const LEAVE_MS = 300;
const LEAVE_ON_DOCK_MS = 200;
/** How large the windows of the stand-in are, in turn: Windows would say so. The last one has no picture. */
const WINDOW_SIZES = [[1280, 800], [820, 940], [560, 400], [1440, 860], [0, 0]] as const;
/** How long the windows take to their places in the view of all windows, from one place to another, and back: as in `overview.rs`. */
const OVERVIEW_MS = { open: 320, move: 220, leave: 240 };
/** How long the stand-in reads a file, and Windows draws it, for Quick Preview. */
const READ_MS = 120;
/** The way into Settings by a page or a setting: `run_action settings:<page id or setting name>` (`SETTINGS_WAY` of `commands.rs`). */
const SETTINGS_WAY = 'settings:';
/** The longest word that Settings is opened at, and what it keeps of it: letters, digits and dots (`section_word` of `overlays.rs`). */
const SECTION_LENGTH = 64;
const sectionWord = (word: string) => word.replace(/[^A-Za-z0-9.]/g, '').slice(0, SECTION_LENGTH);
/** The same as `MockHost.screen`, for a page that is opened without the stage. */
const SCREEN = { width: 1536, height: 960, dock: { x: 0, y: 820, width: 1536, height: 140 } };

/** How long the stand-in takes to find files, about what the real index takes for an ordinary word. */
const FIND_DELAY = 120;

/** The one made-up app of the stand-in that cannot be started, so that the stage can show what the dock does then (`dock://start-failed`). */
const UNSTARTABLE_APP = 'store';

/** Apps of the stand-in that are given no files: a console and Settings, as in the real core (`open_with.rs`). */
const GIVEN_NO_FILES = ['terminal', 'settings'];

/** How long the dock's page has to say what a file was let go on: the same as `drops::ANSWER_BY`. */
const ANSWER_MS = 500;

/** Words that make the stand-in answer with a note instead of files, so that the line that says why can be seen on the stage. */
const NOTE_WORDS: [string, FilesNote][] = [
  ['wowos-busy', 'busy'],
  ['wowos-slow', 'slow'],
  ['wowos-unavailable', 'unavailable'],
  ['wowos-failed', 'failed'],
];

/** A whole number from zero up, which is what `open_file` takes for the set and the row. */
const whole = (n: unknown): n is number => typeof n === 'number' && Number.isSafeInteger(n) && n >= 0;

/** The ids of the dock's own items, which are never apps (`dock_model::is_reserved`). */
const RESERVED_IDS = ['files', 'grid', 'downloads', 'bin', 'sep-1'];

/**
 * Whether the core turns down a request to move or pin `id`: it names no app, it is one of the dock's own items, or it is the
 * file manager, which has a place of its own that nothing can take (`dock_model::check_movable`, `catalog::is_file_manager`).
 */
function refusesToMove(id: string): boolean {
  return id === '' || RESERVED_IDS.includes(id) || id.startsWith('folder:') || id === FILE_MANAGER || id.toLowerCase().endsWith('\\explorer.exe');
}

let running: MockCore | undefined;

/** Starts the stand-in core for browser previews. Safe to call twice. */
export function startMockCore(host?: MockHost): MockCore {
  if (running) return running;

  const channel = new BroadcastChannel(MOCK_CHANNEL);
  const state = initialState();
  /** `pane`: the one it was opened with, which it keeps whatever is changed while it is open. */
  let panel: { token: number; from: SurfaceName; anchor: Anchor; kind: PanelRequest['kind']; pane: Pane; shown: boolean } | undefined;
  /** The panel asked for last, which has the window. */
  let lastPanel = 0;
  let nextToken = 1;
  /** How the person has arranged the App Grid. */
  let grid: GridItem[] = [];
  /** The apps that the person hid from the App Grid, by id (`Settings::grid_hidden`), and the one that was first in view when it was put away. */
  let hiddenApps: string[] = [];
  let gridAt: string | null = null;
  /** What Search is used to open, the heaviest being told first. Kept only while `search.learn` is on (`used.rs`). */
  let used: UsedEntry[] = [];
  const choosing: MockCore['choosing'] = { answer: 'choose', file: null, folder: null };

  const emit = (to: SurfaceName | '*', event: string, payload: unknown) =>
    channel.postMessage({ t: 'event', to, event, payload } satisfies MockMessage);

  /** Has the page of a surface that was closed fade by `leave`, and `end`s when it has; at once when there are to be fewer animations. See `goodbye.rs`. */
  function sayGoodbye(leave: () => void, end: () => void) {
    if (state.appearance.reduceMotion) return end();
    leave();
    setTimeout(end, GOODBYE_MS);
  }

  // The word that Settings is opened at. The real core puts it in the address of a window that it makes (`?section=`) and tells one that is open by
  // the event (`open_settings` of `overlays.rs`). The stage cannot give its frame an address with a word in it, so a page that is still loading
  // would miss the event: the word waits here until the page says that it is up (`surface_ready`, which it sends once it listens), and the newest word wins.
  let settingsUp = false;
  let settingsWord: string | null = null;
  const tellSettings = (word: string) => {
    if (host && !settingsUp) settingsWord = word;
    else emit('settings', 'settings://section', word);
  };

  // Files for Search, as the real core's finder does it (`src-tauri/src/finder.rs`): one request waits at a time and a newer
  // one replaces it, the answer is an event that echoes the request, and only the newest set is kept for `open_file`. It is
  // thrown away when a newer answer is sent, when Search is dismissed and when the setting is turned off.
  let wanted: { ask: number; query: string } | undefined;
  let kept: { set: number; items: MockItem[] } | undefined;
  let nextSet = 1;
  /** The newest files of Downloads, for as long as their panel is open. */
  let newest: { set: number; files: ReturnType<typeof mockNewest>; at: string } | undefined;
  const filesOn = () => state.settings.search.files !== false;

  function finishFiles(request: { ask: number; query: string }) {
    // A newer request took over while this one was being searched: its answer is thrown away, with no event.
    if (wanted !== request) return;
    wanted = undefined;
    const answer: FilesAnswer = { ask: request.ask, query: request.query, set: 0, hits: [], note: null };
    kept = undefined;
    if (!filesOn()) {
      answer.note = 'off';
    } else if (Array.from(request.query).length >= MIN_CHARS) {
      const noted = NOTE_WORDS.find(([word]) => request.query.includes(word));
      if (noted) {
        answer.note = noted[1];
      } else {
        const items = findMockItems(request.query);
        if (items.length > 0) {
          const now = Date.now() / 1000;
          kept = { set: nextSet++, items };
          answer.set = kept.set;
          answer.hits = items.map((item, row) => mockRow(item, row, now));
        }
      }
    }
    emit('search', 'search://files', answer);
  }

  /** The apps by when each was in front, the last one first: `touch` in `switcher.rs` of `wowos-shell`. */
  let lastInFront = state.front.appId ? [state.front.appId] : [];

  const patch = (told: StatePatch) => {
    Object.assign(state, told);
    const inFront = told.front?.appId;
    if (inFront) lastInFront = [inFront, ...lastInFront.filter((id) => id !== inFront)];
    // What Windows says (the theme, transparency) moves the strips that follow it, in the same message.
    const glass = 'appearance' in told && !('glass' in told) ? renewedStrips() : null;
    if (glass) state.glass = glass;
    const p = glass ? { ...told, glass } : told;
    noteSeen();
    emit('*', 'shell://state', p);
    if ('dock' in p || 'settings' in p) renewPreviews();
    if ('dock' in p) renewOverview();
    if (!('dockHidden' in p)) settleDock();
  };

  /** What the last reset changed, which `undo_settings` can take back: `Settings.undo` of the real core, which it keeps beside the settings. */
  let journal: Journal | null = null;

  /**
   * What is in force of how WowOS looks, from what Windows says and what the person chose (`Appearance::in_force` of the real core): the
   * motion is fewer when either says so, the accent of the wallpaper is the one the picture has, and the accent in force is the colour that was
   * chosen (the table has the eight beside their words), Windows' own, or the wallpaper's, which is Windows' where the picture has none.
   */
  const inForce = (): Appearance => {
    const wallpaperAccent = wallpaperAccentOf(state.settings.wallpaper);
    const chosen = state.settings.appearance.accent;
    const accent =
      chosen === 'windows' ? undefined : chosen === 'wallpaper' ? wallpaperAccent : entryOf('appearance.accent')?.colours?.[chosen];
    return {
      ...state.appearance,
      accent: accent ?? state.appearance.windowsAccent,
      reduceMotion: state.appearance.windowsReduceMotion || state.settings.appearance.motion === 'fewer',
      wallpaperAccent,
    };
  };
  // From the first state on, so that a page opened with `?accent=violet` or `?windows=0078d4` is in the colour that was asked for.
  state.appearance = inForce();

  // The glass strips: the stage cuts the pictures and judges what text they take; their kind and strength, and the text that is chosen, are worked
  // out here as the real core does (`mock/pane.ts`). A strip that is solid has no picture.
  const strips = { bar: { image: null as string | null, judged: 'dark' as Scheme }, dock: { image: null as string | null, judged: 'dark' as Scheme } };
  /** The stage has handed in a strip that the pages have not been told of yet. */
  let glassUntold = false;
  const stripOf = (surface: 'bar' | 'dock', old: GlassStrip): GlassStrip => {
    const pane = stripPane(state.settings, state.appearance, surface === 'bar' ? state.settings.bar.glass : state.settings.dock.glass, strips[surface].judged);
    return { ...old, ...pane, image: pane.step === 'solid' ? null : strips[surface].image };
  };
  // The first strips already have the pane that the first settings give: a page opened with `?glass=solid` starts solid.
  state.glass = { bars: state.glass.bars.map((bar) => stripOf('bar', bar)), dock: stripOf('dock', state.glass.dock) };
  const paneOfStrip = ({ image, scheme, material, step }: GlassStrip) => JSON.stringify([image, scheme, material, step]);
  /**
   * The strips as they are now, or none when they are as they were: a new picture number only where something changed. A stage cuts the pictures for
   * a new pane itself and hands them in (`setGlass`); the strips are published then and not before, as the real core cuts first and publishes once.
   */
  function renewedStrips(): ShellState['glass'] | null {
    if (host) return null;
    const renew = (surface: 'bar' | 'dock') => (old: GlassStrip) => {
      const next = stripOf(surface, old);
      return paneOfStrip(next) === paneOfStrip(old) ? old : { ...next, rev: old.rev + 1 };
    };
    const { bars, dock } = state.glass;
    const next = { bars: bars.map(renew('bar')), dock: renew('dock')(dock) };
    return next.dock === dock && next.bars.every((bar, seat) => bar === bars[seat]) ? null : next;
  }

  /** What has to follow a change of the settings, whichever command made it (`commands::after_change`): the rest of what the pages are told. */
  function afterChange(before: Settings): StatePatch {
    if (!state.settings.general.quickPreview) closeQuick();
    // Turning the search for files off throws away the set that was kept for opening.
    if (!filesOn()) {
      kept = undefined;
      wanted = undefined;
    }
    if (JSON.stringify(before.wallpaper) !== JSON.stringify(state.settings.wallpaper)) wallpapers.asked(before.wallpaper, state.settings.wallpaper);
    // Switching what Search learns off throws away what it has learned (`Follows::learn_off`).
    if (before.search.learn && !state.settings.search.learn) used = [];
    const more: StatePatch = {};
    const appearance = inForce();
    if (JSON.stringify(appearance) !== JSON.stringify(state.appearance)) more.appearance = appearance;
    const glass = renewedStrips();
    if (glass) more.glass = glass;
    return more;
  }

  /**
   * Puts judged settings in place of the present ones, and tells every page once: the settings when they differ, and `info://changed` when they
   * do or what can be taken back does. `undo` is what can be taken back afterwards.
   */
  function commitSettings(next: Settings, undo: Journal | null = journal) {
    const differ = JSON.stringify(next) !== JSON.stringify(state.settings);
    const undoDiffers = JSON.stringify(undo) !== JSON.stringify(journal);
    journal = undo;
    if (differ) {
      const before = state.settings;
      state.settings = next;
      patch({ settings: structuredClone(state.settings), ...afterChange(before) });
      if (before.general.hideTaskbar !== next.general.hideTaskbar || before.general.inPlace !== next.general.inPlace) taskbar.followSettings();
    }
    if (differ || undoDiffers) emit('*', 'info://changed', null);
  }

  /**
   * A change that a page made (`set_setting`, `change_settings`). One that says `wallpaper.source` = `drawn` and changes nothing of the wallpaper is a
   * click on the design that is chosen already, which the worker hears of (`commands::after_choice`). Whether it says so is judged as the core does,
   * on what `make` makes of the settings with the source at `windows`. A reset, Undo and an action are no clicks.
   */
  function choose(next: Settings, make: (base: Settings) => Settings) {
    const before = state.settings.wallpaper;
    const base = structuredClone(state.settings);
    base.wallpaper.source = 'windows';
    const saysDrawn = make(base).wallpaper.source === 'drawn';
    commitSettings(next);
    if (saysDrawn && before.source === 'drawn' && JSON.stringify(before) === JSON.stringify(state.settings.wallpaper)) wallpapers.chosenAgain();
  }

  /** WowOS's own wallpapers (`src-tauri/src/wallpapers.rs`): the Wallpaper page is told of every change, in the Settings window only. */
  const wallpapers = startWallpapers({
    settings: () => state.settings.wallpaper,
    displays: () => state.displays,
    tell: (info) => emit('settings', WALLPAPER_CHANGED, { ...info, folder: choosing.folder }),
    theme: () => state.appearance.theme,
    setSource: (source) => {
      const next = structuredClone(state.settings);
      next.wallpaper.source = source;
      commitSettings(next);
    },
  });
  /** What only the Settings window may ask for: its page is the only one that has the words of a refusal. */
  const settingsOnly = (from: SurfaceName) => {
    if (from !== 'settings') throw new Error('settings only');
  };

  // A dock that hides itself. The rules are those of `crates/wowos-shell/src/dock_hide.rs`,
  // driven by what happens instead of by a clock.
  const pointer = { over: false, edge: false };
  /** Windows the Window menu's Zoom has made fill the screen. */
  const zoomed = new Set<number>();
  /** A wait that is running, as `Hider` of `dock_hide.rs` has them: when it began, how long it was asked to be, and its timer. */
  interface Wait {
    since: number;
    ms: number;
    timer: ReturnType<typeof setTimeout>;
  }
  /** The pointer has left a dock that is in view; and the pointer presses against the edge of a dock that is away. */
  let lingering: Wait | undefined;
  let pressing: Wait | undefined;
  /** Runs while the dock has something to say. */
  let saying: ReturnType<typeof setTimeout> | undefined;
  /** Runs while the dock is on its way to another edge. */
  let moving: ReturnType<typeof setTimeout> | undefined;

  function beginSaying() {
    clearTimeout(saying);
    saying = setTimeout(() => {
      saying = undefined;
      settleDock();
    }, SAYING_MS);
    settleDock();
  }

  /**
   * Another edge was chosen (`dock_follow.rs`): the dock slides out of sight, is put there, and comes out again. One that hides itself
   * is shown for a while, so that the person sees where it is now.
   */
  function moveDock() {
    moving ??= setTimeout(() => {
      moving = undefined;
      patch({ dockEdge: state.settings.dock.position });
      beginSaying();
    }, MOVE_MS);
    closePreviews();
    if (!state.dockHidden) patch({ dockHidden: true });
  }

  /** Starts a wait of `ms`, or goes on with the one that runs. A wait that has begun is judged by the length of this moment, so a change of it counts at once. */
  function keepWait(held: Wait | undefined, ms: number, done: () => void): Wait {
    if (held?.ms === ms) return held;
    if (held) clearTimeout(held.timer);
    const since = held?.since ?? Date.now();
    return { since, ms, timer: setTimeout(done, Math.max(0, ms - (Date.now() - since))) };
  }
  function endWait(held: Wait | undefined): undefined {
    if (held) clearTimeout(held.timer);
    return undefined;
  }

  /**
   * `Hide the dock: When covered` as the real core judges it (`pointer.rs`, `covered`): a window of the app in front that is not minimised lies over
   * the place the dock keeps for itself. Without a stage to say where the windows are, only one that fills the screen is known to.
   */
  function frontCovers(): boolean {
    if (!host) return state.front.maximized;
    const place = dockStrip();
    return state.front.windows.some((w) => {
      const r = w.minimized ? null : host.windowRect(w.id);
      return r !== null && r.x < place.x + place.width && place.x < r.x + r.width && r.y < place.y + place.height && place.y < r.y + r.height;
    });
  }

  function settleDock() {
    if (state.dockEdge !== state.settings.dock.position) return moveDock();
    const { autoHide: mode, showDelay, hideDelay } = state.settings.dock;
    const mayHide = mode === 'always' || (mode === 'covered' && frontCovers());
    const inFront = (['grid', 'overview'] as const).some((name) => overlays.get(name)?.wanted === true);
    const busy = panel?.from === 'dock' || previews?.content !== undefined || inFront || saying !== undefined;
    if (!mayHide || busy) {
      lingering = endWait(lingering);
      pressing = endWait(pressing);
      if (state.dockHidden) patch({ dockHidden: false });
    } else if (state.dockHidden) {
      // Away: only the edge brings it back, once the pointer has pressed against it for the time it is asked to. A pointer that leaves the edge
      // on the way starts the wait again.
      if (!pointer.edge) pressing = endWait(pressing);
      else if (showDelay === 0) {
        pressing = endWait(pressing);
        patch({ dockHidden: false });
      } else {
        pressing = keepWait(pressing, showDelay, () => {
          pressing = undefined;
          patch({ dockHidden: false });
        });
      }
    } else if (pointer.over || pointer.edge) {
      lingering = endWait(lingering);
    } else {
      lingering = keepWait(lingering, hideDelay, () => {
        lingering = undefined;
        patch({ dockHidden: true });
      });
    }
  }

  // The windows of an app at its icon in the dock, as the real core shows them (`src-tauri/src/previews.rs`): the dock says on
  // which icon the pointer rests, the previews' page draws the windows and says where their pictures go, and they are put away when
  // the pointer is on neither for a while. The core looks where it is all the time; the stage says so when it moves.
  let previews: { token: number; app: DockApp; windows: string; icon: Rect; pane: Pane; content?: Rect; over?: boolean } | undefined;
  let leaving: ReturnType<typeof setTimeout> | undefined;
  const screen = () => host?.screen() ?? SCREEN;
  /** The part of the stage that the dock and what opens from it may use: below the menu bar (`layout.rs`). */
  const area = (): Rect => {
    const { width, height } = screen();
    const top = state.settings.bar.height;
    return { x: 0, y: top, width, height: height - top };
  };
  /** What the dock keeps free for itself along its edge: the shelf and the space on both sides of it (`reserved_depth`). */
  function dockStrip(): Rect {
    const { x, y, width, height } = screen().dock;
    const depth = reservedDepth(dockGeometry(state.settings.dock));
    if (!isUpright(state.dockEdge)) return { x, y: y + height - depth, width, height: depth };
    return { x: state.dockEdge === 'left' ? x : x + width - depth, y, width: depth, height };
  }
  /** The most they may take up at an icon that is here, less what a panel keeps free (`panel-place.ts`). */
  function roomAt(icon: Rect) {
    const { x, y, width, height } = area();
    const across = (length: number) => length - EDGE * 2;
    const away = (length: number) => Math.max(0, length - GAP_ABOVE - EDGE);
    if (state.dockEdge === 'left') return { width: away(x + width - icon.x - icon.width), height: across(height) };
    if (state.dockEdge === 'right') return { width: away(icon.x - x), height: across(height) };
    return { width: across(width), height: away(icon.y - y) };
  }
  const seenOf = (app: DockApp) => JSON.stringify(app.windows.map(({ id, title, minimized }) => [id, title, minimized]));

  function sendPreviews() {
    if (!previews) return;
    const { app, icon } = previews;
    previews.windows = seenOf(app);
    previews.token = nextToken++;
    const show: PreviewsShow = {
      token: previews.token,
      app: app.id,
      name: app.name,
      icon: app.icon,
      windows: app.windows.map(({ id, title, minimized }) => {
        const [width, height] = WINDOW_SIZES[id % WINDOW_SIZES.length]!;
        return { id, title, minimized, width, height };
      }),
      more: 0,
      ...previews.pane,
      room: roomAt(icon),
    };
    emit('previews', 'previews://show', show);
  }

  function openPreviews(app: DockApp, icon: Rect) {
    if (previews?.app.id === app.id) return;
    clearTimeout(leaving);
    leaving = undefined;
    host?.showPreviews(null);
    previews = { token: 0, app, windows: '', icon, pane: restPane(state.settings, state.appearance) };
    sendPreviews();
  }

  function closePreviews() {
    if (!previews) return;
    previews = undefined;
    clearTimeout(leaving);
    leaving = undefined;
    host?.showPreviews(null);
    emit('previews', 'previews://hide', {});
    emit('dock', 'dock://previews', { id: null });
    settleDock();
  }

  /** The dock changed: the windows on show are brought up to date, and put away when the app has none any more. */
  function renewPreviews() {
    if (!previews) return;
    const app = findApp(previews.app.id);
    if (!app || app.windows.length === 0 || !state.settings.dock.previews) return closePreviews();
    previews.app = app;
    if (seenOf(app) !== previews.windows) sendPreviews();
  }

  // The file that is selected in File Explorer, large, as the real core shows it (`src-tauri/src/quick.rs`): the page is told what is
  // known of it at once, and the rest when it has been read. The window belongs in the middle of what windows may use. Search and the
  // newest files have theirs shown in the same way, and are told when it has gone.
  let selected = 0;
  /** `name`: that of a file which another one stands for. `lister`: the page that lists it, and the number of what it asked for last. */
  interface Quick {
    token: number;
    at: number;
    itself: boolean;
    name?: string;
    lister?: { page: SurfaceName; ask: number };
    /** The pane it was opened with: it keeps it from one file to the next, and whatever is changed while it is open. */
    pane: Pane;
    shown: boolean;
  }
  let quick: Quick | undefined;
  /** How often one was put away, by which the end of a goodbye knows whether it was the last. */
  let putAway = 0;
  let reading: ReturnType<typeof setTimeout> | undefined;
  const windowArea = () => host?.workArea() ?? { ...area(), height: SCREEN.dock.y - state.settings.bar.height };

  function showQuick(at: number, itself: boolean, name?: string, lister?: Quick['lister']) {
    clearTimeout(reading);
    const { width, height } = windowArea();
    const pane = quick?.pane ?? restPane(state.settings, state.appearance);
    const [first, later] = mockFound(at, pane.scheme, itself, name);
    const send = (found: typeof first) => {
      quick = { token: nextToken++, at, itself, name, lister, pane, shown: quick?.shown ?? false };
      emit('quick', 'quick://show', { ...found!, ...pane, token: quick.token, room: { width, height } } satisfies QuickShow);
    };
    send(first);
    if (later) reading = setTimeout(() => send(later), READ_MS);
  }

  /** `page`: only if it is one that this page has opened. */
  function closeQuick(page?: SurfaceName) {
    if (!quick || (page && quick.lister?.page !== page)) return;
    clearTimeout(reading);
    const { lister, shown } = quick;
    quick = undefined;
    const mine = ++putAway;
    const hide = () => {
      // Another one has been opened since: the window is that one's.
      if (quick || putAway !== mine) return;
      host?.showQuick(null);
      emit('quick', 'quick://hide', {});
    };
    if (shown) sayGoodbye(() => emit('quick', 'quick://leave', {}), hide);
    else hide();
    if (lister) emit(lister.page, 'quick://closed', lister.ask);
  }

  // The App Switcher, as the real core has it (`src-tauri/src/switcher.rs`): the page is told the apps and the choice, draws, and says how large it is;
  // the core keeps the choice and moves it as the keys come, and letting go of Alt goes to the app that is chosen. The stage has no Alt+Tab to give it, so
  // `switcherKey` stands for the keys. A page opened on its own shows it at once, with `?apps=` apps (7 if none is said) and the choice on `?at=`.
  interface SwitcherOpen {
    token: number;
    apps: SwitcherItem[];
    at: number;
    pane: Pane;
  }
  let switcher: SwitcherOpen | undefined;
  const addressed = (name: string) => (typeof location === 'undefined' ? null : new URLSearchParams(location.search).get(name));

  // The taskbar in the three starts (`mock/taskbar.ts`): a page is opened on one with `?mode=beside|full|safe` (`full` if none), and on what the next
  // try is refused for with `?refuse=`. Keep is the one way that `general.inPlace` is made yes.
  const taskbar = startTaskbar({
    mode: () => modeAsked(addressed('mode')),
    refusal: () => refusalAsked(addressed('refuse')),
    settings: () => state.settings.general,
    keepInPlace: () => {
      const next = structuredClone(state.settings);
      next.general.inPlace = true;
      commitSettings(next);
    },
    changed: () => emit('*', 'info://changed', null),
  });

  /** The running apps, the one used last first, those that are all put away last: `order` in `switcher.rs` of `wowos-shell`. */
  function switcherApps(): SwitcherItem[] {
    const running = apps().filter((app) => app.windows.length > 0);
    // One that was never in front comes after those that were, in the order of the dock.
    const rank = (app: DockApp) => (lastInFront.includes(app.id) ? lastInFront.indexOf(app.id) : lastInFront.length);
    const away = (app: DockApp) => app.windows.every((w) => w.minimized);
    return running
      .map((app, order) => ({ app, order }))
      .sort((a, b) => Number(away(a.app)) - Number(away(b.app)) || rank(a.app) - rank(b.app) || a.order - b.order)
      .map(({ app }) => ({ id: app.id, name: app.name, icon: app.icon, attention: app.attention, minimized: away(app) }));
  }

  /** `?apps=7`: that many made-up apps instead of the dock's running ones, and `?names=long` for a name as long as untidy computers have. */
  const madeUp = (): SwitcherItem[] | undefined => {
    const count = Number(addressed('apps'));
    return addressed('apps') === null || !Number.isFinite(count)
      ? undefined
      : mockSwitcherApps(count, addressed('names') === 'long', Number(addressed('long') ?? 1));
  };

  function beginSwitcher(back: boolean, made?: SwitcherItem[]) {
    const items = made ?? switcherApps();
    // Of made-up apps the first is in front, unless it is the only one: so a sheet with one app can be seen too.
    const inFront = made ? made.length > 1 : items[0]?.id === state.front.appId;
    // Nowhere to go: no app, or only the one that is in front.
    if (items.length <= Number(inFront)) return;
    // With none of them in front there is none to step on from: Tab chooses the first and Shift+Tab the last (`Cursor` in `wowos-shell`).
    const at = inFront ? moveOn(items.length, 0, back, false) : back ? items.length - 1 : 0;
    const pane = restPane(state.settings, state.appearance);
    switcher = { token: nextToken++, apps: items, at, pane };
    const room = { width: Math.floor(SCREEN.width * 0.9), height: SCREEN.height };
    const show: SwitcherShow = { ...pane, token: switcher.token, apps: items, selected: switcher.at, room };
    emit('switcher', 'switcher://show', show);
  }

  function moveSwitcher(at: number) {
    if (!switcher) return;
    switcher.at = at;
    emit('switcher', 'switcher://move', { selected: at });
  }

  function endSwitcher(go: boolean) {
    const open = switcher;
    if (!open) return;
    switcher = undefined;
    host?.showSwitcher?.(null);
    emit('switcher', 'switcher://hide', {});
    const target = go ? open.apps[open.at] : undefined;
    const app = target && findApp(target.id);
    if (app) focus(app);
  }

  // A file dragged over the dock, as the real core has it (`src-tauri/src/drops.rs`): the page is asked, by number, which item is
  // under it, and what that item does with it is decided here. Where the dock is not solid the file is not over it. For a folder the
  // page may name a place between the kept folders instead.
  let solid: Rect[] = [];
  let asked = 0;
  let fileOn = false;
  let folderOn: string | undefined;
  interface Aim {
    ask: number;
    id: string | null;
    place: { before: string | null } | null;
  }
  let aim: Aim | null = null;
  let answered: (() => void) | undefined;
  const isSolid = (x: number, y: number) => solid.some((r) => x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height);

  function fateOn(at: Aim | null): FileFate {
    if (at?.place) return folderOn !== undefined && foldersWith(mockFolder(folderOn), at.place.before) ? 'kept' : 'nothing';
    const id = at?.id ?? null;
    if (id === 'downloads' || id === 'bin' || keptFolders().some((folder) => folder.id === id)) return 'moved';
    const app = id === null ? undefined : findApp(id);
    // Nothing opens a folder that is dropped on it here.
    return folderOn === undefined && app && app.id !== FILE_MANAGER && !GIVEN_NO_FILES.includes(app.id) ? 'opened' : 'nothing';
  }

  function endFile() {
    fileOn = false;
    folderOn = undefined;
    aim = null;
    host?.fileWords('');
  }

  /** The folders that the person keeps in the dock. */
  const keptFolders = () => state.dock.filter((i): i is DockSpecial => i.kind === 'folder');

  /** Those with this one in front of `before`, or behind them all; null when that would be too many (`folders::with`). */
  function foldersWith(folder: DockSpecial, before: string | null): DockSpecial[] | null {
    const all = [...keptFolders(), folder];
    const ids = movePin(folderIds(state.dock), folder.id, before);
    return ids.length > Math.max(MOST_FOLDERS, all.length - 1) ? null : ids.map((id) => all.find((f) => f.id === id)!);
  }

  /** Keeps these folders in the dock, behind the separator. The same ones in the same order are no change (`Shared::change_folders`). */
  function keepFolders(next: DockSpecial[] | null) {
    if (!next || next.map((f) => f.id).join() === folderIds(state.dock).join()) return;
    const others = state.dock.filter((i) => i.kind !== 'folder');
    const at = others.findIndex((i) => i.kind === 'separator') + 1;
    patch({ dock: [...others.slice(0, at), ...next, ...others.slice(at)] });
  }

  const apps = () => state.dock.filter((i): i is DockApp => i.kind === 'app');
  const findApp = (id: string) => apps().find((a) => a.id === id);
  /** An app the dock knows: in the dock now, or installed (`Shared::knows_app`). The core turns down every other id. */
  const knowsApp = (id: string) => findApp(id) !== undefined || mockInstalled().some((entry) => entry.id === id);

  /**
   * When each running app first had a window, numbered as the tracker does (`seq` in `tracker.rs`): the apps that are
   * not pinned are listed in this order, and an app that quits and comes back is last. Kept up to date by `patch`,
   * which every change of what is running goes through.
   */
  const firstSeen = new Map<string, number>();
  let seen = 0;
  function noteSeen() {
    for (const a of apps()) {
      if (!a.running) firstSeen.delete(a.id);
      else if (!firstSeen.has(a.id)) firstSeen.set(a.id, ++seen);
    }
  }

  /**
   * Puts the dock's apps in the order the real core builds them (`dock_model.rs`): after the App
   * Grid, the pinned apps in the order of the pins, then the other running apps in the order they first appeared.
   */
  function arrangeDock() {
    const first = state.dock.findIndex((i) => i.kind === 'grid') + 1;
    let end = first;
    while (end < state.dock.length && state.dock[end]!.kind === 'app') end++;
    const region = state.dock.slice(first, end) as DockApp[];
    const pins = state.settings.dock.pins;
    const pinned = region.filter((a) => a.pinned).sort((a, b) => pins.indexOf(a.id) - pins.indexOf(b.id));
    const seq = (a: DockApp) => firstSeen.get(a.id) ?? Number.MAX_SAFE_INTEGER;
    const loose = region.filter((a) => !a.pinned).sort((a, b) => seq(a) - seq(b));
    state.dock = [...state.dock.slice(0, first), ...pinned, ...loose, ...state.dock.slice(end)];
  }

  /**
   * The pins changed: the apps are pinned exactly when their id is in the list (as in the core, where the list is
   * the only truth), an app that is neither pinned nor running leaves, the rest are put in order, and everyone is told.
   */
  function pinsChanged() {
    const pins = state.settings.dock.pins;
    for (const a of apps()) if (a.id !== FILE_MANAGER) a.pinned = pins.includes(a.id);
    // Every pin is shown, installed or not (`dock::dock` describes one it has no running app for); the file manager's and the dock's
    // own ids are not shown, and stay in the list.
    const first = state.dock.findIndex((i) => i.kind === 'grid') + 1;
    for (const pin of pins) if (!refusesToMove(pin) && !findApp(pin)) state.dock.splice(first, 0, pinnedEntry(pin));
    dropLeavers();
    arrangeDock();
    patch({ dock: [...state.dock], settings: structuredClone(state.settings) });
  }

  /** An app that is neither pinned nor running leaves the dock, and the file manager without a window gives its place back to `files`. */
  function dropLeavers() {
    state.dock = state.dock.filter((i) => i.kind !== 'app' || i.id === FILE_MANAGER || i.pinned || i.running);
    const at = state.dock.findIndex((i) => i.kind === 'app' && i.id === FILE_MANAGER);
    const manager = state.dock[at];
    if (manager?.kind === 'app' && !(manager.running && manager.windows.length > 0)) {
      state.dock[at] = { kind: 'files', id: 'files', name: manager.name, icon: manager.icon };
    }
  }

  /** While the file manager has a window, the first place of the dock is that app, named "Files" and pinned there (`dock_model::dock`). */
  function openFileManager() {
    const slot = state.dock[0];
    if (slot?.kind === 'files') {
      const window = { id: newWindowId(), title: slot.name, minimized: false, focused: false };
      state.dock[0] = { ...mockApp(FILE_MANAGER, true, []), name: slot.name, icon: slot.icon, running: true, windows: [window] };
    }
    focus(findApp(FILE_MANAGER));
  }

  /** The dock's entry for a pin that no app is running for. An installed app has its own name; any other pin is named by its id. */
  function pinnedEntry(id: string): DockApp {
    const entry = mockApp(id, true);
    const installed = mockInstalled().find((app) => app.id === id);
    if (installed) entry.name = installed.name;
    return entry;
  }

  /**
   * Keeps `next` as the list of pins, unless it is the list that is there: then nothing is written and nobody is told
   * (`Shared::change_pins`). The dock is built from the pins, so an app the dock had no entry for is shown from then on.
   */
  function writePins(next: string[]) {
    const pins = state.settings.dock.pins;
    if (next.length === pins.length && next.every((pin, i) => pin === pins[i])) return;
    state.settings.dock.pins = next;
    pinsChanged();
  }

  function focus(app: DockApp | undefined, windowId?: number) {
    for (const a of apps()) for (const w of a.windows) w.focused = false;
    if (!app || app.windows.length === 0) {
      patch({ front: { ...desktopFront }, dock: [...state.dock] });
      return;
    }
    const win = app.windows.find((w) => w.id === windowId) ?? app.windows.find((w) => !w.minimized) ?? app.windows[0]!;
    win.minimized = false;
    win.focused = true;
    app.attention = false;
    patch({
      dock: [...state.dock],
      front: {
        appId: app.id,
        name: app.name,
        icon: app.icon,
        windowId: win.id,
        windowTitle: win.title,
        maximized: zoomed.has(win.id),
        fullscreen: false,
        elevated: false,
        windows: app.windows.map((w) => ({ ...w })),
      },
    });
  }

  function focusNext() {
    const next = apps().find((a) => a.windows.some((w) => !w.minimized));
    focus(next);
  }

  /**
   * `replaced`: another panel takes its place at once. The window then stays up and its page goes on, and only who opened the old one is told, as in
   * `Panels::open`.
   */
  function closePanel(value: string | null, replaced = false) {
    if (!panel) return;
    const closed: PanelClosed = { token: panel.token, value };
    const { from: opener, token, shown, kind } = panel;
    panel = undefined;
    newest = undefined;
    closeQuick('panel');
    const hide = () => {
      // Another one has been asked for since: the window is that one's.
      if (lastPanel !== token) return;
      host?.hidePanel();
      emit('panel', 'panel://hide', {});
    };
    if (shown && !replaced) sayGoodbye(() => emit('panel', 'panel://leave', token), hide);
    else if (!replaced) hide();
    // The apps that have sound, and the load of the computer, are read only while the hub shows them. Its page knows by now that it has been closed.
    if (kind === 'hub') watchLoad(false);
    if (kind === 'hub' && state.status.sound) patch({ status: { ...state.status, sound: null } });
    emit(opener, 'panel://closed', closed);
    settleDock();
  }

  // What the Control Hub changes.
  const setStatus = (change: Partial<ShellState['status']>) => patch({ status: { ...state.status, ...change } });
  /** The stand-in's sound: read only while the hub shows it, and as it was left the last time. */
  let outputs = mockOutputs();
  let sounds = mockSounds();
  const showSound = () => {
    const output = outputs.find((one) => one.current) ?? null;
    setStatus({ output, sound: state.status.sound && { outputs, apps: sounds } });
  };
  const setApp = (id: unknown, change: { level?: number; muted?: boolean }) => {
    sounds = sounds.map((app) => (app.id === id ? { ...app, ...change } : app));
    showSound();
  };
  /** The radios that are being switched. */
  const switching = new Set<unknown>();
  /** The load is read once a tick while the hub looks (`WatchLoad`), and at once when it starts; the first reading has no processor. */
  let loading: ReturnType<typeof setInterval> | undefined;
  function watchLoad(on: boolean) {
    clearInterval(loading);
    loading = undefined;
    if (!on || !mockCanReadLoad()) {
      if (state.status.load !== null) setStatus({ load: null });
      return;
    }
    let reading = 0;
    setStatus({ load: mockLoad(reading) });
    loading = setInterval(() => setStatus({ load: mockLoad(++reading) }), LOAD_MS);
  }

  // The view of all windows, as the real core has it (`src-tauri/src/overview.rs`): the page lays the windows out and says where their
  // pictures go, and those glide there and back. The stage draws them in Windows' place.
  let overview:
    | { token: number; only: string | null; stage: 'coming' | 'there' | 'leaving'; seen: string; ids: number[]; places: Map<number, Rect>; back?: ReturnType<typeof setTimeout> }
    | undefined;
  /** The app whose windows alone are shown. */
  let onlyOf: string | null = null;
  /** One in five windows has no picture, as in the previews. */
  const hasPicture = (id: number) => WINDOW_SIZES[id % WINDOW_SIZES.length]![0] > 0;
  const windowRect = (id: number): Rect =>
    host?.windowRect(id) ?? { x: 60 + ((id * 137) % 500), y: 60 + ((id * 71) % 200), width: (WINDOW_SIZES[id % WINDOW_SIZES.length]![0] || 700) * 0.7, height: (WINDOW_SIZES[id % WINDOW_SIZES.length]![1] || 500) * 0.7 };

  /** What the page is told: the windows it has already keep their order, and new ones come before them. */
  function overviewShow(): OverviewShow {
    const view = overview!;
    const all = apps()
      .filter((app) => view.only === null || app.id === view.only)
      .flatMap((app) => app.windows.map((w) => ({ id: w.id, title: w.title, name: app.name, icon: app.icon, minimized: w.minimized, rect: windowRect(w.id), picture: hasPicture(w.id), focused: w.focused })));
    const place = (id: number) => view.ids.indexOf(id);
    all.sort((a, b) => place(a.id) - place(b.id) || Number(b.focused) - Number(a.focused));
    view.ids = all.map(({ id }) => id);
    view.token = nextToken++;
    view.seen = JSON.stringify(all.map(({ id, title, minimized }) => [id, title, minimized]));
    const windows = all.map(({ focused: _, ...window }) => window);
    return { token: view.token, app: view.only === null ? null : (findApp(view.only)?.name ?? null), desktop: host?.workArea() ?? null, windows };
  }

  function renewOverview() {
    if (overview?.stage !== 'there') return;
    const before = overview.seen;
    const show = overviewShow();
    if (overview.seen !== before) emit('overview', 'overview://windows', show);
  }

  /** Draws the pictures over their windows (`home`), or in their places. */
  function drawOverview(home: boolean, lasts: number, chosen = 0) {
    if (!overview || !host) return;
    const { places } = overview;
    const all = apps().flatMap((app) => app.windows);
    const pictures = [...overview.ids].reverse().flatMap((id) => {
      const [window, place] = [all.find((w) => w.id === id), places.get(id)];
      if (!window || !place || !hasPicture(id)) return [];
      const back = home && (!window.minimized || id === chosen);
      return [{ id, home: windowRect(id), place: back ? windowRect(id) : place, strength: window.minimized && !back ? (home ? 0 : 0.59) : 1 }];
    });
    host.showOverview({ pictures, desktop: { rect: host.workArea(), strength: home ? 1 : 0 }, lasts });
  }

  /** Lets the windows glide back, then puts the view away. False when it is not on the stage. */
  function leaveOverview(chosen = 0): boolean {
    if (overview?.stage === 'leaving') return true;
    if (overview?.stage !== 'there') return false;
    overview.stage = 'leaving';
    emit('overview', 'overview://leave', {});
    drawOverview(true, OVERVIEW_MS.leave, chosen);
    overview.back = setTimeout(() => closeSurface('overview'), OVERVIEW_MS.leave);
    return true;
  }

  // Search, the App Grid and that view open in the same three steps as in the real shell: asked for, drawn,
  // shown. See `src-tauri/src/overlays.rs`.
  // `opened`: how often it has been asked for, by which the end of a goodbye knows that it has been asked for again.
  const overlays = new Map<SurfaceName, { loaded: boolean; wanted: boolean; shown: boolean; opened: number }>();
  const overlayOf = (name: SurfaceName) => {
    let o = overlays.get(name);
    if (!o) overlays.set(name, (o = { loaded: false, wanted: false, shown: false, opened: 0 }));
    return o;
  };
  function beginSurface(name: SurfaceName) {
    const pane = overlayPane(name, state.settings, state.appearance);
    // A solid pane has no picture behind it, and an App Grid with a plain background has none either.
    const plain = name === 'grid' && state.settings.appGrid.background === 'plain';
    const show: SurfaceShow = { ...pane, backdrop: pane.step === 'solid' || plain ? null : (host?.backdropFor(name, pane) ?? null) };
    if (name === 'overview') {
      clearTimeout(overview?.back);
      overview = { token: 0, only: onlyOf, stage: 'coming', seen: '', ids: [], places: new Map() };
      show.overview = overviewShow();
    }
    if (name === 'grid') {
      show.dock = dockStrip();
      show.at = gridAt;
    }
    if (name === 'search') {
      show.used = state.settings.search.learn ? used.slice(0, MOST_USED_SHOWN).map(({ what, weight }) => ({ what, weight })) : [];
      // The strip of the dock from the corner of Search's window, as the core says it (`dock_strip`), for a list that ends above the dock.
      const { width, height } = screen();
      const window = searchBox({ x: 0, y: 0, width, height }, 1, state.settings.bar.height, state.settings.search).window;
      const strip = dockStrip();
      show.dock = { x: strip.x - window.x, y: strip.y - window.y, width: strip.width, height: strip.height };
    }
    emit(name, 'surface://show', show);
  }

  function closeSurface(name: SurfaceName, fades = false) {
    if (name === 'settings') {
      settingsUp = false;
      settingsWord = null;
      host?.closeSurface(name);
      return;
    }
    if (name === 'search') {
      kept = undefined;
      wanted = undefined;
      closeQuick('search');
    }
    if (name === 'overview') {
      clearTimeout(overview?.back);
      overview = undefined;
      host?.showOverview(null);
    }
    const o = overlayOf(name);
    const { opened, wanted: asked } = o;
    o.wanted = false;
    const hide = () => {
      if (o.opened !== opened) return;
      host?.closeSurface(name);
      emit(name, 'surface://hide', {});
    };
    if (!o.shown) {
      // Taken back before it appeared. It can still be on the stage from the time before, whose goodbye has no end any more (`tell_to_hide`).
      if (asked) hide();
      return;
    }
    o.shown = false;
    if (fades) sayGoodbye(() => emit(name, 'surface://leave', {}), hide);
    else hide();
  }

  /** The person leaves it: the windows in the view of all windows glide back first, and the others fade. */
  function leaveSurface(name: SurfaceName) {
    if (name !== 'overview') closeSurface(name, true);
    else if (!leaveOverview()) closeSurface(name);
  }

  function leaveOverlays() {
    for (const name of overlays.keys()) leaveSurface(name);
  }

  function toggleSurface(name: SurfaceName, only: string | null = null) {
    closePreviews();
    // It takes the keyboard, and what is selected in File Explorer is not looked at any more.
    closeQuick();
    if (name === 'settings') {
      leaveOverlays();
      closePanel(null);
      host?.openSurface(name);
      return;
    }
    if (name !== 'search' && name !== 'grid' && name !== 'overview') throw new Error(`unknown surface: ${name}`);
    if (name === 'overview') {
      const same = onlyOf === only;
      onlyOf = only;
      if (!same && overview?.stage === 'there') {
        // It stays, with other windows.
        overview.only = only;
        renewOverview();
        return;
      }
    }
    const o = overlayOf(name);
    if (o.shown || o.wanted) {
      leaveSurface(name);
      return;
    }
    closePanel(null);
    for (const other of overlays.keys()) if (other !== name) closeSurface(other);
    o.wanted = true;
    o.opened++;
    host?.openSurface(name);
    if (o.loaded) beginSurface(name);
  }

  /** Starts an app that is not running; `files`: to open what was dropped on it. */
  function startApp(app: DockApp, files: boolean) {
    if (app.launching) return;
    app.launching = true;
    patch({ dock: [...state.dock] });
    setTimeout(() => {
      app.launching = false;
      if (app.id === UNSTARTABLE_APP) {
        // The real core says so, because Windows shows nothing when a start fails (`dock://start-failed`).
        patch({ dock: [...state.dock] });
        beginSaying();
        emit('dock', 'dock://start-failed', { id: app.id, name: app.name, files });
        return;
      }
      app.running = true;
      app.windows = [{ id: newWindowId(), title: app.name, minimized: false, focused: false }];
      focus(app);
    }, 1400);
  }

  /** Whether the stand-in has a folder of pictures to switch to. */
  const hasFolder = () => choosing.folder !== null;

  /** What a command that has the person choose answers when they do not: nothing was chosen, or a window of the kind is open already. */
  const answerOf = (answer: 'cancel' | 'busy'): ChooseDone => {
    if (answer === 'busy') throw new Error('busy');
    return { did: 'cancelled' };
  };

  /** Whether Search may keep this as something it is used to open: a known app, one of the dock's places, a page of Windows' settings, a few actions. */
  const learnable = (what: string): boolean => {
    if (what === '' || what.length > 200 || /\p{Cc}/u.test(what)) return false;
    const [kind, ...rest] = what.split(':');
    const id = rest.join(':');
    if (kind === 'app') return id !== '' && (mockInstalled().some((app) => app.id === id) || state.dock.some((item) => item.id === id));
    if (kind === 'item') return LEARNED_PLACES.includes(id);
    if (kind === 'setting') return /^ms-settings:[A-Za-z0-9_.-]+$/.test(id);
    return kind === 'action' && LEARNED_ACTIONS.includes(id);
  };

  /** What the pane beside Search's list is told of a file (`peek::look`): what Quick Preview shows without opening it, and nothing of one on a server. */
  function peekOf(item: MockItem, set: number, row: number): Peek {
    const nothing: Peek = { typeName: '', size: null, modified: null, items: null, pixels: null, here: false, text: null, more: false, picture: null, app: null };
    if (item.folder.startsWith('\\\\')) return nothing;
    const found = mockFound(mockLike(item.name, item.isFolder === true), state.appearance.theme, false, item.name).at(-1)!;
    const peek: Peek = {
      ...nothing,
      typeName: found.typeName,
      size: found.size,
      modified: found.modified,
      items: found.items,
      here: found.here,
    };
    if (!found.here) return peek;
    if (found.kind === 'text') {
      [peek.text, peek.more] = [found.text, found.more];
    } else if (found.kind !== 'folder') {
      // Windows' picture of it, asked for by a word that means something only while Search is shown (`file:` and sixteen digits, as `icons.ts` reads them).
      const { width, height } = found.picture ?? { width: 100, height: 100 };
      const part = (side: number) => Math.max(1, Math.round((side / Math.max(width, height)) * 100)).toString(16).padStart(2, '0');
      peek.picture = `file:${part(width)}${part(height)}${(set * 4096 + row + 1).toString(16).padStart(12, '0')}`;
      if (found.kind === 'picture') peek.pixels = found.pixels;
    }
    if (item.isFolder !== true && item.runs !== true) peek.app = found.app;
    return peek;
  }

  const commands: Record<string, (args: Record<string, unknown>, from: SurfaceName) => unknown> = {
    get_state: () => state,

    // Asked for by name (Search, the App Grid, a menu) an app comes forward, also when it is in front. `click` is a click on its
    // icon in the dock, which steps to the next window or minimises the only one when the app is in front to the eye (`forward`).
    activate_app: ({ id, click }) => {
      const app = findApp(String(id));
      if (!app && id === FILE_MANAGER) return openFileManager();
      if (!app) {
        console.info('[mock] open app', id);
        return;
      }
      if (!app.running) {
        startApp(app, false);
        return;
      }
      const seen = app.windows.findIndex((w) => w.focused && !w.minimized);
      if (seen >= 0 && click === true && app.windows.length > 1) {
        focus(app, app.windows[(seen + 1) % app.windows.length]!.id);
      } else if (seen >= 0 && click === true && state.settings.dock.minimizeOnClick) {
        app.windows[seen]!.minimized = true;
        focusNext();
      } else {
        focus(app, app.windows[seen]?.id);
      }
    },

    activate_window: ({ id }) => {
      const app = apps().find((a) => a.windows.some((w) => w.id === id));
      focus(app, Number(id));
    },

    minimize_window: ({ id }) => {
      for (const a of apps()) for (const w of a.windows) if (w.id === id) w.minimized = true;
      focusNext();
    },

    close_window: ({ id }) => {
      for (const a of apps()) {
        a.windows = a.windows.filter((w) => w.id !== id);
        if (a.windows.length === 0) a.running = false;
      }
      dropLeavers();
      focusNext();
    },

    // The real core asks first, in a window of its own, with the page's words (`words`), and refuses to
    // ask without them. The stand-in takes the answer to be yes.
    quit_app: ({ id, force, words }) => {
      if (force) {
        const w = words as Partial<Record<'title' | 'question' | 'shared', unknown>> | null | undefined;
        if (typeof w?.title !== 'string' || typeof w.question !== 'string' || typeof w.shared !== 'string') {
          throw new Error('Force Quit needs its question');
        }
        console.info('[mock] force quit asked:', w.question);
      }
      const app = findApp(String(id));
      if (!app) return;
      app.windows = [];
      app.running = false;
      dropLeavers();
      focusNext();
    },

    hide_app: ({ id }) => {
      const app = findApp(String(id));
      if (!app) return;
      for (const w of app.windows) w.minimized = true;
      focusNext();
    },

    // With no app to keep (the desktop is in front, or the app is not running) the real core hides nothing: the app to keep has
    // to be among the running ones (`others_to_hide`), so a pinned app that is not running keeps nothing and hides nothing.
    hide_others: ({ id }) => {
      const keep = id == null ? undefined : apps().find((a) => a.id === String(id) && a.running);
      if (!keep) return;
      for (const a of apps()) if (a.id !== keep.id) for (const w of a.windows) w.minimized = true;
      focus(keep);
    },

    launch_app: ({ id }) => {
      const app = findApp(String(id));
      if (!app) return;
      app.running = true;
      const win = { id: newWindowId(), title: app.name, minimized: false, focused: false };
      app.windows = [...app.windows, win];
      focus(app, win.id);
    },

    // These act on real windows, which the preview does not have.
    toggle_topmost: ({ id }) => console.info('[mock] keep on top', id),
    arrange_window: ({ id, how }) => {
      if (how !== 'zoom') {
        console.info('[mock] arrange', id, how);
        return;
      }
      const window = Number(id);
      if (!zoomed.delete(window)) zoomed.add(window);
      if (state.front.windowId === window) patch({ front: { ...state.front, maximized: zoomed.has(window) } });
    },
    send_keys: ({ chord }) => console.info('[mock] keys', chord),

    // Pinning is refused for the same ids as a move, and for an id the dock does not know; unpinning never is, so that a bad
    // pin can always be taken away, also one the dock does not show. Pinning puts the app last among the pins (`pins_after_move`
    // with nothing to go before), and a pin or an unpin that changes nothing writes and tells nobody.
    pin_app: ({ id, pinned }) => {
      const key = String(id ?? '');
      const pins = state.settings.dock.pins;
      if (pinned && refusesToMove(key)) throw new Error(`${JSON.stringify(id)} cannot be moved in the dock`);
      if (pinned && !knowsApp(key)) throw new Error(`${JSON.stringify(id)} is not an app the dock knows`);
      writePins(pinned ? movePin(pins, key, null) : pins.filter((pin) => pin !== key));
    },

    // Dragging an icon in the dock. See `move_dock_app` and `dock_model::reorder` in the core: an empty id, one of the
    // dock's own items or the file manager is refused, and a move that changes nothing writes and answers nothing.
    move_dock_app: ({ id, before }) => {
      const key = String(id ?? '');
      if (refusesToMove(key)) throw new Error(`${JSON.stringify(key)} cannot be moved in the dock`);
      if (!knowsApp(key)) throw new Error(`${JSON.stringify(key)} is not an app the dock knows`);
      writePins(movePin(state.settings.dock.pins, key, before == null ? null : String(before)));
    },

    // The window for choosing a folder is Windows' own, so here the next of a few is chosen.
    add_dock_folder: () => {
      const name = MOCK_FOLDERS.find((folder) => !keptFolders().some((f) => f.name === folder));
      if (name !== undefined) keepFolders(foldersWith(mockFolder(name), null));
    },
    move_dock_folder: ({ id, before }) => {
      const folder = keptFolders().find((f) => f.id === id);
      if (folder) keepFolders(foldersWith(folder, before == null ? null : String(before)));
    },
    remove_dock_folder: ({ id }) => keepFolders(keptFolders().filter((folder) => folder.id !== id)),

    open_item: ({ id }) => {
      if (id === 'grid') toggleSurface('grid');
      else if (id === 'files') openFileManager();
      else console.info('[mock] open', id);
    },

    run_action: ({ id: asked }) => {
      const id = String(asked);
      if (id === 'toggle-theme') {
        const theme = state.appearance.theme === 'dark' ? 'light' : 'dark';
        // The strips follow the theme only while one of them is solid.
        patch({ appearance: { ...state.appearance, theme } });
        host?.themeChanged();
      } else if (id === 'open-settings' || id === 'about' || id === 'shortcuts' || id.startsWith(SETTINGS_WAY)) {
        toggleSurface('settings');
        const section = id === 'open-settings' ? 'general' : id.startsWith(SETTINGS_WAY) ? sectionWord(id.slice(SETTINGS_WAY.length)) : id;
        tellSettings(section);
      } else if (id === 'next-wallpaper') {
        // Another One writes a new seed, and does nothing while WowOS does not draw the wallpaper.
        if (state.settings.wallpaper.source !== 'drawn') return;
        const next = structuredClone(state.settings);
        next.wallpaper.seed = nextSeed(next.wallpaper.seed);
        commitSettings(next);
      } else if (id === 'show-taskbar' || id === 'hide-taskbar') {
        // The logo menu's way to the taskbar, for now, and away from it again, for good (`commands::act`).
        const mode = modeAsked(addressed('mode'));
        if (id === 'show-taskbar') return taskbar.showForNow();
        if (mode === 'full') {
          const next = structuredClone(state.settings);
          next.general.hideTaskbar = true;
          commitSettings(next);
        } else if (mode === 'safe' || !state.settings.general.inPlace) throw new Error('beside the taskbar it is hidden in Settings, by a trial (start_taskbar_trial)');
        taskbar.followSettings();
      } else if (id === 'open-grid') {
        toggleSurface('grid');
      } else if (id === 'open-search') {
        toggleSurface('search');
      } else if (id === 'open-overview') {
        toggleSurface('overview');
      } else if (id === 'open-app-overview') {
        toggleSurface('overview', state.front.appId);
      } else if (id === 'open-hub' || id === 'open-today') {
        // The bar opens its own panels, so that they sit under its buttons: the core only tells it which (`act` in `commands.rs`).
        emit('bar', 'bar://open-panel', id === 'open-hub' ? 'hub' : 'today');
      } else {
        console.info('[mock] action', id);
      }
    },

    // The change is made on a copy and judged there, as `settings::apply` and the gate in `set_setting` do, and nothing is changed when it
    // is refused (`mock/settings.ts`). Refused: a name that is no setting, a group, a value that the setting does not take, a different list
    // of pins (the dock's apps change through `pin_app` and `move_dock_app`, which check what they are asked to pin) and a chord that cannot
    // open Search. The same list of pins is fine and changes nothing.
    set_setting: ({ path, value }) => {
      const next = structuredClone(state.settings);
      applySetting(next, String(path), value);
      if (pinsDiffer(state.settings, next)) throw new Error(PINS_REFUSED);
      if (takesPlace(state.settings, next)) throw new Error(IN_PLACE_REFUSED);
      // The pictures of a folder are there only after one was chosen (`choose_pictures`).
      withoutFolder(state.settings, next, hasFolder);
      choose(next, (base) => (applySetting(base, String(path), value), base));
    },

    // Several settings at once: all or none, the first refusal is the answer, and the pages hear of it once. With `undo: 'style'` the batch is kept
    // for one Undo, and looks that are tried one after the other count as one (`journal::record`); without it nothing is kept.
    change_settings: ({ changes, undo }) => {
      const what = whatOfWord(undo);
      const trial = judgeBatch(state.settings, changes);
      withoutFolder(state.settings, trial, hasFolder);
      const names = (changes as { path: string }[]).map((change) => change.path);
      const kept = what === null ? journal : record(state.settings, trial, what, names, journal);
      const before = state.settings.wallpaper;
      const base = structuredClone(state.settings);
      base.wallpaper.source = 'windows';
      const saysDrawn = judgeBatch(base, changes).wallpaper.source === 'drawn';
      commitSettings(trial, kept);
      if (saysDrawn && before.source === 'drawn' && JSON.stringify(before) === JSON.stringify(state.settings.wallpaper)) wallpapers.chosenAgain();
    },

    // The three commands that have the person choose in Windows' own window, for the Settings window only. The stand-in has no window: `choosing`
    // says what the person does, and a settings file is text kept in memory. Cancelled changes nothing; `busy` is a window of the kind that
    // is open already. No path is told, only what came of it.
    save_settings_file: (_args, from): ChooseDone => {
      settingsOnly(from);
      if (choosing.answer !== 'choose') return answerOf(choosing.answer);
      choosing.file = fileText(state.settings);
      return { did: 'saved' };
    },
    load_settings_file: (_args, from): ChooseDone => {
      settingsOnly(from);
      if (choosing.answer !== 'choose') return answerOf(choosing.answer);
      if (choosing.file === null) throw new Error('failed');
      const taken = takeFile(state.settings, parseFile(choosing.file));
      const kept = record(state.settings, taken.settings, 'file', taken.names, journal);
      commitSettings(taken.settings, kept);
      return { did: 'loaded', came: taken.names.length, left: taken.left };
    },
    choose_pictures: (_args, from): ChooseDone => {
      settingsOnly(from);
      if (choosing.answer !== 'choose') return answerOf(choosing.answer);
      choosing.folder = MOCK_PICTURES;
      const next = structuredClone(state.settings);
      next.wallpaper.source = 'folder';
      commitSettings(next);
      // The source may have been the folder already, and then the change above is none: the slideshow is set again from the folder just chosen.
      wallpapers.folderChosen();
      // The page learns the name of the folder with the rest of what the Wallpaper page shows.
      emit('settings', WALLPAPER_CHANGED, { ...wallpapers.info(), folder: choosing.folder });
      return { did: 'chosen' };
    },

    // What Search is used to open (`used.rs`): only Search says it, only what may be learned is kept, and nothing while learning is off.
    note_used: ({ what }, from) => {
      if (from !== 'search') throw new Error('search only');
      if (!state.settings.search.learn) return;
      if (typeof what !== 'string' || !learnable(what)) throw new Error('not learned');
      const there = used.find((entry) => entry.what === what);
      if (there) there.weight += 1;
      else used.push({ what, weight: 1 });
      used = used.sort((a, b) => b.weight - a.weight || (a.what < b.what ? -1 : 1)).slice(0, MOST_USED);
    },
    forget_used: (_args, from) => {
      settingsOnly(from);
      used = [];
    },

    // A look at the file at a row of Search's list, for the pane beside it (`peek.rs`). Only Search may ask; nothing is read from a server.
    peek_file: ({ set, row }, from): Peek => {
      if (from !== 'search') throw new Error('search only');
      if (!whole(set) || !whole(row)) throw new Error('stale');
      if (!filesOn()) {
        kept = undefined;
        throw new Error('off');
      }
      const item = kept && kept.set === set ? kept.items[row] : undefined;
      if (!item) throw new Error('stale');
      if (isGone(item)) throw new Error('gone');
      return peekOf(item, set, row);
    },

    // The trial of the taskbar's absence beside it (`commands.rs`), for the Settings window only.
    start_taskbar_trial: (_args, from) => {
      settingsOnly(from);
      taskbar.start();
    },
    keep_taskbar_trial: (_args, from) => {
      settingsOnly(from);
      taskbar.keep();
    },
    end_taskbar_trial: (_args, from) => {
      settingsOnly(from);
      taskbar.end();
    },

    // The Wallpaper page's own commands, for the Settings window only. The real ones are in `src-tauri/src/wallpapers.rs`.
    wallpaper_info: (_args, from) => {
      settingsOnly(from);
      return { ...wallpapers.info(), folder: choosing.folder };
    },
    restore_wallpaper: (_args, from) => {
      settingsOnly(from);
      wallpapers.restore();
    },
    save_wallpaper: ({ size }, from) => {
      settingsOnly(from);
      wallpapers.save(sizeOf(size));
    },
    show_saved_wallpaper: (_args, from) => {
      settingsOnly(from);
      wallpapers.showSaved();
    },

    // The usual values of the named settings, which can be taken back with `undo_settings` until the next reset.
    reset_settings: ({ paths }) => {
      const { settings, steps } = resetSettings(state.settings, paths);
      commitSettings(settings, steps.length > 0 ? { what: 'reset', steps } : journal);
    },

    // Each setting that still has the value the reset gave it goes back; one that was changed since stays. Nothing to take back is no error.
    undo_settings: () => {
      if (journal) commitSettings(undoSettings(state.settings, journal), null);
    },

    // The request only waits for the finder; the answer is the event `search://files`, for the request that is still the newest.
    find_files: ({ ask, query }) => {
      if (typeof ask !== 'number' || !Number.isFinite(ask)) throw new Error('ask must be a finite number');
      if (typeof query !== 'string') throw new Error('query must be text');
      const request = { ask, query: queryOf(query) };
      wanted = request;
      setTimeout(() => finishFiles(request), FIND_DELAY);
    },

    // Opens a row of the kept set: a folder opens, a program or a script (`runs`) and anything shown with `reveal` is shown in
    // its folder, the rest opens with what Windows has for it. Nothing is opened here; Search is closed as the real core does.
    open_file: ({ set, row, reveal }) => {
      if (!filesOn()) throw new Error('off');
      if (!whole(set) || !whole(row) || kept?.set !== set) throw new Error('stale');
      const item = kept.items[row];
      if (!item) throw new Error('stale');
      // A local path is looked for first, and the index may be behind the disk. A network path is not looked for.
      if (isGone(item)) throw new Error('gone');
      const did = item.isFolder === true ? 'opened' : reveal === true || item.runs === true ? 'revealed' : 'opened';
      console.info('[mock] file', did, item.isFolder === true ? 'folder' : mockRow(item, row, 0).ext);
      leaveOverlays();
      return { did };
    },

    set_volume: ({ level }) => {
      const v = Math.min(1, Math.max(0, Number(level)));
      patch({ status: { ...state.status, volume: { level: v, muted: v === 0 } } });
    },

    toggle_mute: () => {
      const v = state.status.volume;
      patch({ status: { ...state.status, volume: { ...v, muted: !v.muted } } });
    },

    set_brightness: ({ level }) => {
      patch({ status: { ...state.status, brightness: Math.min(1, Math.max(0, Number(level))) } });
    },

    media_control: ({ action }) => {
      const media = state.status.media;
      if (!media) return;
      if (action === 'toggle') patch({ status: { ...state.status, media: { ...media, playing: !media.playing } } });
      else console.info('[mock] media', action);
    },

    set_radio: async ({ radio, on }) => {
      if (radio !== 'wifi' && radio !== 'bluetooth') throw new Error('failed');
      if (switching.has(radio)) throw new Error('busy');
      const how = mockRadios();
      if (how === 'refused') throw new Error('not-allowed');
      switching.add(radio);
      await new Promise((done) => setTimeout(done, SWITCH_MS));
      switching.delete(radio);
      if (how === 'failed' || state.status[radio] === null || state.status[radio] === 'blocked') throw new Error('failed');
      patch({ status: withRadio(state.status, radio, on === true) });
      if (radio === 'wifi' && on === true) {
        setTimeout(() => {
          if (state.status.wifi === 'on' && state.status.network.kind === 'none') setStatus({ network: HOME });
        }, CONNECT_MS);
      }
    },

    keep_awake: ({ on }) => setStatus({ awake: on === true }),

    // Only for as long as the hub is open, whatever its page says.
    watch_sound: ({ on }) => {
      if (panel?.kind === 'hub') setStatus({ sound: on === true ? { outputs, apps: sounds } : null });
    },

    // The same: only while the hub is open, whatever its page says.
    watch_load: ({ on }) => {
      if (panel?.kind === 'hub') watchLoad(on === true);
    },

    choose_output: ({ id }) => {
      if (!outputs.some((output) => output.id === id)) return;
      outputs = outputs.map((output) => ({ ...output, current: output.id === id }));
      showSound();
    },

    set_app_volume: ({ id, level }) => {
      const v = Math.min(1, Math.max(0, Number(level)));
      setApp(id, v > 0 ? { level: v, muted: false } : { level: v });
    },

    mute_app: ({ id, muted }) => setApp(id, { muted: muted === true }),

    set_hit_regions: ({ regions }, from) => {
      if (from === 'dock') solid = regions as Rect[];
    },

    show_previews: ({ id, icon }, from) => {
      const app = findApp(String(id));
      if (from !== 'dock' || !app || app.windows.length === 0 || !state.settings.dock.previews || panel?.from === 'dock') return;
      const place = icon as Rect;
      const { dock } = screen();
      openPreviews(app, { ...place, x: dock.x + place.x, y: dock.y + place.y });
    },

    previews_ready: ({ token, width, height, pad, places }): PanelPlacement => {
      if (!previews || previews.token !== token) return { backdrop: null };
      const { app, icon } = previews;
      const content = placePanel(icon, opensOn(state.dockEdge), 'center', { width: Number(width), height: Number(height) }, area());
      const [left, top] = [content.x - Number(pad), content.y - Number(pad)];
      const pictures = (places as PreviewPlace[]).map(({ id, rect }) => ({
        id,
        icon: app.icon,
        minimized: app.windows.find((w) => w.id === id)?.minimized === true,
        rect: { ...rect, x: left + rect.x, y: top + rect.y },
      }));
      previews.content = content;
      emit('dock', 'dock://previews', { id: app.id });
      const { pane } = previews;
      const backdrop = host?.showPreviews({ content, pad: Number(pad), pictures, pane }) ?? null;
      return { backdrop: pane.step === 'solid' ? null : backdrop };
    },

    // Nothing is said of a file that is not shown any more.
    quick_ready: ({ token, width, height, pad }): PanelPlacement | null => {
      if (!quick || quick.token !== token) return null;
      const room = windowArea();
      const size = { width: Math.min(Number(width), room.width), height: Math.min(Number(height), room.height) };
      const content = { x: room.x + Math.round((room.width - size.width) / 2), y: room.y + Math.round((room.height - size.height) / 2), ...size };
      const { pane } = quick;
      quick.shown = true;
      const backdrop = host?.showQuick({ content, pad: Number(pad), pane }) ?? null;
      return { backdrop: pane.step === 'solid' ? null : backdrop };
    },

    // A sheet that is not wanted any more is shown nowhere, and has no picture.
    switcher_ready: ({ token, width, height, pad }): PanelPlacement => {
      if (!switcher || switcher.token !== token) return { backdrop: null };
      const size = { width: Math.min(Number(width), SCREEN.width), height: Math.min(Number(height), SCREEN.height) };
      const content = { x: Math.round((SCREEN.width - size.width) / 2), y: Math.round((SCREEN.height - size.height) / 2), ...size };
      const { pane } = switcher;
      const backdrop = host?.showSwitcher?.({ content, pad: Number(pad), pane }) ?? null;
      return { backdrop: pane.step === 'solid' ? null : backdrop };
    },

    switcher_pick: ({ id, go }) => {
      const at = switcher?.apps.findIndex((app) => app.id === id) ?? -1;
      if (!switcher || at < 0) return;
      moveSwitcher(at);
      if (go === true) endSwitcher(true);
    },

    quick_act: ({ token, act }) => {
      if (!quick || quick.token !== token) return;
      const { at, itself, name, lister } = quick;
      if (act === 'refused') {
        if (itself) showQuick(at, false, name, lister);
        return;
      }
      if (act === 'open') console.info('[mock] quick preview: open', at);
      closeQuick();
      // A page that listed the file goes as it does when the file is opened from there.
      if (act === 'open' && lister?.page === 'panel') closePanel(null);
      else if (act === 'open' && lister) leaveOverlays();
    },

    // One of the files that this page lists, or none.
    preview_file: ({ ask, set, row }, from) => {
      if (from !== 'search' && from !== 'panel') throw new Error('only for a page that lists files');
      const at = whole(set) && whole(row) ? row : -1;
      const newcomer = from === 'panel' && newest && newest.set === set ? newest.files[at] : undefined;
      const found = from === 'search' && kept && kept.set === set ? kept.items[at] : undefined;
      const name = newcomer?.name ?? found?.name;
      if (name === undefined) {
        closeQuick(from);
        if (set !== undefined) throw new Error('stale');
        return;
      }
      const lister = { page: from, ask: Number(ask) };
      if (quick && quick.lister?.page !== from) closeQuick();
      // It is shown already.
      if (quick?.name === name) quick.lister = lister;
      else showQuick(mockLike(name, newcomer?.folder ?? found?.isFolder ?? false), true, name, lister);
    },

    files_aim: ({ ask, id, place, words }, from) => {
      const number = Number(ask);
      if (from !== 'dock' || !fileOn || number > asked || (aim !== null && number < aim.ask)) return;
      aim = { ask: number, id: typeof id === 'string' ? id : null, place: isObject(place) ? { before: (place.before as string | null) ?? null } : null };
      const fate = fateOn(aim);
      const item = state.dock.find((i) => i.id === aim?.id);
      const name = item && item.kind !== 'separator' ? item.name : '';
      emit('dock', 'dock://files-takes', { id: fate === 'nothing' ? null : aim.id, place: fate === 'kept' ? aim.place : null });
      // For its own folders Windows has words of its own.
      host?.fileWords(fate === 'opened' || fate === 'kept' ? String(words).replace('%1', name) : fate === 'moved' ? `Move to ${name}` : '');
      if (number === asked) answered?.();
    },

    // Only in the preview: the program has this command in development builds only, and no page calls it.
    open_surface: ({ name }) => toggleSurface(name as SurfaceName),
    close_surface: ({ name }) => leaveSurface(name as SurfaceName),

    show_windows: ({ id }) => {
      if (findApp(String(id))?.running) toggleSurface('overview', String(id));
    },

    overview_places: ({ token, places }) => {
      if (!overview || overview.token !== token) return;
      overview.places = new Map((places as PreviewPlace[]).map(({ id, rect }) => [id, rect]));
      if (overview.stage === 'coming') drawOverview(true, 0);
      else if (overview.stage === 'there') drawOverview(false, OVERVIEW_MS.move);
    },

    overview_pick: ({ id }) => {
      const window = Number(id);
      const app = apps().find((a) => a.windows.some((w) => w.id === window));
      if (!leaveOverview(window)) closeSurface('overview');
      if (app) focus(app, window);
    },

    surface_loaded: (_, from) => {
      // The bar and the dock tell the real core that they are up, so that it knows when to take
      // the taskbar. Nothing waits for that here.
      if (from === 'settings' || from === 'bar' || from === 'dock' || from === 'panel') return;
      if (from === 'quick') {
        // Opened on its own, as below.
        if (!host) showQuick(selected, true);
        return;
      }
      if (from === 'switcher') {
        // Opened on its own: made-up apps, as many as the address says.
        if (!host) {
          beginSwitcher(false, madeUp() ?? mockSwitcherApps(7, addressed('names') === 'long'));
          const at = Number(addressed('at') ?? 1);
          if (switcher && Number.isInteger(at) && at >= 0 && at < switcher.apps.length) moveSwitcher(at);
        }
        return;
      }
      if (from === 'previews') {
        // Opened on its own, as below: the windows of the app in front.
        const app = apps().find((a) => a.windows.some((w) => w.focused));
        if (!host && app) openPreviews(app, { x: SCREEN.width / 2 - 26, y: SCREEN.height - 97, width: 52, height: 82 });
        return;
      }
      const o = overlayOf(from);
      o.loaded = true;
      // A page opened on its own, outside the stage, has nobody to ask for it: show it at once.
      if (!host) o.wanted = true;
      if (o.wanted) beginSurface(from);
    },

    surface_ready: (_, from) => {
      if (from === 'settings') {
        settingsUp = true;
        if (settingsWord !== null) tellSettings(settingsWord);
        settingsWord = null;
        return;
      }
      const o = overlayOf(from);
      if (!o.wanted) return;
      o.shown = true;
      host?.showSurface(from);
      if (from === 'overview' && overview) {
        overview.stage = 'there';
        drawOverview(false, OVERVIEW_MS.open);
        renewOverview();
      }
    },

    list_apps: () => mockInstalled(),
    // The apps that the person hid are marked, and only those: the others say nothing of it (`AppEntry::hidden`).
    app_grid: (): AppGridInfo => ({
      apps: mockInstalled().map((app): AppEntry => (hiddenApps.includes(app.id) ? { ...app, hidden: true } : app)),
      items: structuredClone(grid),
    }),
    arrange_apps: ({ items }, from) => {
      if (from !== 'grid') throw new Error('only for the App Grid');
      grid = tidyGrid(items);
    },
    // Hides an app from the App Grid, or brings it back (`app_grid.rs`). Only an installed app can be hidden, but one that is hidden can always be
    // brought back. Search still finds what is hidden. The pages are told with `apps://changed`.
    grid_hide: ({ id, hidden }, from) => {
      if (from !== 'grid' && from !== 'settings') throw new Error('only for the App Grid and Settings');
      if (typeof id !== 'string' || id === '' || id.length > MOST_ID) throw new Error('not an app');
      const there = hiddenApps.includes(id);
      if (hidden === true && !there) {
        if (!mockInstalled().some((app) => app.id === id)) throw new Error('not an app');
        if (hiddenApps.length >= MOST_HIDDEN) throw new Error('too many');
        hiddenApps = [...hiddenApps, id];
      } else if (hidden !== true && there) {
        hiddenApps = hiddenApps.filter((one) => one !== id);
      } else {
        return;
      }
      emit('*', 'apps://changed', null);
    },
    // The App Grid says which app was first in view as it is put away, so that it opens at the same place again. Kept in memory only.
    grid_at: ({ id }, from) => {
      if (from !== 'grid') throw new Error('only for the App Grid');
      const bad = typeof id !== 'string' || id === '' || id.length > MOST_ID || /\p{Cc}/u.test(id);
      if (id !== undefined && id !== null && bad) throw new Error('not an app');
      gridAt = typeof id === 'string' ? id : null;
    },
    open_uri: ({ uri }) => {
      console.info('[mock] open address', uri);
      leaveOverlays();
    },
    // The preview behaves like a plain start, which has taken the taskbar's place, so every control shows, unless the address says another start.
    get_info: () => ({
      version: '0.4.0',
      safe: modeAsked(addressed('mode')) === 'safe',
      mode: modeAsked(addressed('mode')),
      taskbar: taskbar.taskbar(),
      trialLeft: taskbar.left(),
      shortcut: state.settings.search.shortcut ? 'on' : 'off',
      overviewShortcut: state.settings.overview.shortcut ? 'on' : 'off',
      appShortcut: state.settings.overview.appShortcut ? 'on' : 'off',
      winKey: taskbar.away() && state.settings.search.winKey,
      saveFailed: false,
      undo: journal ? { what: journal.what, names: journal.steps.map((step) => step.name) } : null,
    }),

    open_panel: ({ request, anchor }, from) => {
      const shown = panel?.shown ?? false;
      closePanel(null, true);
      closePreviews();
      closeQuick();
      const token = nextToken++;
      const pane = restPane(state.settings, state.appearance);
      panel = { token, from, anchor: anchor as Anchor, kind: (request as PanelRequest).kind, pane, shown };
      lastPanel = token;
      const a = anchor as Anchor;
      // How high it can be without covering what opened it, as `clear_height` in `panels.rs` reckons it.
      const { height, dock } = screen();
      const top = from === 'dock' ? state.settings.bar.height : 0;
      const y = a.rect.y + (from === 'dock' ? dock.y : 0);
      const clear = a.side === 'above' ? y - top - GAP_ABOVE - EDGE : a.side === 'below' ? height - y - a.rect.height - GAP_BELOW - EDGE : height - top - 2 * EDGE;
      const show: PanelShow = {
        token,
        request: request as PanelRequest,
        ...pane,
        side: a.side,
        align: a.align,
        // The part of the display that the bar and the dock leave to windows, which is what a long menu is held to (`Menu.svelte`).
        room: windowArea().height,
        clear: Math.max(0, clear),
      };
      emit('panel', 'panel://show', show);
      return token;
    },

    // In the real shell the second click of a double click would go to another program. On the stage it goes nowhere.
    keep_second_click: () => undefined,

    // The newest files of a folder in the dock. The page is told their names and never where they are; the list goes with the panel.
    open_newest: ({ id, anchor }, from) => {
      const folder = state.dock.find((i): i is DockSpecial => i.id === id && (i.kind === 'downloads' || i.kind === 'folder'));
      if (!folder) throw new Error(`unknown folder: ${id}`);
      // There is less in the others than in Downloads.
      const files = mockNewest(folder.kind === 'folder' ? 4 : undefined);
      const set = nextSet++;
      const all = folder.kind === 'folder' ? files.length : NEWEST_ALL;
      const request: PanelRequest = { kind: 'newest', name: folder.name, set, all, files: files.map(({ gone: _, ...file }) => file) };
      const token = commands.open_panel!({ request, anchor }, from);
      newest = { set, files, at: folder.id };
      return token;
    },

    // The panel closes first, so what cannot be opened is said by the dock.
    open_newest_file: ({ set, row, reveal }) => {
      if (!whole(set) || !whole(row) || newest?.set !== set) throw new Error('stale');
      const file = newest.files[row];
      const { at } = newest;
      if (!file) throw new Error('stale');
      closePanel(null);
      if (file.gone) {
        beginSaying();
        emit('dock', 'dock://start-failed', { id: at, name: file.name, files: false });
        return;
      }
      console.info('[mock] newest', file.folder || !(reveal === true || file.runs) ? 'opened' : 'revealed', file.icon);
    },

    panel_ready: ({ token, width, height, pad }): PanelPlacement => {
      if (!panel || panel.token !== token) return { backdrop: null };
      const { pane } = panel;
      panel.shown = true;
      const backdrop = host?.showPanel({
        from: panel.from,
        anchor: panel.anchor,
        width: Number(width),
        height: Number(height),
        pad: Number(pad),
        pane,
      });
      // Glass that is solid has no picture behind it.
      return { backdrop: pane.step === 'solid' ? null : (backdrop ?? null) };
    },

    // The Control Hub has turned to its other page by a tab. Who opened it is told, and nobody else.
    panel_page: ({ token, page }) => {
      if (page !== 'main' && page !== 'today') throw new Error(`no page of a panel: ${String(page)}`);
      if (panel && panel.token === token) emit(panel.from, 'panel://page', { token: panel.token, page } satisfies PanelPage);
    },

    panel_close: ({ token, value }) => {
      if (!panel || panel.token !== token) return;
      closePanel((value as string | null) ?? null);
    },

    close_panel: () => closePanel(null),
  };

  channel.addEventListener('message', (e: MessageEvent<MockMessage>) => {
    const m = e.data;
    if (m.t === 'ping') {
      channel.postMessage({ t: 'pong' } satisfies MockMessage);
      return;
    }
    if (m.t !== 'invoke') return;
    // In the real shell these move focus to another app, and a panel closes when it loses focus.
    if (m.command === 'activate_app' || m.command === 'activate_window' || m.command === 'open_item') closePanel(null);
    if (m.command === 'activate_app' || m.command === 'activate_window' || m.command === 'launch_app') {
      leaveOverlays();
      closePreviews();
    }
    // Structured clone drops reactive proxies and gives each surface its own copy, as real IPC does.
    const answer = (ok: boolean, value: unknown) =>
      channel.postMessage({ t: 'result', id: m.id, to: m.from, ok, value: value === undefined ? null : JSON.parse(JSON.stringify(value)) } satisfies MockMessage);
    const inWords = (err: unknown) => (err instanceof Error ? err.message : String(err));
    let ok = true;
    let value: unknown;
    try {
      const fn = commands[m.command];
      if (!fn) throw new Error(`unknown command: ${m.command}`);
      value = fn(m.args, m.from);
    } catch (err) {
      ok = false;
      value = inWords(err);
    }
    // A command may have opened or closed something that keeps the dock in view.
    settleDock();
    // One that takes its time answers when it is done.
    if (value instanceof Promise) value.then((done) => answer(true, done), (err: unknown) => answer(false, inWords(err)));
    else answer(ok, value);
  });

  // Start with one app in front so the menu bar has something to show.
  focus(findApp('browser'));

  running = {
    state,
    patch,
    setGlass(surface, strip) {
      // What the stage cut and judged is kept, so that a later change of the kind, the strength or the text can publish the strips again.
      if (strip.image !== undefined) strips[surface].image = strip.image;
      if (strip.scheme !== undefined) strips[surface].judged = strip.scheme;
      const change = (old: GlassStrip): GlassStrip => ({ ...stripOf(surface, { ...old, ...strip }), rev: old.rev + 1 });
      const { bars, dock } = state.glass;
      state.glass = surface === 'bar' ? { bars: bars.map((bar, seat) => (seat === 0 ? change(bar) : bar)), dock } : { bars, dock: change(dock) };
      // The stage hands in the bar's and the dock's one after the other: the pages are told of both in one message.
      if (glassUntold) return;
      glassUntold = true;
      queueMicrotask(() => {
        glassUntold = false;
        patch({ glass: state.glass });
      });
    },
    panelDismissed() {
      closePanel(null);
    },
    overlayDismissed() {
      leaveOverlays();
      settleDock();
    },
    dockPointer(where) {
      Object.assign(pointer, where);
      settleDock();
    },
    pointerAt(at, onDock = false) {
      if (!previews?.content) return;
      const { content, icon } = previews;
      const inside = at !== null && at.x >= content.x && at.x < content.x + content.width && at.y >= content.y && at.y < content.y + content.height;
      // The way from the icon to them counts, and so does what is between the icon and the edge of the screen.
      const edge = state.dockEdge;
      const before = ({ x, y }: { x: number; y: number }) =>
        edge === 'left' ? x < content.x : edge === 'right' ? x >= content.x + content.width : y >= content.y + content.height;
      const beside = ({ x, y }: { x: number; y: number }) =>
        isUpright(edge) ? y >= icon.y && y < icon.y + icon.height : x >= icon.x && x < icon.x + icon.width;
      const way = at !== null && before(at) && beside(at);
      if (previews.over && !inside) emit('previews', 'previews://pointer-left', {});
      previews.over = inside;
      if (inside || way) {
        clearTimeout(leaving);
        leaving = undefined;
      } else {
        leaving ??= setTimeout(closePreviews, onDock ? LEAVE_ON_DOCK_MS : LEAVE_MS);
      }
    },
    switcherKey(key) {
      if (key === 'begin' || key === 'beginBack') {
        if (!switcher && state.settings.overview.appSwitcher) beginSwitcher(key === 'beginBack', madeUp());
        return;
      }
      if (!switcher) return;
      const { apps: list, at } = switcher;
      if (key === 'next' || key === 'back') moveSwitcher(moveOn(list.length, at, key === 'back', false));
      else if (key === 'first') moveSwitcher(0);
      else if (key === 'last') moveSwitcher(list.length - 1);
      else endSwitcher(key === 'go' || key === 'letGo');
    },
    choosing,
    explorerKey(key) {
      if (key === 'space' && !quick && state.settings.general.quickPreview) showQuick(selected, true);
      else if (key === 'space' || key === 'escape') closeQuick();
      else {
        selected = (selected + (key === 'next' ? 1 : MOCK_FILES - 1)) % MOCK_FILES;
        if (quick) showQuick(selected, true);
      }
    },
    fileOver(at, folder) {
      if (at === null || !isSolid(at.x, at.y)) {
        if (fileOn) emit('dock', 'dock://files', { phase: 'leave' });
        if (fileOn) endFile();
        return;
      }
      if (!fileOn) aim = null;
      fileOn = true;
      folderOn = folder;
      emit('dock', 'dock://files', { phase: 'over', ask: ++asked, x: at.x, y: at.y, folders: folder !== undefined });
    },
    async fileDropped(at, folder) {
      if (!isSolid(at.x, at.y)) {
        this.fileOver(null);
        return 'nothing';
      }
      if (!fileOn) aim = null;
      fileOn = true;
      folderOn = folder;
      const ask = ++asked;
      const answer = new Promise<void>((resolve) => {
        answered = resolve;
        setTimeout(resolve, ANSWER_MS);
      });
      emit('dock', 'dock://files', { phase: 'drop', ask, x: at.x, y: at.y, folders: folder !== undefined });
      await answer;
      answered = undefined;
      const last = aim as Aim | null;
      const spot = last !== null && last.ask >= ask ? last : null;
      const id = spot?.id ?? null;
      const fate = fateOn(spot);
      endFile();
      if (fate === 'kept' && folder !== undefined) keepFolders(foldersWith(mockFolder(folder), spot?.place?.before ?? null));
      const app = id === null ? undefined : findApp(id);
      if (fate === 'opened' && app) {
        if (app.running) focus(app);
        else startApp(app, true);
      }
      const bin = state.dock.find((i) => i.kind === 'bin');
      if (id === 'bin' && bin?.kind === 'bin') {
        bin.full = true;
        patch({ dock: [...state.dock] });
      }
      return fate;
    },
  };
  return running;
}
