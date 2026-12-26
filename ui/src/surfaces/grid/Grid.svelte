<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { cubicOut } from 'svelte/easing';
  import { devicePixelRatio as pixelRatio } from 'svelte/reactivity/window';
  import { scale } from 'svelte/transition';
  import { createAnnouncer, gridWords, matchesText } from '../../lib/announce';
  import { bridge } from '../../lib/bridge';
  import { DRAG_START } from '../../lib/dock/reorder';
  import { entriesOf, gather, isByName, namesOf, put, rename, sortByName, spotAt, tilesOf, toKeep, ungroup, type Entry, type Spot, type Tile } from '../../lib/grid/arrange';
  import { shownItems } from '../../lib/dock/items';
  import { besideDock, placeInDock, stripAt, type DockPlace, type DockStrip } from '../../lib/grid/dock';
  import { aim, CELL_TOP, cellAt, edgeTurn, folderShape, paginate, step, type Aim, type GridShape, type Step } from '../../lib/grid/layout';
  import { planOf } from '../../lib/grid/plan';
  import { firstInView, pageOfApp } from '../../lib/grid/page';
  import type Liquid from '../../lib/glass/Liquid.svelte';
  import { drawsLiquid, paneOf, paneStyleText } from '../../lib/glass/steps';
  import { composing } from '../../lib/ime';
  import { connectOverlay, dismiss } from '../../lib/overlay';
  import { score } from '../../lib/search/rank';
  import { keepSecondClick } from '../../lib/second-click';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  import { still } from '../../lib/taste.svelte';
  import type { AppEntry, AppGridInfo, GridDarkness, MenuModel, Pane } from '../../lib/types';
  import Glyph from '../../lib/ui/Glyph.svelte';
  import Menu from '../panel/Menu.svelte';
  import Board from './Board.svelte';
  import { gridMenu } from './menus';
  import Picture from './Picture.svelte';

  // The App Grid: every installed app, in pages, over the blurred desktop. Typing narrows it down. The person can put the apps in an order
  // of their own and into folders, by dragging, with the keys or from a menu. An app that is let go of over the dock is kept there. What the
  // person has chosen (`appGrid.*`) is the size and number of the icons, whether they carry names, a sheet in a window in place of the whole
  // display, what lies behind, how dark it is, whether the dock stays in view and where it opens. Where everything lies is `layOut`.

  /** An open folder: the room for its name, beside its icons, and below them without and with page dots. */
  const HEAD = 62;
  const SIDE = 26;
  const FOOT = 18;
  const FOOT_DOTS = 42;
  /** The longest name that the core keeps (`MAX_FOLDER_NAME`). */
  const LONGEST = 60;
  /** The corners of the sheet of a grid in a window, for the lens that is made ahead. */
  const SHEET_RADIUS = 28;
  /** How long the opening waits for the apps, to know the page that it opens at. */
  const APPS_WAIT = 150;

  let backdrop = $state<string | null>(null);
  /** The glass of this showing, which the grid keeps until it is put away. Only a sheet in a window is glass: the rest is the dimmed picture. */
  let pane = $state.raw<Pane>({ scheme: 'dark', material: 'frosted', step: 'standard' });
  /** How dark it was asked to be when it opened: the picture was cut for it, and the tint that goes with the picture must be the same one. */
  let darkness = $state<GridDarkness>('usual');
  let visible = $state(false);
  /** It has been put away, and fades. */
  let leaving = $state(false);
  let apps = $state.raw<AppEntry[]>([]);
  /** How the person has arranged them. */
  let entries = $state.raw<Entry[]>([]);
  let query = $state('');
  let page = $state(0);
  /** The key of the open folder, or null, and the page of it that is in view. */
  let opened = $state<string | null>(null);
  let inner = $state(0);
  /** Index of what the keyboard has picked among what is in front, or -1 when it has not picked anything. */
  let selected = $state(-1);
  /** What the pointer holds, see "Holding an icon", and the menu that is open. */
  let held = $state.raw<Held | null>(null);
  let menu = $state.raw<{ model: MenuModel; tile: Tile | null; x: number; y: number } | null>(null);
  let width = $state(window.innerWidth);
  let height = $state(window.innerHeight);
  /** The dock, when it is on this display. It stays on the screen, in front of the grid, unless the person asked for the whole display. */
  let dock = $state.raw<DockStrip | null>(null);
  let root: HTMLElement;
  let input = $state<HTMLInputElement>();
  let title = $state<HTMLInputElement>();
  /** The sheet of glass of a grid in a window, to ask it whether its lens is there before the window is shown. */
  let sheetGlass = $state<ReturnType<typeof Liquid>>();
  /** The piece that draws liquid glass, here once a sheet in a window has it: a grid over the whole display never loads it, and neither does one in frosted glass. */
  let Glass = $state.raw<typeof Liquid>();
  let glassLoading: Promise<void> | null = null;
  /** Apps whose icon could not be loaded: they are drawn as a plain tile with their first letter instead. */
  let broken = $state.raw<ReadonlySet<string>>(new Set());
  /** What the hidden status line says; see `say` and the effect below. */
  let status = $state('');
  const say = createAnnouncer((text) => (status = text));

  const s = $derived(shell.s);
  const chosen = $derived(s?.settings.appGrid);
  /** Where everything lies: the choices of the person, and where the dock is, come together in `planOf`, which the page of Settings draws from too. */
  const plan = $derived(planOf(width, height, dock, chosen));
  const dockInView = $derived(plan.dock);
  const taken = $derived(plan.taken);
  const lay = $derived(plan.lay);
  const shape = $derived(lay.shape);
  const framed = $derived(lay.sheet !== null);
  /** The sheet is liquid glass, which it draws itself. Frosted glass is its tint over the picture, as the box of Search is. */
  const liquid = $derived(framed && drawsLiquid(pane, backdrop));

  const names = $derived(namesOf(apps));
  /** What is drawn: the apps that the person has not hidden. A hidden one keeps its place and its folder, as one that is being updated does. */
  const shownNames = $derived(namesOf(apps.filter((app) => !app.hidden)));
  const hiddenIds = $derived(apps.filter((app) => app.hidden).map((app) => app.id));
  const typed = $derived(query.trim());
  /** The order can be seen and changed while nothing is typed. */
  const arranges = $derived(typed === '');
  /** While something is held the others make room for it where it would go. */
  const tiles = $derived(tilesOf(held && !held.landing ? put(entries, held.tile.key, held.spot) : entries, shownNames));
  const shown = $derived.by((): Tile[] => {
    if (typed === '') return tiles;
    // A text finds every app, also one that is hidden from the grid.
    return apps
      .map((app) => ({ app, points: score(typed, app.name) }))
      .filter((scored) => scored.points > 0)
      .sort((a, b) => b.points - a.points)
      .map(({ app }) => ({ kind: 'app', key: app.id, name: app.name }));
  });
  /** The grid opens on the display in use, so the pixel ratio may be another one each time. */
  const pixels = $derived(Math.round(shape.icon * (pixelRatio.current || 1)));
  /** "5 apps. Best match: Notes". Nothing until something is typed. */
  const summary = $derived(arranges ? '' : matchesText(shown.length, shown[0]?.name, gridWords));

  const folder = $derived(shown.find((tile) => tile.kind === 'folder' && tile.key === opened));
  /** The plate of the open folder, in the middle of the room for the grid. */
  const plate = $derived.by(() => {
    if (folder?.kind !== 'folder') return null;
    const inside = folderShape(folder.apps.length, shape);
    // One app leaves room for the name of the folder.
    const w = Math.max(2, inside.columns) * inside.cellWidth + SIDE * 2;
    const foot = folder.apps.length > inside.perPage ? FOOT_DOTS : FOOT;
    const h = HEAD + inside.rows * inside.cellHeight + foot;
    return { shape: inside, foot, width: w, height: h, x: lay.centre - w / 2, y: Math.max(lay.top - 24, lay.top + (lay.deep - h) / 2) };
  });

  /** What the keys, the wheel and a held icon act on: the open folder, or the grid. `x` and `y` are the corner of its cells in the window. */
  const board = $derived.by(() => {
    const middle = (of: GridShape) => lay.centre - (of.columns * of.cellWidth) / 2;
    return folder?.kind === 'folder' && plate
      ? { within: folder.key, tiles: folder.apps as Tile[], shape: plate.shape, page: inner, x: middle(plate.shape), y: plate.y + HEAD }
      : { within: null, tiles: shown, shape, page, x: middle(shape), y: lay.top + (lay.deep - shape.rows * shape.cellHeight) / 2 };
  });
  const pageCount = $derived(paginate(board.tiles, board.shape.perPage).length);

  /** The middle of the icon at a place of what is in front, in the window. */
  function middleOf(index: number): { x: number; y: number } {
    const cell = cellAt(index, board.shape);
    return { x: board.x + cell.x + board.shape.cellWidth / 2, y: board.y + cell.y + CELL_TOP + board.shape.icon / 2 };
  }
  /** The same, or null when that place is not on the page in view. */
  const seenAt = (index: number) => (index >= 0 && Math.floor(index / board.shape.perPage) === board.page ? middleOf(index) : null);

  /** Whether the dock has this app: always (the file manager), because the person keeps it there, or not. An app that only runs is not kept. */
  function inDock(id: string): 'always' | 'kept' | null {
    if (apps.some((app) => app.id === id && app.fixed)) return 'always';
    return s?.dock.some((item) => item.kind === 'app' && item.id === id && item.pinned) ? 'kept' : null;
  }

  // The apps ---------------------------------------------------------------------------------------------------

  /** The app that was first in view when the grid was put away, for this showing to open at; null once it has been used or there is none. */
  let comeBackTo: string | null = null;

  /** Asks for the apps. `fresh`: also for how they are arranged, which only this page changes while it is open. Resolves once they are taken. */
  function loadApps(fresh: boolean): Promise<void> {
    return bridge()
      .invoke<AppGridInfo>('app_grid')
      .then(
        (found) =>
          new Promise<void>((done) => {
            const take = () => {
              apps = found.apps;
              entries = entriesOf(fresh ? found.items : entries, found.apps);
              returnToPage();
              done();
            };
            // What is held must not lose its place under the pointer.
            if (held) afterwards = take;
            else take();
          }),
      )
      .catch((error: unknown) => console.warn('app_grid', error));
  }
  let afterwards: (() => void) | null = null;

  /** Opens at the page that was left, as soon as the apps are there to say where that is. Whatever the person does first makes it too late. */
  function returnToPage() {
    if (comeBackTo === null || apps.length === 0) return;
    page = pageOfApp(tiles, comeBackTo, shape.perPage);
    comeBackTo = null;
  }

  /** Tells the core where it was left: the first app in view is where it opens again. What a text found has no pages of the person's. */
  function noteWhere() {
    if (visible && arranges) {
      void bridge()
        .invoke('grid_at', { id: firstInView(tiles, page, shape.perPage) })
        .catch((error: unknown) => console.warn('grid_at', error));
    }
  }

  function open(tile: Tile | undefined) {
    if (!tile) return;
    if (tile.kind === 'folder') openFolder(tile.key, selected >= 0);
    // The core closes the grid as it brings the app forward.
    else void bridge().invoke('activate_app', { id: tile.key });
  }

  // Pages and what is picked -----------------------------------------------------------------------------------

  /** Shows page `to`, and says so: for a screen reader the pages slide past unseen. */
  function goTo(to: number) {
    const next = Math.max(0, Math.min(pageCount - 1, to));
    if (next === board.page) return;
    comeBackTo = null;
    if (board.within === null) page = next;
    else inner = next;
    say.now(t('grid.page', { page: next + 1, pages: pageCount }));
  }

  /** With something typed, Enter must act on what is on screen: the first icon of the page. */
  const firstOn = (p: number) => (arranges ? -1 : p * board.shape.perPage);

  function turn(by: number) {
    const before = board.page;
    goTo(before + by);
    // At the first or last page nothing turned, so what was picked stays picked.
    if (board.page !== before) selected = firstOn(board.page);
  }

  function pick(index: number) {
    selected = index;
    if (index >= 0) goTo(Math.floor(index / board.shape.perPage));
  }

  const move = (how: Step) => pick(step(selected, board.tiles.length, board.shape.columns, board.shape.perPage, how));

  // Changing the arrangement -----------------------------------------------------------------------------------

  /** How it was before each of the last changes: the order, and which apps were hidden. */
  interface Before {
    entries: Entry[];
    hidden: string[];
  }
  let past = $state.raw<Before[]>([]);
  /** The person is moving something, so the others glide to where they go. */
  let arranging = $state(false);
  let glideTimer: ReturnType<typeof setTimeout> | undefined;
  function glide() {
    arranging = true;
    clearTimeout(glideTimer);
    glideTimer = setTimeout(() => (arranging = held !== null), 320);
  }

  function keep(next: Entry[]) {
    entries = next;
    void bridge()
      .invoke('arrange_apps', { items: toKeep(next, names) })
      .catch((error: unknown) => console.warn('arrange_apps', error));
  }

  function change(next: Entry[]) {
    if (JSON.stringify(toKeep(next, names)) === JSON.stringify(toKeep(entries, names))) return;
    remember();
    glide();
    keep(next);
  }

  const remember = () => (past = [...past.slice(-29), { entries, hidden: hiddenIds }]);

  function undo() {
    const before = past.at(-1);
    if (!before) return;
    past = past.slice(0, -1);
    const picked = board.tiles[selected]?.key;
    glide();
    // Apps that came or went since then.
    keep(entriesOf(before.entries, apps));
    for (const id of before.hidden.filter((id) => !hiddenIds.includes(id))) hideApp(id, true);
    for (const id of hiddenIds.filter((id) => !before.hidden.includes(id))) hideApp(id, false);
    pick(board.tiles.findIndex((tile) => tile.key === picked));
    say.now(t('grid.undone'));
  }

  /** Hides an app from the grid or brings it back. The core tells every page with `apps://changed`, and the apps are asked for again then. */
  function hideApp(id: string, hidden: boolean) {
    void bridge()
      .invoke('grid_hide', { id, hidden })
      .catch((error: unknown) => console.warn('grid_hide', error));
  }

  /** The person hides an app or brings it back: it can be undone with the order. */
  function setHidden(tile: Tile, hidden: boolean) {
    remember();
    hideApp(tile.key, hidden);
    say.now(t(hidden ? 'grid.hidden' : 'grid.unhidden', { name: tile.name }));
  }

  /** Moves the app or folder at `index` to the place `to`, which is picked then if it was before, and comes into view. */
  function shift(index: number, to: number) {
    const tile = board.tiles[index];
    const at = Math.max(0, Math.min(board.tiles.length - 1, to));
    if (!tile || at === index) return;
    change(put(entries, tile.key, spotAt(board.tiles, tile.key, at, board.within)));
    if (selected >= 0) pick(at);
    else goTo(Math.floor(at / board.shape.perPage));
    say.now(t('grid.moved', { name: tile.name, at: at + 1, count: board.tiles.length }));
  }

  /** Where an app goes that is taken out of the open folder: right behind that. */
  function behindFolder(): Spot {
    const at = tiles.findIndex((tile) => tile.key === opened);
    return { within: null, before: tiles[at + 1]?.key ?? null };
  }

  // Folders ----------------------------------------------------------------------------------------------------

  /** Where the folder that opens is, for it to grow out of. */
  let origin = $state({ x: 0, y: 0 });

  /** `picks`: the keyboard opened it, and goes on in there. */
  function openFolder(key: string, picks: boolean) {
    const at = tiles.findIndex((tile) => tile.key === key);
    if (at < 0) return;
    origin = middleOf(at);
    opened = key;
    inner = 0;
    selected = picks ? 0 : -1;
    const tile = tiles[at]!;
    if (tile.kind === 'folder') say.now(t(tile.apps.length === 1 ? 'grid.folder.label.one' : 'grid.folder.label', { name: tile.name, count: tile.apps.length }));
  }

  function closeFolder() {
    const at = tiles.findIndex((tile) => tile.key === opened);
    opened = null;
    input?.focus();
    // The keyboard goes on from the folder.
    if (selected >= 0) pick(at);
  }

  /** Has the name of the open folder ready to be typed over. */
  async function editName() {
    await tick();
    title?.focus();
    title?.select();
  }

  /** The person has left the name of the folder, or pressed Enter. */
  function named() {
    if (!title || folder?.kind !== 'folder') return;
    if (title.value.trim() !== folder.name) change(rename(entries, folder.key, title.value));
    title.value = folder.name;
  }

  function onTitleKey(e: KeyboardEvent) {
    if (composing(e)) return;
    if (e.key === 'Escape' && title && folder) title.value = folder.name;
    if (e.key !== 'Escape' && e.key !== 'Enter' && e.key !== 'Tab') return;
    e.preventDefault();
    input?.focus();
  }

  /** What is in front goes: the folder, or the whole grid. */
  const away = () => (folder ? closeFolder() : dismiss());

  // Keys -------------------------------------------------------------------------------------------------------

  const arrows: Record<string, Step> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' };

  function onKey(e: KeyboardEvent) {
    // A key that belongs to an input method composing text is not a command (Enter commits the text). The menu and the name of a
    // folder have keys of their own.
    if (leaving || composing(e) || menu || e.target === title) return;
    if (held) {
      if (e.key === 'Escape') letGo();
      e.preventDefault();
      return;
    }
    const arrow = arrows[e.key];
    if (arrow && e.ctrlKey && arranges) {
      e.preventDefault();
      const by = { left: -1, right: 1, up: -board.shape.columns, down: board.shape.columns }[arrow as 'left' | 'right' | 'up' | 'down'];
      if (selected >= 0) shift(selected, selected + by);
    } else if (arrow) {
      e.preventDefault();
      move(arrow);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      // With something typed, Enter opens the best match even if nothing was picked.
      if (selected >= 0) open(board.tiles[selected]);
      else if (!arranges) open(shown[0]);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      if (query !== '') query = '';
      else away();
    } else if ((e.key === 'Home' || e.key === 'End') && e.ctrlKey) {
      // Plain Home and End move the caret in the field; with Ctrl they go to the first and last icon.
      e.preventDefault();
      move(e.key === 'Home' ? 'first' : 'last');
    } else if (e.key === 'PageDown') {
      e.preventDefault();
      turn(1);
    } else if (e.key === 'PageUp') {
      e.preventDefault();
      turn(-1);
    } else if (e.key === 'Tab') {
      // Focus stays in the field; there is nowhere else for it to go.
      e.preventDefault();
    } else if (e.key === 'F2') {
      e.preventDefault();
      const tile = folder ?? board.tiles[selected];
      if (tile?.kind !== 'folder') return;
      if (!folder) openFolder(tile.key, true);
      void editName();
    } else if (e.key.toLowerCase() === 'z' && e.ctrlKey && !e.shiftKey && !e.altKey && query === '') {
      // With something typed the field has its own.
      e.preventDefault();
      undo();
    } else if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) {
      e.preventDefault();
      const at = selected >= 0 ? middleOf(selected) : { x: lay.centre - 90, y: lay.top };
      openMenu(board.tiles[selected] ?? null, at.x, at.y);
    }
  }

  // One page per flick of the wheel or swipe of the touchpad, however many events that sends.
  let travelled = 0;
  let restUntil = 0;
  function onWheel(e: WheelEvent) {
    const now = performance.now();
    if (now < restUntil || menu) return;
    travelled += Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    if (Math.abs(travelled) >= 60) {
      turn(travelled > 0 ? 1 : -1);
      travelled = 0;
      restUntil = now + 420;
      look();
    }
  }

  // Holding an icon --------------------------------------------------------------------------------------------
  // A mouse or a pen lifts an icon by moving with the button down. A finger has to rest on it first: one that moves at once turns the page.

  interface Press {
    pointerId: number;
    /** What is under it, or null for the empty part. */
    key: string | null;
    touch: boolean;
    x: number;
    y: number;
    timer?: ReturnType<typeof setTimeout>;
  }
  interface Held {
    pointerId: number;
    tile: Tile;
    /** Where it was, and where it would go. */
    from: Spot;
    spot: Spot;
    /** The key of what would take it, or null. */
    into: string | null;
    /** The dock would keep it, at this place. In the grid nothing changes then, and `back` is where it would have gone there. */
    dock: { place: DockPlace; back: Spot } | null;
    /** A finger has rested on it and has not moved yet: letting go now asks for its menu. */
    still: boolean;
    /** It has been let go of, and glides to its place. `small`: into something else. */
    landing: boolean;
    small: boolean;
  }
  let press: Press | null = null;
  let ghost = $state<HTMLElement>();
  /** The middle of the icon that is held, and the pointer, in the window. */
  let at = { x: 0, y: 0 };
  let pointer = { x: 0, y: 0 };
  /** From the pointer to that middle. */
  let grip = { x: 0, y: 0 };
  /** A press that has become something else is no click, whenever the engine sends that. */
  let spent = false;

  /** How long a finger rests to lift an icon, how long an icon takes to its place, and how far from the edge of the screen a page turns. */
  const REST = 380;
  const LAND = 190;
  const TURN = 46;
  /** How much larger it is while it is held. */
  const LIFTED = 1.12;

  /** Between the icon that is held and the dock, which would hide it. */
  const CLEAR = 14;

  function draw() {
    const seen = held && !held.landing ? besideDock(dockInView, at, (shape.icon * LIFTED) / 2 + CLEAR) : at;
    if (ghost) ghost.style.translate = `${seen.x}px ${seen.y}px`;
  }
  $effect(draw);

  function lift(p: Press, still: boolean) {
    const index = board.tiles.findIndex((tile) => tile.key === p.key);
    if (index < 0) return;
    const from = spotAt(board.tiles, p.key!, index, board.within);
    at = middleOf(index);
    grip = { x: at.x - p.x, y: at.y - p.y };
    pointer = { x: p.x, y: p.y };
    held = { pointerId: p.pointerId, tile: board.tiles[index]!, from, spot: from, into: null, dock: null, still, landing: false, small: false };
    press = null;
    spent = true;
    selected = -1;
    glide();
    try {
      // From now on every event of this pointer comes here, wherever it goes.
      root.setPointerCapture(p.pointerId);
    } catch {
      // A pointer that is not really held cannot be captured, as in a scripted test; its events still arrive.
    }
  }

  /** What is aimed at counts once the pointer has rested there for a moment, so that icons do not jump aside for one that only passes. */
  let waits: { what: string; next: Aim; timer: ReturnType<typeof setTimeout> } | null = null;
  function forget() {
    clearTimeout(waits?.timer);
    waits = null;
  }

  function look() {
    if (!held || held.landing) return;
    const place = s && held.tile.kind === 'app' && !inDock(held.tile.key) ? placeInDock(dockInView, shownItems(s.dock, s.settings.dock), s.settings.dock, pointer.x, pointer.y) : null;
    if (place) {
      stay();
      turns(0);
      forget();
      held = { ...held, into: null, spot: held.from, dock: { place, back: held.dock?.back ?? held.spot } };
      return;
    }
    if (held.dock) held = { ...held, spot: held.dock.back, dock: null };
    // Out of the folder.
    if (plate && (at.x < plate.x || at.x > plate.x + plate.width || at.y < plate.y || at.y > plate.y + plate.height)) {
      forget();
      leaves ??= setTimeout(leaveFolder, 260);
      return;
    }
    stay();
    turns(folder ? 0 : edgeTurn(pointer.x - lay.turn.x, lay.turn.width, TURN));

    const all = board.tiles;
    const now = all.findIndex((tile) => tile.key === held!.tile.key);
    const takes = () => board.within === null && held!.tile.kind === 'app';
    const next = aim(at.x - board.x, at.y - board.y, board.shape, board.page, all.length, now, takes);
    const into = 'into' in next ? all[next.into]!.key : null;
    if (held.into !== null && held.into !== into) held = { ...held, into: null };
    if (into !== null ? held.into === into : 'at' in next && next.at === now) return forget();
    const what = into ?? `${'at' in next ? next.at : ''}`;
    if (waits?.what === what) return;
    forget();
    waits = { what, next, timer: setTimeout(() => settle(next), into === null ? 90 : 200) };
  }

  /** What was aimed at is what would happen now. */
  function settle(next: Aim) {
    forget();
    if (!held || held.landing) return;
    if ('into' in next) held = { ...held, into: board.tiles[next.into]?.key ?? null };
    else held = { ...held, into: null, spot: spotAt(board.tiles, held.tile.key, next.at, board.within) };
  }

  let leaves: ReturnType<typeof setTimeout> | null = null;
  function stay() {
    if (leaves) clearTimeout(leaves);
    leaves = null;
  }
  /** What is held has been carried out of the open folder. */
  function leaveFolder() {
    stay();
    if (!held || !folder) return;
    held = { ...held, into: null, spot: behindFolder() };
    opened = null;
    input?.focus();
    look();
  }

  /** Turns the pages for as long as something is held at the edge of the screen. */
  let edge: -1 | 0 | 1 = 0;
  let edgeTimer: ReturnType<typeof setTimeout> | undefined;
  function turns(way: -1 | 0 | 1, after = 520) {
    if (way === edge && after === 520) return;
    clearTimeout(edgeTimer);
    edge = way;
    if (way === 0) return;
    edgeTimer = setTimeout(() => {
      goTo(board.page + way);
      look();
      turns(way, 900);
    }, after);
  }

  function follow(e: PointerEvent) {
    pointer = { x: e.clientX, y: e.clientY };
    at = { x: pointer.x + grip.x, y: pointer.y + grip.y };
    if (held?.still && Math.hypot(at.x - middleOf(indexOfHeld()).x, at.y - middleOf(indexOfHeld()).y) > DRAG_START) held = { ...held, still: false };
    draw();
    look();
  }
  const indexOfHeld = () => board.tiles.findIndex((tile) => tile.key === held?.tile.key);

  /** The button or the finger is up: what is held goes where it is seen to go. */
  function drop() {
    if (!held) return;
    if (leaves) leaveFolder();
    // One that was let go of quickly goes to where it was let go, but not into another icon: that has to be seen first.
    const next = waits?.next;
    if (next && 'at' in next) settle(next);
    forget();
    const { tile, into, spot } = held;
    if (held.dock) {
      const { before, x, y } = held.dock.place;
      void bridge()
        .invoke('move_dock_app', { id: tile.key, before })
        .then(() => say.now(t('grid.kept', { name: tile.name })))
        .catch((error: unknown) => console.warn('move_dock_app', error));
      return land({ x, y }, true);
    }
    const taker = into === null ? undefined : board.tiles.find((other) => other.key === into);
    if (!taker) {
      change(put(entries, tile.key, spot));
      return land(seenAt(indexOfHeld()), false);
    }
    const index = board.tiles.indexOf(taker);
    if (taker.kind === 'folder') {
      change(put(entries, tile.key, { within: taker.key, before: null }));
      say.now(t('grid.moved.into', { name: tile.name, folder: taker.name }));
      return land(seenAt(index), true);
    }
    const made = gather(entries, tile.key, taker.key, t('grid.folder'));
    change(made.entries);
    land(seenAt(index), true, () => {
      if (!made.key || !visible) return;
      openFolder(made.key, false);
      void editName();
    });
  }

  /** Nothing is moved: what is held goes back to where it was. */
  function letGo() {
    if (!held || held.landing) return;
    const home = held.from;
    held = { ...held, into: null, spot: home, dock: null };
    const index = indexOfHeld();
    // Its folder has closed meanwhile.
    if (index < 0) return land(seenAt(board.tiles.findIndex((tile) => tile.key === home.within)), true);
    land(seenAt(index), false);
  }

  let landTimer: ReturnType<typeof setTimeout> | undefined;
  /** What was held glides to this point, or into what is there (`small`). It just goes when its place is not in view (null). */
  function land(to: { x: number; y: number } | null, small: boolean, then?: () => void) {
    stay();
    turns(0);
    forget();
    if (!held) return;
    if (root.hasPointerCapture(held.pointerId)) root.releasePointerCapture(held.pointerId);
    held = { ...held, landing: true, small, into: null, dock: null };
    // From where it is seen, which may be beside where it was held.
    if (to) at = to;
    draw();
    glide();
    landTimer = setTimeout(
      () => {
        held = null;
        afterwards?.();
        afterwards = null;
        then?.();
      },
      still() || !to ? 0 : LAND,
    );
  }

  function reset() {
    stay();
    turns(0);
    forget();
    clearTimeout(landTimer);
    clearTimeout(press?.timer);
    press = null;
    held = null;
    menu = null;
    opened = null;
    afterwards?.();
    afterwards = null;
  }

  function onPointerDown(e: PointerEvent) {
    spent = false;
    const target = e.target as Element;
    if (menu) {
      if (target.closest('.menu-box')) return;
      e.preventDefault();
      return closeMenu();
    }
    if (held || target.closest('.find, .title')) return;
    // Keeps the field focused, and ends the typing of a name.
    e.preventDefault();
    if (document.activeElement !== input) input?.focus();
    if (e.button !== 0 || !e.isPrimary || target.closest('.dots')) return;
    const key = target.closest<HTMLElement>('[data-key]')?.dataset.key ?? null;
    const touch = e.pointerType === 'touch';
    if (key === null && !touch) {
      // Anywhere that is not an app or part of the folder is "elsewhere", and on a sheet in a window only what lies beside the sheet is.
      if (!target.closest('.plate') && !onSheet(e)) away();
      return;
    }
    const mine: Press = { pointerId: e.pointerId, key, touch, x: e.clientX, y: e.clientY };
    if (touch && key !== null && arranges) mine.timer = setTimeout(() => press === mine && lift(mine, true), REST);
    press = mine;
  }

  function onPointerMove(e: PointerEvent) {
    if (held) {
      if (e.pointerId === held.pointerId && !held.landing) follow(e);
      return;
    }
    if (!press || e.pointerId !== press.pointerId) return;
    const dx = e.clientX - press.x;
    const far = Math.hypot(dx, e.clientY - press.y);
    if (!press.touch) {
      if (press.key !== null && arranges && far > DRAG_START) {
        lift(press, false);
        follow(e);
      }
    } else if (far > DRAG_START * 2) {
      clearTimeout(press.timer);
      spent = true;
      if (Math.abs(dx) > 56) {
        turn(dx < 0 ? 1 : -1);
        press = null;
      }
    }
  }

  function onPointerUp(e: PointerEvent) {
    const p = press;
    clearTimeout(p?.timer);
    press = null;
    if (held) {
      if (e.pointerId !== held.pointerId || held.landing) return;
      if (!held.still) return drop();
      const tile = held.tile;
      const middle = middleOf(indexOfHeld());
      letGo();
      return openMenu(tile, middle.x, middle.y);
    }
    if (p?.touch && p.key === null && !spent && !(e.target as Element).closest('.plate') && !onSheet(e)) away();
  }

  /** Whether the pointer is on the sheet of a grid that stands in a window: there an empty place is only that, and the grid stays. */
  function onSheet(e: PointerEvent): boolean {
    const sheet = lay.sheet;
    return sheet !== null && e.clientX >= sheet.x && e.clientX < sheet.x + sheet.width && e.clientY >= sheet.y && e.clientY < sheet.y + sheet.height;
  }

  function onPick(tile: Tile, e: MouseEvent) {
    if (spent) return;
    // A folder opens in this window, so a second click has nothing behind it to reach.
    if (tile.kind === 'app') keepSecondClick(e);
    selected = -1;
    open(tile);
  }

  function onTurn(to: number) {
    goTo(to);
    selected = firstOn(to);
  }

  /** The system took the pointer away. */
  function onPointerGone(e: PointerEvent) {
    if (press?.pointerId === e.pointerId && e.type === 'pointercancel') {
      clearTimeout(press.timer);
      press = null;
    }
    if (held && !held.landing && held.pointerId === e.pointerId && (e.type === 'pointercancel' || e.target === root)) letGo();
  }

  // The menu ---------------------------------------------------------------------------------------------------

  function openMenu(tile: Tile | null, x: number, y: number) {
    // What was found for a text has no order that could be changed.
    if (tile === null && !arranges) return;
    const index = tile === null ? -1 : board.tiles.findIndex((other) => other.key === tile.key);
    const list = board.within === null ? entries : (entries.find((entry): entry is Exclude<Entry, string> => typeof entry !== 'string' && entry.key === board.within)?.apps ?? []);
    const model = gridMenu(tile, {
      index,
      count: board.tiles.length,
      arranges,
      inside: board.within !== null,
      folders: tiles.filter((other) => other.kind === 'folder'),
      kept: tile ? inDock(tile.key) : null,
      sorted: isByName(list, names),
      undo: past.length > 0,
      hidden: tile?.kind === 'app' && hiddenIds.includes(tile.key),
    });
    menu = { model, tile, x, y };
  }

  function closeMenu() {
    menu = null;
    input?.focus();
  }

  function choose(choice: string | null) {
    const tile = menu?.tile ?? null;
    closeMenu();
    if (choice === null) return;
    const [verb, ...rest] = choice.split(':');
    const arg = rest.join(':');
    if (verb === 'undo') return undo();
    if (verb === 'sort') {
      change(sortByName(entries, names, board.within));
      return say.now(t('grid.sorted'));
    }
    if (!tile) return;
    const index = board.tiles.findIndex((other) => other.key === tile.key);
    if (verb === 'open') open(tile);
    else if (verb === 'keep') {
      const pinned = !inDock(tile.key);
      void bridge()
        .invoke('pin_app', { id: tile.key, pinned })
        .then(() => say.now(t(pinned ? 'grid.kept' : 'grid.notKept', { name: tile.name })))
        .catch((error: unknown) => console.warn('pin_app', error));
    } else if (verb === 'move') shift(index, index + (arg === 'left' ? -1 : 1));
    else if (verb === 'rename') {
      openFolder(tile.key, selected >= 0);
      void editName();
    } else if (verb === 'ungroup') {
      change(ungroup(entries, tile.key));
      say.now(t('grid.ungrouped', { name: tile.name }));
    } else if (verb === 'take-out') {
      const [from, picked] = [folder?.name ?? '', selected >= 0];
      change(put(entries, tile.key, behindFolder()));
      if (!folder) {
        // The folder has gone with its last app, and the keyboard goes on from that.
        closeFolder();
        if (picked) pick(board.tiles.findIndex((other) => other.key === tile.key));
      } else if (selected >= board.tiles.length) pick(board.tiles.length - 1);
      say.now(t('grid.moved.out', { name: tile.name, folder: from }));
    } else if (verb === 'hide' || verb === 'unhide') {
      setHidden(tile, verb === 'hide');
    } else if (verb === 'add') {
      const into = tiles.find((other) => other.key === arg);
      change(put(entries, tile.key, { within: arg, before: null }));
      if (into) say.now(t('grid.moved.into', { name: tile.name, folder: into.name }));
    } else if (verb === 'new-folder') {
      const made = gather(entries, tile.key, tile.key, t('grid.folder'));
      change(made.entries);
      if (!made.key) return;
      openFolder(made.key, selected >= 0);
      void editName();
    }
  }

  /** Puts the menu beside the pointer, inside the window, and gives it the keyboard. */
  function place(box: HTMLElement) {
    const { offsetWidth: w, offsetHeight: h } = box;
    box.style.left = `${Math.max(8, Math.min(menu!.x, width - w - 8))}px`;
    box.style.top = `${Math.max(8, menu!.y + h + 8 > height ? menu!.y - h : menu!.y)}px`;
    box.querySelector<HTMLElement>('[role=menu]')?.focus();
  }

  function onContextMenu(e: MouseEvent) {
    e.preventDefault();
    // The key for it is seen to in `onKey`, and a finger's rest lifts the icon first.
    if (e.button !== 2 || held || press?.touch || (e.target as Element).closest('.find, .title, .menu-box, .dots')) return;
    const key = (e.target as Element).closest<HTMLElement>('[data-key]')?.dataset.key;
    selected = -1;
    openMenu(board.tiles.find((tile) => tile.key === key) ?? null, e.clientX, e.clientY);
  }

  // What follows from the rest ---------------------------------------------------------------------------------

  // Filtering starts again from the first page, with the best match picked. A space in front changes nothing.
  $effect(() => {
    selected = typed === '' ? -1 : 0;
    page = 0;
    opened = null;
  });

  // A moment after typing stops, say how many apps match and which one Enter opens. Moving the pick is said
  // by the list itself (aria-activedescendant) and a page turn by `goTo`. `summary` is a string, so this runs
  // only when what is said changes.
  $effect(() => {
    if (summary === '') say.now('');
    else say.later(summary);
  });

  // Fewer pages after a resize or a new list: stay within them.
  $effect(() => {
    const last = pageCount - 1;
    if (board.page <= last) return;
    if (board.within === null) page = last;
    else inner = last;
  });

  /** Fetches the piece of liquid glass and makes its lenses ahead, once; a failed fetch is tried again at the next showing, and the sheet is the plain one until then. */
  function loadGlass(): Promise<void> {
    glassLoading ??= Promise.all([import('../../lib/glass/Liquid.svelte'), import('../../lib/glass/lens')]).then(
      ([sheet, lens]) => {
        Glass = sheet.default;
        lens.prewarm([['panel', SHEET_RADIUS]]);
      },
      (error: unknown) => {
        glassLoading = null;
        console.warn('liquid glass', error);
      },
    );
    return glassLoading;
  }

  // A sheet that turns out to be liquid when it is shown (the material was changed since this page was made) asks for its piece then.
  $effect(() => {
    if (liquid) void loadGlass();
  });

  /** The apps of this showing, asked for when it was prepared. */
  let loaded: Promise<void> = Promise.resolve();

  onMount(() => {
    // The piece and the lenses of liquid glass are fetched, and the lenses made ahead in an idle moment, so that the first sheet does not wait for them:
    // only a sheet in a window has them.
    if (s?.settings.appGrid.frame === 'window' && s.settings.appearance.material === 'liquid') void loadGlass();
    void loadApps(true);
    const b = bridge();
    const stops = [
      connectOverlay({
        prepare(info) {
          backdrop = info.backdrop;
          pane = paneOf(info);
          darkness = shell.s?.settings.appGrid.darkness ?? 'usual';
          dock = info.dock ? stripAt(info.dock, width) : null;
          visible = false;
          leaving = false;
          reset();
          query = '';
          page = 0;
          selected = -1;
          past = [];
          // It opens where it was put away, if the person wants that and the core remembers where.
          comeBackTo = shell.s?.settings.appGrid.page === 'last' ? (info.at ?? null) : null;
          // Each showing tries every icon again, and says nothing left over from the last.
          broken = new Set();
          say.now('');
          loaded = loadApps(true);
        },
        // Shown with the page that was left, which needs the apps, but not for longer than a moment; and with its lens, or without it after 100
        // milliseconds, and then it stays without.
        async drawn() {
          await Promise.race([loaded, new Promise((done) => setTimeout(done, APPS_WAIT))]);
          returnToPage();
          if (liquid) {
            await loadGlass();
            await tick();
            await sheetGlass?.ready(100);
          }
        },
        reveal() {
          visible = true;
          input?.focus();
        },
        leave() {
          // Now, and not when its window goes: it can be asked for again before that, and opens where it was.
          noteWhere();
          leaving = true;
          say.cancel();
        },
        hide() {
          if (!leaving) noteWhere();
          visible = false;
          leaving = false;
          reset();
          say.cancel();
        },
      }),
      b.listen('apps://changed', () => void loadApps(false)),
    ];
    return () => {
      reset();
      clearTimeout(glideTimer);
      say.cancel();
      stops.forEach((stop) => void stop.then((off) => off()));
    };
  });
</script>

<svelte:window bind:innerWidth={width} bind:innerHeight={height} onkeydown={onKey} />

<div
  class={['grid', { visible, leaving, plain: backdrop === null, framed }]}
  inert={leaving}
  data-scheme="dark"
  data-darkness={darkness}
  data-material={framed ? pane.material : undefined}
  data-glass={framed ? pane.step : undefined}
  role="presentation"
  style={framed ? paneStyleText(pane) : undefined}
  style:--backdrop={backdrop ? `url("${backdrop}")` : 'none'}
  style:--top="{lay.top}px"
  style:--bottom="{lay.bottom}px"
  style:--strip-x="{lay.strip.x}px"
  style:--strip-w="{lay.strip.width}px"
  style:--centre="{lay.centre}px"
  style:--find="{lay.find}px"
  style:--icon="{shape.icon}px"
  style:--cell-w="{shape.cellWidth}px"
  style:--cell-h="{shape.cellHeight}px"
  bind:this={root}
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  onpointercancel={onPointerGone}
  onlostpointercapture={onPointerGone}
  oncontextmenu={onContextMenu}
  onwheel={onWheel}
>
  <!-- The dialog is this inner wrapper, not the element above: that one has pointer handlers, and svelte-check
       rejects a dialog role on an element with them. -->
  <div class="content" role="dialog" aria-label={t('grid.title')} style:transform-origin={lay.sheet ? `${lay.centre}px ${lay.sheet.y + lay.sheet.height / 2}px` : undefined}>
    {#if lay.sheet}
      <!-- The sheet that the grid stands on, in a window: a panel of glass in the middle, with the picture of the whole page behind it. -->
      <div
        class={['sheet', { liquid, plain: backdrop === null }]}
        style:left="{lay.sheet.x}px"
        style:top="{lay.sheet.y}px"
        style:width="{lay.sheet.width}px"
        style:height="{lay.sheet.height}px"
        style:--sheet-x="{lay.sheet.x}px"
        style:--sheet-y="{lay.sheet.y}px"
      >
        {#if Glass}
          <Glass {pane} surface="panel" image={backdrop} frame at={{ x: lay.sheet.x, y: lay.sheet.y }} bind:this={sheetGlass} />
        {/if}
      </div>
    {/if}
    <label class="find">
      <Glyph name="search" size={14} />
      <input
        bind:this={input}
        bind:value={query}
        type="text"
        role="combobox"
        aria-expanded={board.tiles.length > 0}
        aria-controls={board.tiles.length > 0 ? `${folder ? 'folder' : 'app'}-list` : undefined}
        aria-autocomplete="list"
        aria-activedescendant={selected >= 0 && selected < board.tiles.length ? `${folder ? 'folder' : 'app'}-${selected}` : undefined}
        aria-label={t('grid.find')}
        placeholder={t('search.placeholder')}
        spellcheck="false"
        autocomplete="off"
        autocapitalize="off"
      />
    </label>
    <!-- Always on the page: a live region has to exist before its text changes. -->
    <div class="sr-only" role="status">{status}</div>

    <div class={['all', { behind: folder }]} aria-hidden={folder !== undefined} inert={folder !== undefined}>
      <Board
        id="app"
        label={t('grid.apps')}
        tiles={shown}
        {shape}
        {page}
        selected={folder ? -1 : selected}
        held={held?.tile.key ?? null}
        into={held?.into ?? null}
        {arranging}
        {pixels}
        {broken}
        onbroken={(id) => (broken = new Set(broken).add(id))}
        onpick={onPick}
        onturn={onTurn}
      />
      {#if shown.length === 0 && apps.length > 0}
        <p class="none">{t('search.empty')}</p>
      {/if}
    </div>

    {#if folder?.kind === 'folder' && plate}
      <div
        class="plate"
        role="dialog"
        aria-label={folder.name}
        style:left="{plate.x}px"
        style:top="{plate.y}px"
        style:width="{plate.width}px"
        style:height="{plate.height}px"
        style:transform-origin="{origin.x - plate.x}px {origin.y - plate.y}px"
        transition:scale={{ start: 0.2, duration: still() ? 0 : 240, easing: cubicOut }}
      >
        <input
          class="title"
          bind:this={title}
          type="text"
          dir="auto"
          value={folder.name}
          maxlength={LONGEST}
          aria-label={t('grid.folder.name')}
          spellcheck="false"
          autocomplete="off"
          onkeydown={onTitleKey}
          onblur={named}
        />
        <div class="inside" style:inset="{HEAD}px {SIDE}px {plate.foot}px">
          <Board
            id="folder"
            label={folder.name}
            tiles={folder.apps}
            shape={plate.shape}
            page={inner}
            {selected}
            held={held?.tile.key ?? null}
            into={null}
            {arranging}
            {pixels}
            {broken}
            onbroken={(id) => (broken = new Set(broken).add(id))}
            onpick={onPick}
            onturn={onTurn}
          />
        </div>
      </div>
    {/if}
  </div>

  {#if held}
    <div class={['held', { landing: held.landing, small: held.small }]} bind:this={ghost} aria-hidden="true">
      <div class="ghost">
        <Picture tile={held.tile} {pixels} {broken} onbroken={(id) => (broken = new Set(broken).add(id))} />
      </div>
      {#if held.dock}<span class="words">{t('dock.keep')}</span>{/if}
    </div>
    {#if held.dock && dockInView}
      <!-- Points at the place in the dock that it would get. -->
      <div
        class={['mark', dockInView.edge]}
        style:left="{dockInView.edge === 'bottom' ? held.dock.place.x : dockInView.edge === 'left' ? taken.left : width - taken.right}px"
        style:top="{dockInView.edge === 'bottom' ? height - taken.bottom : held.dock.place.y}px"
      ></div>
    {/if}
  {/if}

  {#if menu}
    <div class="menu-box" {@attach place}>
      <Menu menu={menu.model} displayRoom={height - 16} onpick={choose} />
    </div>
  {/if}
</div>

<style>
  .grid {
    position: absolute;
    inset: 0;
    color: var(--fg);
    background-image: linear-gradient(var(--grid-overlay-top), var(--grid-overlay-bottom)), var(--backdrop);
    background-size:
      auto,
      100% 100%;
    opacity: 0;
    /* A finger turns the pages and drags the icons; there is nothing here to scroll. */
    touch-action: none;
  }
  .grid.plain {
    background: rgb(22 24 30);
  }
  /* How dark it is behind the icons (`appGrid.darkness`): the picture was cut for the same word, and its limit and this tint go together. The numbers are
     those of `grid` in `glass_steps.json`, which a test holds them equal to. The usual one is the token of `app.css`, which All Windows has too. */
  .grid[data-darkness='less'] {
    --grid-overlay-top: rgb(12 14 20 / 0.36);
    --grid-overlay-bottom: rgb(12 14 20 / 0.42);
  }
  .grid[data-darkness='more'] {
    --grid-overlay-top: rgb(12 14 20 / 0.78);
    --grid-overlay-bottom: rgb(12 14 20 / 0.84);
  }
  .grid.visible {
    opacity: 1;
    transition: opacity 0.16s linear;
  }

  .content {
    position: absolute;
    inset: 0;
    transform: scale(1.06);
    opacity: 0;
  }
  .visible .content {
    transform: none;
    opacity: 1;
    transition:
      transform 0.3s var(--ease-out),
      opacity 0.18s linear;
  }
  /* A sheet in a window grows out of its own middle, as a panel does, where the grid over the whole display settles in from a little larger. */
  .framed .content {
    transform: scale(var(--grow-from, 0.92));
  }
  .framed.visible .content {
    transform: none;
    transition:
      transform 0.22s var(--grow-ease, var(--ease-out)),
      opacity 0.18s linear;
  }
  .sheet {
    position: absolute;
    isolation: isolate;
    border-radius: 28px;
    color: var(--fg);
    /* The picture covers the whole page, so it is moved back to where the sheet lies. */
    background-image: linear-gradient(var(--panel-tint), var(--panel-tint)), var(--backdrop);
    background-size:
      auto,
      100vw 100vh;
    background-position:
      0 0,
      calc(var(--sheet-x) * -1) calc(var(--sheet-y) * -1);
    background-repeat: no-repeat;
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      var(--shadow-panel);
  }
  .sheet.plain {
    background: var(--panel-solid);
  }
  /* Liquid glass: the sheet of `Liquid.svelte` draws the picture, the tint, the light on the rim and the lift. */
  .sheet.liquid {
    background: none;
    box-shadow: none;
  }
  /* Put away: the desktop comes back through it while the icons go a little forward again, the way they came. Its window goes when that is over
     (`goodbye.rs`, which has to wait at least this long). */
  .grid.visible.leaving {
    opacity: 0;
    transition: opacity 0.14s linear;
  }
  .visible.leaving .content {
    transform: scale(1.03);
    transition: transform 0.14s var(--ease-press);
  }
  /* A sheet in a window goes as a panel does, a little smaller and not larger. */
  .framed.visible.leaving .content {
    transform: scale(0.985);
  }

  .find {
    position: absolute;
    top: var(--find);
    left: var(--centre);
    width: 260px;
    height: 32px;
    margin-left: -130px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 11px;
    border-radius: 9px;
    color: var(--fg-dim);
    background: rgb(255 255 255 / 0.12);
    box-shadow: inset 0 0 0 0.5px rgb(255 255 255 / 0.18);
  }
  .find:focus-within {
    background: rgb(255 255 255 / 0.17);
  }
  input {
    flex: 1;
    min-width: 0;
    border: 0;
    outline: 0;
    padding: 0;
    background: none;
    color: var(--fg);
    font: 14px/1 var(--font-text);
    caret-color: #fff;
    user-select: text;
  }
  input::placeholder {
    color: var(--fg-dim);
  }

  .all {
    position: absolute;
    top: var(--top);
    bottom: var(--bottom);
    left: var(--strip-x);
    width: var(--strip-w);
    transition:
      opacity 0.22s linear,
      filter 0.22s linear,
      transform 0.24s var(--ease-out);
  }
  /* Behind an open folder only its colours are left, so that no name shines through between those in the folder. */
  .all.behind {
    opacity: 0.4;
    filter: blur(18px);
    transform: scale(0.97);
  }

  .none {
    position: absolute;
    inset: 0;
    margin: 0;
    display: grid;
    place-items: center;
    font-size: 15px;
    color: var(--fg-dim);
  }

  /* An open folder. */
  .plate {
    position: absolute;
    border-radius: 30px;
    background: rgb(255 255 255 / 0.13);
    box-shadow:
      inset 0 0 0 0.5px rgb(255 255 255 / 0.24),
      0 18px 50px rgb(0 0 0 / 0.3);
  }
  .title {
    position: absolute;
    top: 15px;
    left: 50%;
    width: min(320px, 80%);
    height: 34px;
    transform: translateX(-50%);
    border-radius: 9px;
    padding: 0 10px;
    text-align: center;
    min-width: 0;
    overflow-x: clip;
    text-overflow: ellipsis;
    font: 600 18px/1.4 var(--font-display);
  }
  .title:hover {
    background: rgb(255 255 255 / 0.08);
  }
  .title:focus {
    background: rgb(255 255 255 / 0.16);
    box-shadow: inset 0 0 0 1.5px rgb(255 255 255 / 0.7);
  }
  .inside {
    --dots: -32px;
    position: absolute;
  }

  /* What is held. Its middle is moved to where the icon is (`draw`). */
  .held {
    position: absolute;
    left: 0;
    top: 0;
    width: var(--icon);
    height: var(--icon);
    margin: calc(var(--icon) / -2) 0 0 calc(var(--icon) / -2);
    pointer-events: none;
  }
  .held.landing {
    transition: translate 0.19s var(--ease-out);
  }
  .ghost {
    width: 100%;
    height: 100%;
    transform: scale(1.12);
    filter: drop-shadow(0 12px 18px rgb(0 0 0 / 0.36));
    animation: lift 0.14s var(--ease-out);
  }
  @keyframes lift {
    from {
      transform: none;
    }
  }
  .landing .ghost {
    transform: none;
    filter: none;
    transition:
      transform 0.19s var(--ease-out),
      opacity 0.19s linear;
  }
  .landing.small .ghost {
    transform: scale(0.3);
    opacity: 0.2;
  }

  /* Over the dock: what would happen, and where. */
  .words {
    position: absolute;
    left: 50%;
    bottom: calc(100% + 14px);
    transform: translateX(-50%);
    padding: 4px 10px;
    border-radius: 8px;
    white-space: nowrap;
    font: 500 13px/1.4 var(--font-text);
    color: var(--fg);
    background: var(--panel-solid);
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      0 4px 14px rgb(0 0 0 / 0.3);
    animation: words 0.12s linear;
  }
  @keyframes words {
    from {
      opacity: 0;
    }
  }
  .mark {
    --size: 7px;
    position: absolute;
    width: calc(var(--size) * 2);
    height: var(--size);
    margin: calc(var(--size) * -1) 0 0 calc(var(--size) * -1);
    clip-path: polygon(0 0, 100% 0, 50% 100%);
    background: #fff;
    pointer-events: none;
    animation: words 0.12s linear;
    transition:
      left 0.12s var(--ease-out),
      top 0.12s var(--ease-out);
  }
  .mark.left,
  .mark.right {
    width: var(--size);
    height: calc(var(--size) * 2);
  }
  .mark.left {
    margin-left: 0;
    clip-path: polygon(100% 0, 100% 100%, 0 50%);
  }
  .mark.right {
    clip-path: polygon(0 0, 0 100%, 100% 50%);
  }

  .menu-box {
    position: absolute;
    border-radius: var(--radius-menu);
    background: var(--panel-solid);
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      var(--shadow-panel);
  }

  /* Windows contrast themes: the picture and the tints go, so the grid is a plain canvas and the field a ringed box. */
  @media (forced-colors: active) {
    .grid,
    .grid.plain {
      background-image: none;
      background-color: Canvas;
    }
    .find {
      background: Canvas;
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
    .find:focus-within,
    .title:focus {
      outline: 2px solid Highlight;
    }
    input {
      caret-color: CanvasText;
    }
    .all.behind {
      opacity: 0;
    }
    .plate,
    .sheet,
    .sheet.liquid,
    .words,
    .menu-box {
      background: Canvas;
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
    .mark {
      background: CanvasText;
    }
  }
</style>
