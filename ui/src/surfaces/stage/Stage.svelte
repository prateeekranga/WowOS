<script lang="ts">
  import { flushSync, onMount, untrack } from 'svelte';
  import { innerHeight, innerWidth } from 'svelte/reactivity/window';
  import { bridge } from '../../lib/bridge';
  import { dockGeometry, reservedDepth } from '../../lib/dock/metrics';
  import { searchBox } from '../../lib/search/box';
  import { aroundOf, holdPixelsAmong, type Around, type Part } from '../../lib/glass/around';
  import type { Surface } from '../../lib/glass/steps';
  import {
    startMockCore,
    type ExplorerKey,
    type MockHost,
    type MockOverview,
    type MockPreviews,
    type MockQuick,
    type MockSwitcher,
    type SwitcherKey,
  } from '../../lib/mock/core';
  import {
    barStrip,
    clearFilter,
    clearSize,
    clearUnder,
    judged,
    judgingCut,
    planCut,
    scalesOf,
    shelfZone,
    softFilter,
    stripInputs,
    SOFT,
    type Copy,
    type Cut,
    type Place,
  } from '../../lib/mock/glass';
  import { fillOf, paintMade, wallAsked, wallUrl } from '../../lib/mock/glass-walls';
  import { mockIconUrl } from '../../lib/mock/icons';
  import { stripPane } from '../../lib/mock/pane';
  import { chosenSet } from '../../lib/mock/wallpaper';
  import { placePanel } from '../../lib/panel-place';
  import { connectState, shell } from '../../lib/state.svelte';
  import type { DockPosition, Pane, Rect, ShellState, StripGlass, SurfaceName } from '../../lib/types';
  import { brightness, paintWallpaper } from './wallpaper';

  // The browser preview: a stand-in desktop with each surface in its own frame, the way the real
  // shell gives each its own window. It also plays the part of the core (see `lib/mock/core.ts`).

  let wall: HTMLCanvasElement;
  let panelFrame = $state<HTMLIFrameElement>();
  let panelRect = $state<Rect | null>(null);
  /** The panel hangs under the bar, which then stands in front of the panel's frame: `bar_in_front` in `panels.rs`. */
  let barInFront = $state(false);
  let previews = $state.raw<MockPreviews | null>(null);
  /** They take the place of others, and their pictures do not fade in. */
  let follows = $state(false);
  let quick = $state.raw<MockQuick | null>(null);
  let switcher = $state.raw<MockSwitcher | null>(null);
  /** The App Switcher is open on the stage's own keys: Alt with the key above Tab (`` ` ``), see `onKey`. */
  let switching = false;
  /** The keys of the stand-in's File Explorer, which has the keyboard while no page has it: after a click on the wallpaper. */
  const EXPLORER_KEYS: Record<string, ExplorerKey> = { ' ': 'space', Escape: 'escape', ArrowDown: 'next', ArrowRight: 'next', ArrowUp: 'previous', ArrowLeft: 'previous' };
  /** What is drawn over the page of the view of all windows, and the wallpaper as it is behind that. */
  let overview = $state.raw<MockOverview | null>(null);
  let desk = $state<HTMLCanvasElement>();
  /** Search, the App Grid and the view of all windows: their frames are made once and then shown and hidden, like the real windows. */
  type Overlay = 'search' | 'grid' | 'overview';
  const isOverlay = (name: SurfaceName): name is Overlay => name === 'search' || name === 'grid' || name === 'overview';
  let made = $state<Record<Overlay, boolean>>({ search: false, grid: false, overview: false });
  let visibleOverlay = $state<Overlay | null>(null);
  let settingsOpen = $state(false);
  const frames = $state<Partial<Record<Overlay, HTMLIFrameElement>>>({});

  /** Where the Search window sits: the same sums as the core's (`lib/search/box.ts`), for the one display there is, at a scale of one. */
  function searchRect(): Rect {
    const bounds = { x: 0, y: 0, width: window.innerWidth, height: window.innerHeight };
    return searchBox(bounds, 1, st.settings.bar.height, st.settings.search).window;
  }
  let ready = $state(false);

  /** What lies on the fake desktop, to be dragged onto the dock: there it comes from another program. */
  interface Paper {
    name: string;
    folder: boolean;
  }
  let papers = $state.raw<Paper[]>([
    { name: 'Letter.txt', folder: false },
    { name: 'Trips', folder: true },
  ]);
  /** The one that is held, and where it is. */
  let paper = $state.raw<(Paper & { x: number; y: number }) | null>(null);
  /** The name of what is held, when it is a folder. */
  const heldFolder = $derived(paper?.folder ? paper.name : undefined);
  /** What letting go would do, which Windows shows beside the pointer. */
  let paperWords = $state('');
  /** The point in the dock's frame, or null when it is outside it. */
  const inDock = (e: PointerEvent) => {
    const at = { x: e.clientX - dockFrame.x, y: e.clientY - dockFrame.y };
    return at.x < 0 || at.y < 0 || at.x >= dockFrame.width || at.y >= dockFrame.height ? null : at;
  };
  /** The pointer is pushed against the edge of the screen that the dock is on. */
  const atEdge = (e: PointerEvent) =>
    edge === 'left' ? e.clientX < 5 : edge === 'right' ? e.clientX >= window.innerWidth - 5 : e.clientY >= window.innerHeight - 5;
  function paperDown(e: PointerEvent, taken: Paper) {
    // Held by this element, the pointer does not go to the dock's page, as it does not in a drag from another program.
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    paper = { ...taken, x: e.clientX, y: e.clientY };
  }
  function paperMove(e: PointerEvent) {
    if (!paper) return;
    paper = { ...paper, x: e.clientX, y: e.clientY };
    core.dockPointer({ over: inDock(e) !== null, edge: atEdge(e) });
    core.fileOver(inDock(e), heldFolder);
  }
  function paperUp(e: PointerEvent) {
    if (!paper) return;
    const [{ name }, folder] = [paper, heldFolder];
    paper = null;
    const at = inDock(e);
    if (at) void core.fileDropped(at, folder).then((fate) => fate === 'moved' && (papers = papers.filter((p) => p.name !== name)));
  }
  function paperLost() {
    if (paper) core.fileOver(null);
    paper = null;
  }

  /** What `?wall=` asks for, if anything (`lib/mock/glass-walls.ts`): a made picture, or one of the painter's, which is loaded before the first glass is cut. */
  const asked = wallAsked(location.search);
  let picture: HTMLImageElement | null = null;

  /** The wallpaper at a quarter size, blurred: frosted glass is cut from this, and the text colour of the bar and the dock is judged on it. */
  const soft = document.createElement('canvas');
  /** The wallpaper at half the display's size, hardly blurred: liquid glass is cut from this. It is made while liquid glass is chosen and let go of otherwise. */
  const clear = document.createElement('canvas');
  /** How often the wallpaper has been painted, and which painting the clear copy was made from (-1: none). */
  let paintings = 0;
  let clearOf = -1;
  /** What the wallpaper and the strips were last made for, so that a change of something else does not make them again. */
  let paintedKey = '';
  let cutKey = '';
  /** The first painting waits for a picture that `?wall=` asks for. */
  let started = false;

  const host: MockHost = {
    showPanel({ from, anchor, width, height, pad, pane }) {
      const { x, y } = from === 'dock' ? dockFrame : { x: 0, y: 0 };
      const opener = { ...anchor.rect, x: x + anchor.rect.x, y: y + anchor.rect.y };
      // What opens from the dock keeps clear of the menu bar.
      const top = from === 'dock' ? barHeight : 0;
      const area = { x: 0, y: top, width: window.innerWidth, height: window.innerHeight - top };
      const r = placePanel(opener, anchor.side, anchor.align, { width, height }, area);
      panelRect = { x: r.x - pad, y: r.y - pad, width: r.width + pad * 2, height: r.height + pad * 2 };
      barInFront = from === 'bar' && anchor.side === 'below';
      // Keys go to the panel while it is open.
      queueMicrotask(() => panelFrame?.contentWindow?.focus());
      return backdrop(pane, 'panel', r);
    },
    hidePanel() {
      panelRect = null;
    },
    screen: () => ({ width: window.innerWidth, height: window.innerHeight, dock: dockFrame }),
    showPreviews(shown) {
      follows = previews !== null;
      previews = shown;
      return shown && backdrop(shown.pane, 'panel', shown.content);
    },
    windowRect: (id) => (s?.front.windowId === id && s.front.maximized ? workArea : rectOf(id)),
    workArea: () => workArea,
    showQuick(shown) {
      quick = shown;
      // A click in it takes the keyboard there. In the real shell that stays with whoever lists the file.
      if (!shown) queueMicrotask(() => (panelRect ? panelFrame : visibleOverlay === 'search' ? frames.search : undefined)?.contentWindow?.focus());
      return shown && backdrop(shown.pane, 'panel', shown.content);
    },
    showSwitcher(shown) {
      switcher = shown;
      // A click ends it with Alt still held: the next press of the key opens it anew.
      if (!shown) switching = false;
      return shown && backdrop(shown.pane, 'panel', shown.content);
    },
    showOverview(next) {
      overview = next;
      // What it glides to next is reckoned from here.
      flushSync();
      if (!desk) return;
      if (next?.lasts === 0) {
        [desk.width, desk.height] = [wall.width, wall.height];
        desk.getContext('2d')!.drawImage(wall, 0, 0);
      }
      void desk.offsetWidth;
    },
    openSurface(name) {
      if (name === 'settings') settingsOpen = true;
      else if (isOverlay(name)) made[name] = true;
    },
    showSurface(name) {
      if (!isOverlay(name)) return;
      visibleOverlay = name;
      // Keys go to the surface while it is open.
      queueMicrotask(() => frames[name]?.contentWindow?.focus());
    },
    backdropFor(name, pane) {
      const whole = { x: 0, y: 0, width: window.innerWidth, height: window.innerHeight };
      // Search has the glass of a panel, and so has the App Grid where it is a sheet in a window. Over the whole display, it and the view of all
      // windows lie on a dimmed picture and stay frosted, with no limit.
      if (name === 'search') return backdrop(pane, 'panel', searchRect());
      return backdrop(pane, name === 'grid' && st.settings.appGrid.frame === 'window' ? 'panel' : 'grid', whole);
    },
    closeSurface(name) {
      if (name === 'settings') settingsOpen = false;
      else if (visibleOverlay === name) visibleOverlay = null;
    },
    themeChanged() {
      // The picture follows the theme only where it is the stand-in's own or a design that follows it. The strips follow below.
      if (desktopKey(core.state) !== paintedKey) repaint();
    },
    fileWords(words) {
      paperWords = words;
    },
  };

  const core = startMockCore(host);
  const s = $derived(shell.s);
  /** The state the glass is cut for: the pages' copy of it once they have it, the core's own before. */
  const st = $derived(shell.s ?? core.state);

  const barHeight = $derived(st.settings.bar.height);
  const edge = $derived(st.dockEdge);
  const dockGeo = $derived(dockGeometry(st.settings.dock, edge));
  /** Where the dock's frame is: along the whole of its edge, and at a side from the menu bar down. The same as in `layout.rs`. */
  const dockFrame: Rect = $derived.by(() => {
    const [width, height, depth] = [innerWidth.current ?? 0, innerHeight.current ?? 0, dockGeo.windowDepth];
    if (edge === 'bottom') return { x: 0, y: height - depth, width, height: depth };
    return { x: edge === 'left' ? 0 : width - depth, y: barHeight, width: depth, height: height - barHeight };
  });
  /** The dock has slid away: see `settleDock` in the mock core. */
  const dockHidden = $derived(s?.dockHidden ?? false);
  /** What a window that fills the screen may cover. A dock that never hides keeps its strip, as in the real shell. */
  const workArea: Rect = $derived.by(() => {
    const strip = (s?.settings.dock.autoHide ?? 'never') === 'never' ? reservedDepth(dockGeo) : 0;
    const beside = (at: DockPosition) => (edge === at ? strip : 0);
    const [width, height] = [innerWidth.current ?? 0, innerHeight.current ?? 0];
    return { x: beside('left'), y: barHeight, width: width - beside('left') - beside('right'), height: height - barHeight - beside('bottom') };
  });
  /** Where a window of the stand-in is, and how large. */
  function rectOf(id: number): Rect {
    const [width, height] = [innerWidth.current ?? 0, innerHeight.current ?? 0];
    const share = (length: number, percent: number) => Math.round((length * percent) / 100);
    return {
      x: share(width, 9 + ((id * 37) % 28)),
      y: share(height, 11 + ((id * 53) % 20)),
      width: Math.max(320, share(width, 34 + ((id * 29) % 19))),
      height: Math.max(220, share(height, 40 + ((id * 17) % 19))),
    };
  }

  interface Seen {
    id: number;
    title: string;
    focused: boolean;
    minimized: boolean;
    zoomed: boolean;
    icon: string;
    app: string;
  }
  /** Windows of the stand-in apps, so that clicking in the dock visibly does something. */
  const windows = $derived.by(() => {
    const list: Seen[] = [];
    for (const item of s?.dock ?? []) {
      if (item.kind !== 'app') continue;
      for (const { id, title, focused, minimized } of item.windows) {
        // Window > Zoom in the menu bar makes the window in front fill the screen.
        const zoomed = s!.front.windowId === id && s!.front.maximized;
        list.push({ id, title, focused, minimized, zoomed, icon: item.icon, app: item.name });
      }
    }
    return list;
  });
  const boxOf = ({ x, y, width, height }: Rect) => `left: ${x}px; top: ${y}px; width: ${width}px; height: ${height}px`;

  /** Tells the mock core when the pointer is over the dock's frame, as the real core's pointer loop knows. */
  function watchDock(frame: HTMLIFrameElement) {
    const enter = () => core.dockPointer({ over: true, edge: false });
    const leave = () => core.dockPointer({ over: false });
    frame.addEventListener('pointerenter', enter);
    frame.addEventListener('pointerleave', leave);
    return () => {
      frame.removeEventListener('pointerenter', enter);
      frame.removeEventListener('pointerleave', leave);
    };
  }

  /**
   * Tells the mock core where on the stage the pointer is while it is over this frame: its page has the pointer then, and the stage
   * hears nothing. The real core sees the pointer wherever it is.
   */
  function follow(frame: HTMLIFrameElement) {
    const onDock = frame.title === 'Dock';
    const moved = (e: PointerEvent) => {
      const { left, top } = frame.getBoundingClientRect();
      core.pointerAt({ x: left + e.clientX, y: top + e.clientY }, onDock);
    };
    // The page loads after the frame is there.
    const loaded = () => frame.contentWindow?.addEventListener('pointermove', moved);
    frame.addEventListener('load', loaded);
    return () => frame.removeEventListener('load', loaded);
  }

  function frameUrl(surface: SurfaceName): string {
    const url = new URL(location.href);
    url.search = `?surface=${surface}`;
    return url.href;
  }

  /** The clear copy, made from the wallpaper as it is painted now: half its size, hardly blurred and a little more colourful, as the core makes it. */
  function clearCopy(): HTMLCanvasElement {
    if (clearOf !== paintings) {
      const size = clearSize(wall.width, wall.height);
      [clear.width, clear.height] = [size.width, size.height];
      const ctx = clear.getContext('2d')!;
      // A sharp copy first, so the blurred one on top has something solid under its faded edges.
      ctx.filter = clearUnder();
      ctx.drawImage(wall, 0, 0, size.width, size.height);
      ctx.filter = clearFilter();
      ctx.drawImage(wall, 0, 0, size.width, size.height);
      ctx.filter = 'none';
      clearOf = paintings;
    }
    return clear;
  }

  /** The clear copy is let go of while frosted glass is chosen, as the core lets go of its own, and made again when it is wanted. */
  function settleClear(material: Pane['material']) {
    if (material === 'liquid') clearCopy();
    else if (clearOf !== -1) {
      [clear.width, clear.height] = [0, 0];
      clearOf = -1;
    }
  }

  /** What lies around each place of a copy, for dark glass over something very bright: made once for each painting, when it is first wanted. */
  const surroundings: Record<Copy, { of: number; around: Around | null }> = { clear: { of: -1, around: null }, blurred: { of: -1, around: null } };
  function partAround({ copy, source }: Cut, from: HTMLCanvasElement): Part | null {
    const known = surroundings[copy];
    if (known.of !== paintings) {
      known.of = paintings;
      known.around = from.width && from.height ? aroundOf(from.getContext('2d')!.getImageData(0, 0, from.width, from.height).data, from.width, from.height) : null;
    }
    const { x, y, width, height } = source;
    return known.around && { around: known.around, x: x / from.width, y: y / from.height, width: width / from.width, height: height / from.height };
  }

  /** What a cut makes: the part of its copy, held under the limit where it has one. */
  function render(cut: Cut): HTMLCanvasElement {
    const out = document.createElement('canvas');
    out.width = cut.width;
    out.height = cut.height;
    const ctx = out.getContext('2d')!;
    const { x, y, width, height } = cut.source;
    const from = cut.copy === 'clear' ? clearCopy() : soft;
    ctx.drawImage(from, x, y, width, height, 0, 0, out.width, out.height);
    if (cut.hold) {
      const pixels = ctx.getImageData(0, 0, out.width, out.height);
      holdPixelsAmong(pixels.data, out.width, cut.hold, cut.hold.scheme === 'dark' ? partAround(cut, from) : null);
      ctx.putImageData(pixels, 0, 0);
    }
    return out;
  }

  const address = (canvas: HTMLCanvasElement, cut: Cut): string => (cut.type === 'image/jpeg' ? canvas.toDataURL(cut.type, 0.9) : canvas.toDataURL(cut.type));

  const scales = () => scalesOf(wall.width, window.innerWidth);

  /** The picture behind a piece of glass that opens over the desktop, for the pane it was opened with, or none for a pane that has none. */
  function backdrop(pane: Pane, place: Place, rect: Rect): string | null {
    const cut = planCut(pane, place, rect, scales());
    return cut && address(render(cut), cut);
  }

  /** Which picture the desktop has, which is what the glass is cut from: it is made again only when this changes. */
  function desktopKey(state: ShellState): string {
    if (asked) return 'asked';
    const chosen = chosenSet(state.settings.wallpaper, state.appearance.theme);
    return chosen ? JSON.stringify([chosen.design, chosen.palette, chosen.scheme, chosen.seed]) : state.appearance.theme;
  }

  /** What the strips are made for besides the picture: where they lie, and what makes their pane. */
  function stripKey(state: ShellState): string {
    const depth = dockGeometry(state.settings.dock, state.dockEdge).windowDepth;
    return JSON.stringify([state.settings.bar.height, state.dockEdge, depth, ...stripInputs(state.settings, state.appearance)]);
  }

  /** Puts the picture of the desktop on the wall: a made one or one of the painter's where `?wall=` asks, else the chosen design, else the stand-in's own. */
  function paintDesktop(ctx: CanvasRenderingContext2D, w: number, h: number) {
    if (asked && 'made' in asked) return paintMade(ctx, asked.made, w, h);
    if (picture) {
      const { sx, sy, sw, sh, dx, dy, dw, dh } = fillOf(picture, w, h);
      ctx.imageSmoothingQuality = 'high';
      return ctx.drawImage(picture, sx, sy, sw, sh, dx, dy, dw, dh);
    }
    const { settings, appearance } = core.state;
    paintWallpaper(ctx, w, h, appearance.theme, chosenSet(settings.wallpaper, appearance.theme) ?? undefined);
  }

  function repaint() {
    if (!started) return;
    const w = window.innerWidth;
    const h = window.innerHeight;
    const dpr = window.devicePixelRatio || 1;
    wall.width = Math.round(w * dpr);
    wall.height = Math.round(h * dpr);
    paintDesktop(wall.getContext('2d')!, wall.width, wall.height);
    paintings += 1;
    paintedKey = desktopKey(core.state);

    soft.width = Math.ceil(w * SOFT.scale);
    soft.height = Math.ceil(h * SOFT.scale);
    const ctx = soft.getContext('2d')!;
    // A sharp copy first, so the blurred one on top has something solid under its faded edges.
    ctx.filter = 'none';
    ctx.drawImage(wall, 0, 0, soft.width, soft.height);
    ctx.filter = softFilter();
    ctx.drawImage(wall, 0, 0, soft.width, soft.height);
    ctx.filter = 'none';
    glass();
  }

  /**
   * Hands the bar and the dock their pictures, as the core does in the real shell: each is cut from the copy that its kind of glass shows, held under
   * the limit of its strength and written, together with the text colour that the blurred copy under it judges. Its pane comes from the same
   * sums as the core's. A strip that is solid has no picture.
   */
  function glass() {
    const { settings, appearance } = core.state;
    settleClear(settings.appearance.material);
    const sizes = scales();
    const strip = (surface: 'bar' | 'dock', place: Surface, rect: Rect, judgedOn: Rect, own: StripGlass) => {
      const scheme = judged(brightness(render(judgingCut(judgedOn, sizes))));
      const cut = planCut(stripPane(settings, appearance, own, scheme), place, rect, sizes);
      core.setGlass(surface, cut ? { image: address(render(cut), cut), scheme } : { scheme });
    };
    const bar = barStrip(window.innerWidth, barHeight);
    strip('bar', 'bar', bar, bar, settings.bar.glass);
    strip('dock', 'shelf', dockFrame, shelfZone(dockFrame, edge), settings.dock.glass);
    cutKey = stripKey(core.state);
  }

  /** Waits for the picture that `?wall=` names, which glass must not be cut before. A missing one leaves the drawing as it is, and says so once. */
  async function loadPicture(word: string): Promise<HTMLImageElement | null> {
    const image = new Image();
    image.src = wallUrl(word);
    try {
      await image.decode();
      return image;
    } catch {
      console.warn(`[stage] ?wall=${word}: no picture ${wallUrl(word)}, so the drawing stays`);
      return null;
    }
  }

  onMount(() => {
    const begin = () => {
      started = true;
      repaint();
      void connectState(bridge()).then(() => (ready = true));
    };
    if (asked && 'picture' in asked) {
      void loadPicture(asked.picture).then((image) => {
        picture = image;
        begin();
      });
    } else begin();
    let timer: ReturnType<typeof setTimeout>;
    const onResize = () => {
      clearTimeout(timer);
      timer = setTimeout(repaint, 120);
    };
    // The pointer left the page altogether, so it is neither over the dock nor at the edge.
    const onLeave = () => {
      core.dockPointer({ over: false, edge: false });
      core.pointerAt(null);
    };
    const onMove = (e: PointerEvent) => core.pointerAt({ x: e.clientX, y: e.clientY });
    // Alt+Tab belongs to the computer, so the stage borrows the key above Tab: Alt+` opens the App Switcher and goes on, Shift turns it round, the arrows,
    // Home, End, Enter and Escape are as on the real one, and letting go of Alt goes to the app that is chosen.
    const SWITCHER_KEYS: Record<string, SwitcherKey> = {
      ArrowRight: 'next',
      ArrowDown: 'next',
      ArrowLeft: 'back',
      ArrowUp: 'back',
      Home: 'first',
      End: 'last',
      Enter: 'go',
      Escape: 'escape',
    };
    const onSwitcherKey = (e: KeyboardEvent): boolean => {
      if (e.type === 'keyup') {
        if (e.key !== 'Alt' || !switching) return false;
        switching = false;
        core.switcherKey('letGo');
        return true;
      }
      if (!e.altKey) return false;
      if (e.code === 'Backquote') {
        core.switcherKey(switching ? (e.shiftKey ? 'back' : 'next') : e.shiftKey ? 'beginBack' : 'begin');
        switching = true;
        return true;
      }
      const key = SWITCHER_KEYS[e.key];
      if (!switching || !key) return false;
      if (key === 'go' || key === 'escape') switching = false;
      core.switcherKey(key);
      return true;
    };
    const onKey = (e: KeyboardEvent) => {
      if (onSwitcherKey(e)) {
        e.preventDefault();
        return;
      }
      // Letting go is listened for only for Alt.
      const key = e.type === 'keydown' ? EXPLORER_KEYS[e.key] : undefined;
      if (!key) return;
      e.preventDefault();
      core.explorerKey(key);
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('keyup', onKey);
    window.addEventListener('pointermove', onMove);
    window.addEventListener('resize', onResize);
    document.documentElement.addEventListener('pointerleave', onLeave);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('keyup', onKey);
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('resize', onResize);
      document.documentElement.removeEventListener('pointerleave', onLeave);
      clearTimeout(timer);
    };
  });

  // The desktop is painted again when its picture changes (the source, the design, the set of colours, the scheme, the seed, or the theme where it
  // follows that), and the strips are cut again when anything that makes their pane changes or the bar or the dock change their size: each once.
  // The window being resized is the timer's business: the picture it is cut from has to be painted again for it.
  const wallKey = $derived(desktopKey(st));
  const stripsKey = $derived(stripKey(st));
  $effect(() => {
    const key = wallKey;
    if (ready && key !== paintedKey) untrack(repaint);
  });
  $effect(() => {
    const key = stripsKey;
    if (ready && key !== cutKey) untrack(glass);
  });
</script>

{#snippet inside(w: Seen)}
  <div class="titlebar">
    <img src={mockIconUrl(w.icon, 64, s?.settings.appearance.appIcons)} alt="" />
    <span class="title">{w.title}</span>
    <button aria-label="Minimize" tabindex="-1" onpointerdown={(e) => e.stopPropagation()} onclick={() => bridge().invoke('minimize_window', { id: w.id })}>
      <svg viewBox="0 0 10 10" width="10" height="10"><path d="M1 5h8" stroke="currentColor" fill="none" /></svg>
    </button>
    <button class="close" aria-label="Close" tabindex="-1" onpointerdown={(e) => e.stopPropagation()} onclick={() => bridge().invoke('close_window', { id: w.id })}>
      <svg viewBox="0 0 10 10" width="10" height="10"><path d="M1 1l8 8M9 1L1 9" stroke="currentColor" fill="none" /></svg>
    </button>
  </div>
  <div class="body">
    <img src={mockIconUrl(w.icon, 64, s?.settings.appearance.appIcons)} alt="" />
    <span>{w.app}</span>
  </div>
{/snippet}

<div class="stage" data-scheme={s?.appearance.theme ?? 'dark'} style:--bar="{barHeight}px">
  <canvas class="wall" bind:this={wall}></canvas>

  <div class={['desk', { aside: edge === 'right' }]}>
    {#each papers as p (p.name)}
      <div class="paper" role="presentation" onpointerdown={(e) => paperDown(e, p)} onpointermove={paperMove} onpointerup={paperUp} onpointercancel={paperLost} onlostpointercapture={paperLost}>
        <span class={p.folder ? 'binder' : 'sheet'}></span>
        <span>{p.name}</span>
      </div>
    {/each}
  </div>
  {#if paper}
    <div class="paper held" style:left="{paper.x}px" style:top="{paper.y}px" aria-hidden="true">
      <span class={paper.folder ? 'binder' : 'sheet'}></span>
      <span class="words">{paperWords}</span>
    </div>
  {/if}

  {#each windows.filter((w) => !w.minimized) as w (w.id)}
    <div
      class={['window', { focused: w.focused, zoomed: w.zoomed }]}
      style={boxOf(w.zoomed ? workArea : rectOf(w.id))}
      role="presentation"
      onpointerdown={() => bridge().invoke('activate_window', { id: w.id })}
    >
      {@render inside(w)}
    </div>
  {/each}

  {#if panelRect}
    <!-- A panel closes when anything else is clicked. -->
    <div class="catcher" role="presentation" onpointerdown={() => core.panelDismissed()}></div>
  {/if}

  {#if ready}
    <iframe
      class={['surface', { raised: visibleOverlay === 'grid' || visibleOverlay === 'overview', away: dockHidden }]}
      title="Dock"
      src={frameUrl('dock')}
      style:left="{dockFrame.x}px"
      style:top="{dockFrame.y}px"
      style:width="{dockFrame.width}px"
      style:height="{dockFrame.height}px"
      {@attach watchDock}
      {@attach follow}
    ></iframe>
    {#if dockHidden}
      <!-- A dock that has hidden itself comes back when the pointer is pushed against the edge it is on. -->
      <div class="edge" data-edge={edge} role="presentation" onpointerenter={() => core.dockPointer({ edge: true })} onpointerleave={() => core.dockPointer({ edge: false })}></div>
    {/if}
    <iframe
      class={['surface', { front: barInFront }]}
      title="Menu Bar"
      src={frameUrl('bar')}
      style:left="0"
      style:top="0"
      style:width="100%"
      style:height="{barHeight}px"
    ></iframe>
    <iframe
      class={['surface', 'panel', { hidden: panelRect === null }]}
      title="Panel"
      src={frameUrl('panel')}
      bind:this={panelFrame}
      style:left="{panelRect?.x ?? 0}px"
      style:top="{panelRect?.y ?? 0}px"
      style:width="{panelRect?.width ?? 480}px"
      style:height="{panelRect?.height ?? 480}px"
    ></iframe>
    <iframe
      class={['surface', 'panel', { hidden: previews === null }]}
      title="Previews"
      src={frameUrl('previews')}
      {@attach follow}
      style:left="{(previews?.content.x ?? 0) - (previews?.pad ?? 0)}px"
      style:top="{(previews?.content.y ?? 0) - (previews?.pad ?? 0)}px"
      style:width="{(previews?.content.width ?? 400) + (previews?.pad ?? 0) * 2}px"
      style:height="{(previews?.content.height ?? 200) + (previews?.pad ?? 0) * 2}px"
    ></iframe>
    <!-- The pictures of the windows, which Windows draws over the page of the previews. -->
    {#each previews?.pictures ?? [] as { id, icon, minimized, rect } (id)}
      <div
        class={['shot', { minimized, follows }]}
        style:left="{rect.x}px"
        style:top="{rect.y}px"
        style:width="{rect.width}px"
        style:height="{rect.height}px"
        aria-hidden="true"
      >
        <img src={mockIconUrl(icon, 64, s?.settings.appearance.appIcons)} alt="" />
      </div>
    {/each}
    <iframe
      class={['surface', 'quick', { hidden: quick === null }]}
      title="Quick Preview"
      src={frameUrl('quick')}
      style:left="{(quick?.content.x ?? 0) - (quick?.pad ?? 0)}px"
      style:top="{(quick?.content.y ?? 0) - (quick?.pad ?? 0)}px"
      style:width="{(quick?.content.width ?? 800) + (quick?.pad ?? 0) * 2}px"
      style:height="{(quick?.content.height ?? 600) + (quick?.pad ?? 0) * 2}px"
    ></iframe>
    <iframe
      class={['surface', 'switcher', { hidden: switcher === null }]}
      title="App Switcher"
      src={frameUrl('switcher')}
      style:left="{(switcher?.content.x ?? 0) - (switcher?.pad ?? 0)}px"
      style:top="{(switcher?.content.y ?? 0) - (switcher?.pad ?? 0)}px"
      style:width="{(switcher?.content.width ?? 800) + (switcher?.pad ?? 0) * 2}px"
      style:height="{(switcher?.content.height ?? 200) + (switcher?.pad ?? 0) * 2}px"
    ></iframe>
    {#if visibleOverlay === 'search'}
      <!-- Search closes when anything else is clicked. -->
      <div class="catcher over" role="presentation" onpointerdown={() => core.overlayDismissed()}></div>
    {/if}
    {#if made.grid}
      <iframe class={['surface', 'overlay', { hidden: visibleOverlay !== 'grid' }]} title="App Grid" src={frameUrl('grid')} bind:this={frames.grid}></iframe>
    {/if}
    {#if made.overview}
      <iframe class={['surface', 'overlay', { hidden: visibleOverlay !== 'overview' }]} title="All Windows" src={frameUrl('overview')} bind:this={frames.overview}></iframe>
    {/if}
    {#if overview}
      {const { rect, strength } = $derived(overview.desktop)}
      <!-- What Windows draws over that page: the desktop as it is, and the pictures of the windows. -->
      <canvas
        class="wall over"
        bind:this={desk}
        style:clip-path="inset({rect.y}px {(innerWidth.current ?? 0) - rect.x - rect.width}px {(innerHeight.current ?? 0) - rect.y - rect.height}px {rect.x}px)"
        style:opacity={strength}
        style:transition-duration="{overview.lasts}ms"
        style:visibility={visibleOverlay === 'overview' ? 'visible' : 'hidden'}
      ></canvas>
      {#each overview.pictures as { id, home, place, strength } (id)}
        {const w = $derived(windows.find((one) => one.id === id))}
        {#if w}
          <div
            class="window glide"
            style:width="{home.width}px"
            style:height="{home.height}px"
            style:transform="translate({place.x}px, {place.y}px) scale({place.width / home.width})"
            style:opacity={strength}
            style:transition-duration="{overview.lasts}ms"
            style:visibility={visibleOverlay === 'overview' ? 'visible' : 'hidden'}
            aria-hidden="true"
          >
            {@render inside(w)}
          </div>
        {/if}
      {/each}
    {/if}
    {#if made.search}
      {const r = $derived(searchRect())}
      <iframe
        class={['surface', 'search', { hidden: visibleOverlay !== 'search' }]}
        title="Search"
        src={frameUrl('search')}
        bind:this={frames.search}
        style:left="{r.x}px"
        style:top="{r.y}px"
        style:width="{r.width}px"
        style:height="{r.height}px"
      ></iframe>
    {/if}
    {#if settingsOpen}
      <iframe class="surface overlay windowed" title="Settings" src={frameUrl('settings')}></iframe>
    {/if}
  {/if}
</div>

<style>
  .stage {
    position: absolute;
    inset: 0;
    overflow: hidden;
    background: #0b1030;
  }
  .wall {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }

  .wall.over {
    z-index: 51;
    pointer-events: none;
    transition: opacity 0s linear;
  }

  .surface {
    position: absolute;
    border: 0;
    background: transparent;
    z-index: 30;
    /* Must match the colour scheme of the page inside, or the browser paints the frame opaque. */
    color-scheme: dark;
  }
  .surface.panel {
    z-index: 40;
  }
  .surface.panel.hidden {
    visibility: hidden;
    pointer-events: none;
  }
  /* The frame of a panel reaches over the bar with the room for its shadow. Behind it the bar would hear of no press and no pointer there. */
  .surface.front {
    z-index: 42;
  }
  .shot {
    position: absolute;
    z-index: 41;
    display: grid;
    place-items: center;
    border-radius: 3px;
    border-top: 9px solid rgb(127 127 127 / 0.28);
    background: var(--panel-solid);
    pointer-events: none;
    animation: shot 0.1s 0.04s linear backwards;
  }
  .shot.follows {
    animation-duration: 0s;
  }
  .shot.minimized {
    opacity: 0.55;
  }
  .shot img {
    width: 26px;
    height: 26px;
    opacity: 0.6;
  }
  @keyframes shot {
    from {
      opacity: 0;
    }
  }
  .surface.overlay {
    inset: 0;
    width: 100%;
    height: 100%;
    z-index: 50;
  }
  .surface.search {
    z-index: 56;
  }
  /* In front of whatever lists the file. */
  .surface.quick {
    z-index: 57;
  }
  /* In front of everything, as the real one is. */
  .surface.switcher {
    z-index: 58;
  }
  .surface.hidden {
    visibility: hidden;
    pointer-events: none;
  }
  /* The dock stays in reach above the App Grid and the view of all windows, as the real one does. */
  .surface.raised {
    z-index: 52;
  }
  /* Hidden, the dock's frame lets the pointer through to what is under it. */
  .surface.away {
    pointer-events: none;
  }
  .edge {
    position: absolute;
    inset: auto 0 0 0;
    height: 5px;
    z-index: 31;
  }
  .edge:not([data-edge='bottom']) {
    inset: 0 auto 0 0;
    width: 5px;
    height: auto;
  }
  .edge[data-edge='right'] {
    inset: 0 0 0 auto;
  }
  .catcher.over {
    z-index: 55;
  }
  .surface.overlay.windowed {
    inset: auto;
    left: 50%;
    top: 50%;
    z-index: 58;
    width: min(880px, 92%);
    height: min(620px, 80%);
    transform: translate(-50%, -50%);
    border-radius: 12px;
    box-shadow: 0 30px 80px rgb(0 0 0 / 0.5);
  }

  .catcher {
    position: absolute;
    inset: 0;
    z-index: 20;
  }

  .desk {
    position: absolute;
    top: calc(var(--bar) + 18px);
    right: 24px;
    display: grid;
    gap: 18px;
  }
  /* The dock's frame would lie over it. */
  .desk.aside {
    right: auto;
    left: 24px;
  }
  .paper {
    width: 84px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: #fff;
    text-shadow: 0 1px 3px rgb(0 0 0 / 0.7);
    touch-action: none;
    user-select: none;
  }
  .paper.held {
    position: absolute;
    z-index: 60;
    width: auto;
    flex-direction: row;
    align-items: flex-start;
    /* Above the pointer, and not over the icon it is on. */
    transform: translate(8px, calc(-100% + 10px));
    pointer-events: none;
    opacity: 0.85;
  }
  .sheet {
    width: 38px;
    height: 48px;
    border-radius: 3px;
    background: linear-gradient(#fff, #e6e9f2);
    box-shadow:
      0 0 0 0.5px rgb(0 0 0 / 0.3),
      0 3px 10px rgb(0 0 0 / 0.35);
  }
  .binder {
    position: relative;
    width: 50px;
    height: 38px;
    margin: 5px 0;
    border-radius: 3px 6px 5px 5px;
    background: linear-gradient(#ffd977, #eeb23c);
    box-shadow:
      0 0 0 0.5px rgb(0 0 0 / 0.3),
      0 3px 10px rgb(0 0 0 / 0.35);
  }
  .binder::before {
    content: '';
    position: absolute;
    top: -5px;
    left: 0;
    width: 21px;
    height: 7px;
    border-radius: 4px 5px 0 0;
    background: #e3a42f;
  }
  .words:not(:empty) {
    padding: 2px 7px 3px;
    border-radius: 4px;
    color: var(--fg);
    text-shadow: none;
    background: var(--panel-solid);
    box-shadow: 0 1px 5px rgb(0 0 0 / 0.4);
  }

  .window {
    position: absolute;
    z-index: 1;
    display: flex;
    flex-direction: column;
    border-radius: 9px;
    overflow: hidden;
    color: var(--fg);
    background: var(--panel-solid);
    box-shadow:
      0 0 0 0.5px rgb(0 0 0 / 0.5),
      0 12px 36px rgb(0 0 0 / 0.3);
    filter: saturate(0.85) brightness(0.94);
  }
  .window.focused {
    z-index: 2;
    filter: none;
    box-shadow:
      0 0 0 0.5px rgb(0 0 0 / 0.55),
      0 24px 70px rgb(0 0 0 / 0.45);
  }
  /* Filling the screen, between the menu bar and whatever the dock keeps for itself. */
  .window.zoomed {
    border-radius: 0;
  }
  /* A picture of one, in the view of all windows. */
  .window.glide {
    z-index: 51;
    left: 0;
    top: 0;
    filter: none;
    box-shadow: none;
    transform-origin: 0 0;
    pointer-events: none;
    transition:
      transform 0s cubic-bezier(0.32, 0.08, 0.16, 1),
      opacity 0s cubic-bezier(0.32, 0.08, 0.16, 1);
  }
  .titlebar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding-left: 10px;
    font-size: 12px;
    background: rgb(127 127 127 / 0.1);
  }
  .titlebar img {
    width: 16px;
    height: 16px;
  }
  .title {
    flex: 1;
    min-width: 0;
    overflow-x: clip;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .titlebar button {
    width: 44px;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--fg-dim);
  }
  .titlebar button:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .titlebar button.close:hover {
    background: #e5383b;
    color: #fff;
  }
  .body {
    flex: 1;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 10px;
    color: var(--fg-faint);
    font-size: 15px;
  }
  .body img {
    width: 72px;
    height: 72px;
    opacity: 0.5;
  }
</style>
