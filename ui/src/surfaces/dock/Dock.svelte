<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { devicePixelRatio as pixelRatio } from 'svelte/reactivity/window';
  import { scale } from 'svelte/transition';
  import { createAnnouncer } from '../../lib/announce';
  import { bridge } from '../../lib/bridge';
  import { countsAsClick, firstClickOf, type FirstClick } from '../../lib/dock/click';
  import { dockLabel, movedText, noticeShows, pinPosition, startFailedText, startFailure, type Notice } from '../../lib/dock/describe';
  import { NOTHING_TAKES, filesEvent, takenBy, type FilesEvent } from '../../lib/dock/files';
  import { labelMiddle, layoutDock, offsetBetween, onTheWay, parted, restLength, slotAt, type DockLayout, type Offset } from '../../lib/dock/layout';
  import { shownItems } from '../../lib/dock/items';
  import { bareRing, markFor } from '../../lib/dock/marks';
  import { LABEL_ZONE_BESIDE, LEAST_FITTED, dockGeometry, fittingScale, fittingSize, maxGrowth } from '../../lib/dock/metrics';
  import { canDrag, clickTarget, dragThreshold, folderPlace, isOut, planDrop, removeDistance, type DropPlan } from '../../lib/dock/reorder';
  import { Rest, placeOfIcon, shownIn } from '../../lib/dock/rest';
  import { dayOf, watchDay, type Day } from '../../lib/dock/today';
  import { depthOf, isUpright, lengthOf, opensOn, rectOf, shift, shelfBox, spotAt, stretchOf, type Frame } from '../../lib/dock/side';
  import { holdStrip, lookOf, tintStyle } from '../../lib/glass/strip';
  import { Spring } from '../../lib/motion/spring';
  import { OPEN_FOLDER, anchorOf, openMenu, openNewest, openPanel } from '../../lib/panel';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  // Named so, because this file has a `still` of its own (it holds the dock still while something is open at an icon).
  import { still as keepStill } from '../../lib/taste.svelte';
  import type { Anchor, DockItem, DockPosition, Rect } from '../../lib/types';
  import Mark from './Mark.svelte';
  import { dockMenu, runDockChoice } from './menus';
  import Shelf from './Shelf.svelte';
  import Today from './Today.svelte';

  // "Up", "above" and "bottom" are meant as in `lib/dock/side.ts`: seen from the edge of the screen that the dock is on.

  const s = $derived(shell.s!);
  const cfg = $derived(s.settings.dock);
  /** The day the tile of the date shows. It is looked at once a minute, and only while the tile is in the dock. */
  let day = $state.raw<Day>(dayOf(new Date()));
  $effect(() => (cfg.items.today === 'off' ? undefined : watchDay((now) => (day = now))));
  /** What is drawn: the core's list, with the dock's own items where the person has put them (`lib/dock/items.ts`). */
  const items = $derived(shownItems(s.dock, cfg, day.full));
  const glass = $derived(s.glass.dock);

  // The dock draws the strip that the core sent once its picture is decoded: until then the one before stays, with its own tint and text colour, so that
  // a picture never stands with the tint of another and nothing flashes bare between two.
  const firstStrip = untrack(() => glass);
  let shown = $state.raw(firstStrip);
  const stripHold = holdStrip(firstStrip, (strip) => (shown = strip));
  $effect(() => stripHold.give(glass));
  $effect(() => () => stripHold.stop());
  const look = $derived(lookOf(shown, 'shelf'));

  /** The edge the dock is drawn at: see "Another edge" below. */
  let edge = $state<DockPosition>(untrack(() => s.dockEdge));
  /** It has just been drawn at another edge, and is still out of sight there. */
  let turning = $state(false);
  const upright = $derived(isUpright(edge));
  // The size of the window.
  let width = $state(0);
  let height = $state(0);
  const win: Frame = $derived({ edge, width, height });

  const separators = $derived(items.map((i) => i.kind === 'separator'));
  /** The icons are smaller than the setting says when the screen is not long enough for all of them. */
  const size = $derived(width === 0 ? cfg.size : fittingSize(separators, cfg, lengthOf(win)));
  const wished = $derived(dockGeometry({ ...cfg, size }, edge, LEAST_FITTED));
  /** The dock with as much magnification as stays inside the screen, whichever icon the pointer is on: the one under it is smaller for a dock that is full, never cut. */
  const geo = $derived(width === 0 ? wished : { ...wished, maxScale: fittingScale(separators, wished, lengthOf(win)) });
  /** How far up the icons stand, and how far up the shelf ends. */
  const base = $derived(geo.edge + geo.padBottom);
  const shelfTop = $derived(geo.edge + geo.shelfHeight);
  /** Device pixels per CSS pixel. It changes when the dock goes to a display of another scale. */
  const ratio = $derived(pixelRatio.current || 1);
  /** Changes when an item is added, removed, moved, pinned or unpinned. */
  const shape = $derived(items.map((i) => (i.kind === 'app' && i.pinned ? `${i.id}*` : i.id)).join('|'));

  let root: HTMLDivElement;
  let shelf = $state<HTMLDivElement>();
  /** The shelf, whose sheet of liquid glass lies in the picture of the whole window and is put where the shelf is (`laySheet`). */
  let sheet = $state<ReturnType<typeof Shelf>>();
  let label: HTMLDivElement;
  let slotEls: HTMLElement[] = [];
  let magEls: (HTMLElement | null)[] = [];
  const placed = new WeakSet<HTMLElement>();

  /** Slot under the pointer, or -1. */
  let hover = $state(-1);
  let pressed = $state(-1);
  /** The pointer is over the dock. */
  let engaged = $state(false);
  /** Nothing is moving, so CSS may animate changes to the layout (an app arriving or leaving). */
  let settled = $state(true);
  /** A menu or the newest files are open at an icon: hold the picture still until they close. */
  let menuOpen = $state(false);
  /** Whose they are: the id of the item, or nothing for the menu of the shelf itself. And how many have been opened, to know the last. */
  let openOf: string | null = null;
  let opened = 0;
  /** An icon is held and being moved: see "Dragging" below. */
  let held = $state(false);
  /** The app or the folder being dragged, or settling into its place after the drop. Empty when none is. */
  let dragId = $state('');
  /** Letting go now would take what is held out of the dock. */
  let removing = $state(false);
  /** What takes that which is being dragged over the dock from another program. See "Files from other programs". */
  let taking = $state.raw(NOTHING_TAKES);
  /** The dock has slid off the screen. The core decides when: see `dock_hide.rs` and `dock_follow.rs`. A held icon keeps it in view. */
  const away = $derived((s.dockHidden && !held) || turning);

  // What the hidden status line says: where an app went after Move Left or Move Right, and which app could not be started.
  let status = $state('');
  const say = createAnnouncer((text) => (status = text));
  let spoken: ReturnType<typeof setTimeout> | undefined;
  /** Says it once. An empty line comes first, so that the same sentence said twice (two apps that failed to start) is two announcements. */
  function speak(text: string) {
    clearTimeout(spoken);
    say.now('');
    spoken = setTimeout(() => say.now(text), 60);
  }

  /** The app that was asked to move one place, and where it was; the sentence is said when the dock shows it somewhere else. */
  let moving: { id: string; was: number; timer: ReturnType<typeof setTimeout> } | null = null;
  function stopWaiting() {
    if (moving) clearTimeout(moving.timer);
    moving = null;
  }
  function expectMove(id: string) {
    stopWaiting();
    // A move the core refuses, or one that changes nothing, never shows: the wait ends without a word.
    moving = { id, was: pinPosition(s.dock, id), timer: setTimeout(stopWaiting, 3000) };
  }
  // The core answers after it has written the pins, and the dock changes a moment later, so the sentence waits for the change. The place is
  // counted in the core's list, which is the one the order of the pins is in: the shown list may have the App Grid or Files away or at the end.
  $effect(() => {
    void s.dock;
    untrack(() => {
      if (!moving || pinPosition(s.dock, moving.id) === moving.was) return;
      const text = movedText(s.dock, moving.id);
      stopWaiting();
      if (text) speak(text);
    });
  });

  /**
   * What the dock says above an icon for a few seconds: that its app could not be opened. Above the middle of the dock
   * when the app has no icon here (it was started from Search or the App Grid).
   */
  let notice = $state<Notice | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  const NOTICE_MS = 5000;

  /** The icon that shakes because its app could not be started. */
  let shaking = $state('');
  let shakeTimer: ReturnType<typeof setTimeout> | undefined;
  function failedToStart(payload: unknown) {
    const names = new Map(items.flatMap((i) => (i.kind === 'separator' ? [] : [[i.id, i.name] as const])));
    const failure = startFailure(payload, names);
    if (!failure) return;
    const text = startFailedText(failure);
    speak(text);
    clearTimeout(noticeTimer);
    notice = { id: failure.id, text };
    noticeTimer = setTimeout(() => (notice = null), NOTICE_MS);
    // Shaking is a movement, so it is left out when the person asked for none.
    if (keepStill()) return;
    clearTimeout(shakeTimer);
    shaking = failure.id;
    shakeTimer = setTimeout(() => (shaking = ''), 600);
  }

  /** The notice, while it is on show. */
  const telling = $derived.by(() => {
    const hovered = engaged ? (items[hover]?.id ?? null) : null;
    return noticeShows(notice, { dragging: dragId !== '', menuOpen, hovered }) ? notice : null;
  });

  const labelText = $derived.by(() => {
    // Only while the icon is held: after it is let go, its dimming stays until the core answers, but the question is over.
    if (removing && held) return t('dock.dragRemove');
    if (telling) return telling.text;
    // Folders that would stay go between two icons and not to one of them.
    if (!engaged || menuOpen || taking.place) return '';
    const item = items[hover];
    // The windows of the app are where its name would be.
    if (!item || item.kind === 'separator' || item.id === previewed) return '';
    return item.name;
  });

  // Magnification fades in and out through this spring; 0 is at rest, 1 is full.
  const amount = new Spring(0, 0.2, 1);
  /** Between an icon and its label, and between the label and the end of the window. */
  const LABEL_GAP = 12;
  const LABEL_EDGE = 6;
  /** How large the label is. Measured when its words change and not in every frame, which would make the page lay itself out each time. */
  let labelWidth = 0;
  let labelHeight = 0;
  /** Pointer position along the dock, measured from its centre. Kept after the pointer leaves so the dock shrinks around the same point. */
  let pointer = 0;
  /** Where in the window the pointer was last heard of, or null when it has left the dock. */
  let lastAt: { x: number; y: number } | null = null;
  let layout: DockLayout = { slots: [], shelfStart: 0, shelfLength: 0 };
  /** The items that this layout is of. */
  let laidOut: readonly DockItem[] = [];
  /**
   * When something comes into the dock or leaves it under the pointer, the others go to their new places from where they were: this spring goes
   * from 1 to 0, and `offset` is how far they were from there. (While nothing moves, CSS does that.)
   */
  const glide = new Spring(0, 0.3, 1);
  let offset: Offset | null = null;
  let raf = 0;
  let last = 0;

  // The windows of an app ------------------------------------------------------------------------
  //
  // Shown at its icon while the pointer rests on it, by the core and in a window of their own (`Previews.svelte`). This page only
  // says when, and where the icon is; the core sees where the pointer goes from there, and puts them away again.

  /** The app whose windows are on show. Empty when none are. */
  let previewed = $state('');
  const pointerRest = new Rest((id) => {
    const slot = layoutDock(separators, geo, null, 0).slots[items.findIndex((i) => i.id === id)];
    if (slot) void bridge().invoke('show_previews', { id, icon: placeOfIcon(slot, geo, win) });
  });

  /** The app under the pointer, if it has windows and the pointer is there for nothing else. */
  const restingOn = $derived.by(() => {
    if (!cfg.previews || !engaged || menuOpen || away || files || dragId !== '' || pressed >= 0) return '';
    const item = items[hover];
    return item?.kind === 'app' && item.windows.length > 0 ? item.id : '';
  });
  $effect(() => pointerRest.pointer(restingOn));

  // Geometry -----------------------------------------------------------------------------------

  /** The shelf at rest, extended to the edge of the screen so the edge itself is a target. */
  function restRect(): Rect {
    const length = restLength(separators, geo) + geo.pad * 2;
    return rectOf(win, { start: -length / 2, length, bottom: 0, depth: shelfTop });
  }

  /** The area that keeps the dock magnified once the pointer is in: the grown shelf and the tallest icon. */
  function activeRect(): Rect {
    const length = restLength(separators, geo) + (geo.pad + maxGrowth(geo) + 8) * 2;
    return rectOf(win, { start: -length / 2, length, bottom: 0, depth: Math.max(shelfTop, base + geo.tile * geo.maxScale + 4) });
  }

  const within = (r: Rect, x: number, y: number) => x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;

  /** Slot whose icon is under the point, or -1. Below the icons the whole column counts, down to the screen edge. */
  function slotUnder(x: number, y: number): number {
    const { along, up } = spotAt(win, x, y);
    const i = slotAt(layout, along, geo.gap);
    const slot = layout.slots[i];
    if (!slot || separators[i]) return -1;
    return up <= base + geo.tile * slot.scale ? i : -1;
  }

  // Tell the core which part of the window takes the mouse. The rest lets clicks through to
  // whatever is behind the dock.
  let sent = '';
  function report() {
    if (width === 0) return;
    // Off the screen, the dock takes no clicks at all. While an icon is held, the whole window
    // takes the pointer, so the core keeps the window solid and the dock in view wherever the
    // icon is taken; the usual regions return when it is let go. The core reads this one region,
    // the window's whole area, as "an icon is held" (see `pointer.rs`): the dock then does not
    // start to hide itself however far the pointer strays. No other region ever covers the window.
    const region: Rect | null = held ? { x: 0, y: 0, width, height } : away ? null : engaged ? activeRect() : restRect();
    const key = region ? `${region.x},${region.y},${region.width},${region.height}` : 'away';
    if (key === sent) return;
    sent = key;
    void bridge().invoke('set_hit_regions', { regions: region ? [region] : [] });
  }

  // Drawing ------------------------------------------------------------------------------------

  function schedule() {
    if (!raf) raf = requestAnimationFrame(frame);
  }

  function frame(now: number) {
    raf = 0;
    const dt = last ? (now - last) / 1000 : 1 / 60;
    last = now;
    const moving = [amount, glide, ...rooms.values()].map((spring) => spring.step(dt)).includes(true);
    for (const [id, room] of rooms) if (room.value === 0 && room.target === 0) rooms.delete(id);
    draw();
    // Another icon may have grown under something that is held still.
    tellAim(false);
    if (moving) {
      schedule();
    } else {
      last = 0;
      if (amount.value === 0 && !engaged) settled = true;
    }
  }

  /** Writes the current layout straight to the elements. Runs every frame while the dock moves. */
  function draw() {
    if (!shelf) return;
    if (drag) {
      drawDrag(drag);
      return;
    }
    const g = geo;
    const was = layout;
    const from = laidOut === items ? [] : items.map((item) => laidOut.findIndex((old) => old.id === item.id));
    const changed = laidOut !== items && (laidOut.length !== items.length || from.some((old, i) => old !== i));
    laidOut = items;
    // The folder that room was made for has come into it.
    if (changed && !files) rooms.clear();
    layout = layoutDock(separators, g, amount.value === 0 ? null : pointer, amount.value);
    for (const [id, room] of rooms) layout = parted(layout, items.findIndex((item) => item.id === id), room.value * ROOM * g.tile);
    if (changed && !settled && !keepStill()) {
      offset = offsetBetween(was, layout, from);
      glide.snap(1);
      glide.target = 0;
      schedule();
    }
    if (offset && glide.value !== 0) layout = onTheWay(layout, offset, glide.value);
    const resting = amount.value === 0 && rooms.size === 0 && glide.value === 0;
    const middle = lengthOf(win) / 2;
    const dpr = window.devicePixelRatio || 1;
    // At rest everything sits on whole device pixels so icons stay sharp; in motion, exact
    // positions matter more than sharpness.
    const snap = (v: number) => (resting ? Math.round(v * dpr) / dpr : v);

    for (let i = 0; i < slotEls.length; i++) {
      const slot = layout.slots[i];
      const el = slotEls[i];
      if (!slot || !el) continue;
      const rest = separators[i] ? g.separator : g.tile;
      el.style.transform = shift(edge, snap(middle + slot.start + (slot.length - rest) / 2), 0);
      const mag = magEls[i];
      if (mag) mag.style.transform = slot.scale === 1 ? '' : `scale(${slot.scale.toFixed(4)})`;
    }
    drawShelf(layout, snap);

    const h = engaged && !menuOpen ? slotAt(layout, pointer, g.gap) : hover;
    if (h !== hover && !menuOpen) hover = h;
    const under = telling ? layout.slots[items.findIndex((i) => i.id === telling.id)] : layout.slots[hover];
    if (under || telling) {
      const centre = under ? middle + under.start + under.length / 2 : middle;
      const [length] = labelSize();
      drawLabel(labelMiddle(centre, length, middle * 2, LABEL_EDGE) - length / 2, base + g.tile * (under?.scale ?? 1) + LABEL_GAP, snap);
    }
  }

  /** The shelf that goes with these slots. */
  function drawShelf({ shelfStart, shelfLength }: DockLayout, snap: (v: number) => number) {
    const middle = lengthOf(win) / 2;
    const from = snap(middle + shelfStart);
    const length = snap(middle + shelfStart + shelfLength) - from;
    shelf?.style.setProperty(upright ? 'top' : 'left', `${from}px`);
    shelf?.style.setProperty(upright ? 'height' : 'width', `${length}px`);
    laySheet(from, length);
  }

  /** The dock is sliding in or out: a CSS transition moves the box of its window (`.dock`), which the numbers of the frame loop do not know of. */
  let sliding = false;
  let slidingTimer: ReturnType<typeof setTimeout> | undefined;
  const SLIDE_MS = 400;

  /**
   * Puts the glass of the shelf where the shelf is. Written by hand from the numbers just written, with no layout, while the icons move (nothing else moves
   * the shelf then); while the dock is settled a CSS transition can be moving the shelf (`.settled`, in `Shelf.svelte`), and while it slides one is moving the
   * window, and the end of a transition is not where it is, so the box is read.
   */
  function laySheet(from: number, length: number) {
    if (!sheet) return;
    if (settled || sliding) return sheet.measure();
    const box = shelfBox(win, from, length, geo.edge, geo.shelfHeight);
    sheet.size(box.width, box.height);
    sheet.place(box.x, box.y);
  }

  /** How long the label is along the dock, and how far it reaches up. */
  const labelSize = (): [number, number] => (upright ? [labelHeight, labelWidth] : [labelWidth, labelHeight]);

  /** Puts the label where it begins `from` the start of the window along the dock, and so far up. */
  function drawLabel(from: number, bottom: number, snap: (v: number) => number) {
    const [length, depth] = labelSize();
    const { x, y } = rectOf(win, { start: from - lengthOf(win) / 2, length, bottom, depth });
    label.style.transform = `translate3d(${snap(x)}px,${snap(y)}px,0)`;
  }

  // Pointer ------------------------------------------------------------------------------------

  /**
   * Magnification fades in and out through the spring. With animation switched off it jumps instead:
   * the icons still follow the pointer one to one, which is the feature, and only the time-based
   * ramp when the pointer comes and goes is dropped. (The CSS rule for reduced motion cannot reach a spring.)
   */
  function fade(to: 0 | 1) {
    if (keepStill()) amount.snap(to);
    else amount.target = to;
  }

  function engage() {
    engaged = true;
    settled = false;
    fade(1);
    report();
  }

  function disengage() {
    if (!engaged) return;
    engaged = false;
    hover = -1;
    pressed = -1;
    fade(0);
    schedule();
    report();
  }

  function onPointerMove(e: PointerEvent) {
    if (drag) {
      if (!drag.landing) dragMove(drag, e);
      return;
    }
    if (press && e.pointerId === press.pointerId) {
      if ((e.buttons & 1) === 0) press = null;
      else if (Math.hypot(e.clientX - press.x, e.clientY - press.y) > press.threshold) {
        startDrag(press, e);
        return;
      }
    }
    follow(e.clientX, e.clientY);
  }

  /** The pointer is here, with nothing held: the icons grow around it, or go back to rest when it is not on the dock. */
  function follow(x: number, y: number) {
    lastAt = { x, y };
    if (menuOpen || away) return;
    const inside = within(engaged ? activeRect() : restRect(), x, y);
    if (!inside) {
      disengage();
      return;
    }
    const spot = spotAt(win, x, y);
    pointer = spot.along;
    pointerRest.moved(spot.up);
    if (!engaged) engage();
    schedule();
  }

  function pointerLeft() {
    lastAt = null;
    if (!menuOpen && !drag) disengage();
  }

  function onPointerDown(e: PointerEvent) {
    // Another finger or pen put down while an icon is held is not ours to act on: it must not drop the icon.
    if (drag && !drag.landing && e.pointerId !== drag.pointerId) return;
    swallowClick = false;
    swallowMenu = false;
    middleOn = e.button === 1 && !drag ? (items[slotUnder(e.clientX, e.clientY)]?.id ?? null) : null;
    if (e.button !== 0) return;
    // A drop that is still settling gives way to a new press.
    if (drag) endDrag();
    pressed = slotUnder(e.clientX, e.clientY);
    // What the press was on, even if it cannot be dragged: a click belongs to the icon that was pressed (see `onClick`).
    pressedId = items[pressed]?.id ?? null;
    press = null;
    const slot = layout.slots[pressed];
    if (menuOpen || away || !slot || !canDrag(items, pressed)) return;
    // Where in the icon it was taken, so it stays under the pointer when the icons settle to their resting size.
    const icon = rectOf(win, { start: slot.start, length: slot.length, bottom: base, depth: geo.tile * slot.scale });
    const part = (at: number, from: number, size: number) => Math.max(0, Math.min(1, (at - from) / size)) * geo.tile;
    const grabX = part(e.clientX, icon.x, icon.width);
    const grabY = part(e.clientY, icon.y, icon.height);
    press = { pointerId: e.pointerId, id: items[pressed]!.id, threshold: dragThreshold(e.pointerType), x: e.clientX, y: e.clientY, grabX, grabY };
  }

  function onPointerUp(e: PointerEvent) {
    pressed = -1;
    if (press && e.pointerId === press.pointerId) press = null;
    // The click that follows the release of a drag must not open the app. It is swallowed in `onClick`, which
    // is whenever the engine sends it (a touch tap sends it later than a mouse does); a flag left over by a
    // release that never came is cleared by the next press, and an assistive click has no press before it.
    const d = drag;
    if (!d || d.landing || e.pointerId !== d.pointerId) return;
    d.x = e.clientX;
    d.y = e.clientY;
    replan(d);
    land(d, d.plan);
  }

  /** The system took the pointer away (a touch turned into a scroll, a pen went out of range). */
  function onPointerCancel(e: PointerEvent) {
    pressed = -1;
    pressedId = null;
    if (press && e.pointerId === press.pointerId) press = null;
    swallowClick = false;
    if (drag && !drag.landing && e.pointerId === drag.pointerId) cancelDrag();
  }

  function onLostCapture(e: PointerEvent) {
    // The event bubbles. A touch pointer is captured by the icon it went down on and is handed to the root by
    // `startDrag`, which makes the icon lose it: that is not the root losing the pointer.
    if (e.target !== e.currentTarget) return;
    if (drag && !drag.landing && e.pointerId === drag.pointerId) cancelDrag();
  }

  // Dragging -----------------------------------------------------------------------------------
  //
  // Press an icon that can move and travel a few pixels: it lifts and follows the pointer, and the
  // others part around the place it would land (`planDrop`). Let go to drop it there. Carried far
  // enough above the shelf, a pinned app or a folder is taken out of the dock instead. Escape, pressing another
  // mouse button, a cancelled pointer or a pointer that is lost puts everything back. The core is asked only when the
  // pointer is let go; until its answer arrives as new state the page shows where the icon is
  // going, so there is no flash of the old order.

  /** How much larger a held icon is. */
  const LIFT = 1.12;

  interface Press {
    pointerId: number;
    /** The icon that was pressed, by id: the list can change before the pointer has moved far enough. */
    id: string;
    /** How far it must move to become a drag: a finger moves more than a mouse during a tap. */
    threshold: number;
    x: number;
    y: number;
    /** Where in the icon it was taken, in pixels at resting size. */
    grabX: number;
    grabY: number;
  }

  interface Drag {
    pointerId: number;
    /** Held by id: the list can change while the icon is in the air. */
    id: string;
    from: number;
    grabX: number;
    grabY: number;
    /** The pointer, in the window. */
    x: number;
    y: number;
    plan: DropPlan | null;
    /** Far enough above the shelf to mean "remove it". */
    out: boolean;
    /** The pointer is up: the icon is gliding to its place, and the core has been asked. */
    landing: boolean;
    /** An app taken out that is not running disappears where it is dropped. */
    vanish: boolean;
    timer: ReturnType<typeof setTimeout> | undefined;
  }

  let press: Press | null = null;
  let drag: Drag | null = null;
  /** The id of what the last primary press was on, whether it can be dragged or not; null for the shelf. */
  let pressedId: string | null = null;
  /** A drag is on, so the click that ends it is not a click. */
  let swallowClick = false;
  /** The right button was used to put an icon back; its menu must not open. */
  let swallowMenu = false;

  function startDrag(start: Press, e: PointerEvent) {
    press = null;
    // The list may have changed since the press (an app before this one quit): lift what was pressed, not what now has its index.
    const index = items.findIndex((i) => i.id === start.id);
    const item = items[index];
    if (!item || !canDrag(items, index)) return;
    try {
      // From now on every event of this pointer comes here, wherever it goes.
      root.setPointerCapture(e.pointerId);
    } catch {
      // A pointer that is not really held cannot be captured, as in a scripted test; its events still arrive.
    }
    swallowClick = true;
    // Magnification would fight the drag: the icons go back to their resting size, and a change of layout animates.
    amount.snap(0);
    engaged = false;
    hover = -1;
    pressed = -1;
    settled = true;
    const d: Drag = {
      pointerId: e.pointerId,
      id: item.id,
      from: index,
      grabX: start.grabX,
      grabY: start.grabY,
      x: e.clientX,
      y: e.clientY,
      plan: null,
      out: false,
      landing: false,
      vanish: false,
      timer: undefined,
    };
    drag = d;
    // The icon follows the pointer at once; it must not glide behind it.
    const el = slotEls[d.from];
    if (el) el.style.transition = 'none';
    dragId = item.id;
    held = true;
    replan(d);
    report();
    draw();
  }

  /** Works out where the icon would land if it were let go now. */
  function replan(d: Drag) {
    d.from = items.findIndex((i) => i.id === d.id);
    const { along, up } = spotAt(win, d.x, d.y);
    d.out = isOut(up, shelfTop, removeDistance(geo.tile, depthOf(win) - shelfTop), d.out);
    const slots = layoutDock(separators, geo, null, 0).slots;
    d.plan = d.from < 0 ? null : planDrop(items, slots, geo.gap, d.from, along, d.out);
    const take = d.plan?.action === 'remove';
    if (take !== removing) removing = take;
  }

  function dragMove(d: Drag, e: PointerEvent) {
    if (e.pointerId !== d.pointerId) return;
    // The button came up without our hearing, or another went down: the person has let go or changed their mind.
    // The second button is also the way to change one's mind when the dock has no keyboard for Escape.
    if ((e.buttons & 1) === 0 || (e.buttons & ~1) !== 0) {
      // A right button would open its menu when it comes up, which is not what it was for.
      swallowMenu = (e.buttons & 2) !== 0;
      cancelDrag();
      return;
    }
    d.x = e.clientX;
    d.y = e.clientY;
    replan(d);
    schedule();
  }

  /** The pointer is up. Asks the core to make the change, if there is one, and lets the icon glide to its place. */
  function land(d: Drag, plan: DropPlan | null) {
    d.landing = true;
    held = false;
    // What is taken out keeps its dimming until the core answers, where it goes or whether it goes.
    removing = plan?.action === 'remove';
    const el = slotEls[d.from];
    if (el) el.style.transition = '';
    const changes = plan !== null && plan.changes;
    if (plan && changes) {
      const item = items[d.from];
      d.vanish = plan.action === 'remove' && !(item?.kind === 'app' && item.running);
      if (d.vanish && el) {
        el.style.transition = 'opacity 0.14s linear';
        el.style.opacity = '0';
      }
      const folder = item?.kind === 'folder';
      const [command, args] =
        plan.action === 'move'
          ? [folder ? 'move_dock_folder' : 'move_dock_app', { id: d.id, before: plan.before }]
          : folder
            ? ['remove_dock_folder', { id: d.id }]
            : ['pin_app', { id: d.id, pinned: false }];
      const request = bridge().invoke(command, args);
      request.catch((error) => {
        console.warn('dock: the change was not made', error);
        if (drag === d) endDrag();
      });
    }
    // The core's answer arrives as new items, which ends this. If it never does, do not wait for ever.
    d.timer = setTimeout(endDrag, changes ? 1200 : 320);
    report();
    draw();
  }

  /** Puts everything back where it was. */
  function cancelDrag() {
    const d = drag;
    if (!d || d.landing) return;
    d.plan = { action: 'stay', before: null, order: items.map((_, i) => i), changes: false };
    land(d, null);
  }

  /** The drag is over: the page draws the items as the core has them again. */
  function endDrag() {
    const d = drag;
    if (!d) return;
    clearTimeout(d.timer);
    drag = null;
    dragId = '';
    held = false;
    removing = false;
    for (const el of slotEls) {
      el.style.transition = '';
      el.style.opacity = '';
    }
    draw();
    report();
  }

  /** The items changed while an icon was held or settling. */
  function itemsChanged() {
    const d = drag;
    if (!d) return;
    if (d.landing) {
      // The core has answered: the items show the result.
      endDrag();
    } else if (!items.some((i) => i.id === d.id)) {
      // The app went away while it was held.
      endDrag();
    } else {
      replan(d);
    }
  }

  /** Writes the dock as it looks during a drag: the held icon under the pointer, the others in the order the drop would give. */
  function drawDrag(d: Drag) {
    const g = geo;
    const [long, deep] = [lengthOf(win), depthOf(win)];
    const dpr = window.devicePixelRatio || 1;
    const snap = (v: number) => Math.round(v * dpr) / dpr;
    const order = d.plan?.order ?? items.map((_, i) => i);
    // An app being taken out leaves its place, and the others close up around the gap. That holds after it is
    // let go, too, until the core answers: a running app is listed where the core says (the order in which the
    // apps first appeared, which the page cannot know) and one that is not running disappears, so the gap must
    // not reopen for a moment and the icon must not be sent anywhere that may be wrong.
    const leaving = d.plan?.action === 'remove';
    const placed = leaving ? order.filter((i) => i !== d.from) : order;
    const rest = layoutDock(
      placed.map((i) => separators[i] ?? false),
      g,
      null,
      0,
    );

    let home = 0;
    placed.forEach((index, v) => {
      const slot = rest.slots[v];
      const el = slotEls[index];
      if (!slot || !el) return;
      const at = snap(long / 2 + slot.start);
      if (index === d.from) {
        home = at;
        return;
      }
      el.style.transform = shift(edge, at, 0);
      const mag = magEls[index];
      if (mag) mag.style.transform = '';
    });
    drawShelf(rest, snap);

    const el = slotEls[d.from];
    const mag = magEls[d.from];
    if (!el || !mag) return;
    if (!d.landing) {
      // Under the pointer, but inside the window, so that it can always be seen and the pointer is always over it.
      const held = stretchOf(win, { x: d.x - d.grabX, y: d.y - d.grabY, width: g.tile, height: g.tile });
      const inside = (v: number, least: number, most: number) => Math.max(least, Math.min(v, most));
      const from = inside(long / 2 + held.start, 2, long - g.tile - 2);
      const bottom = inside(held.bottom, g.padBottom, deep - g.tile - 2);
      el.style.transform = shift(edge, from, bottom - base);
      mag.style.transform = `scale(${LIFT})`;
      if (removing) {
        // Beside the icon along the dock: there may be no room above it, and the pointer is on it. On the side with room.
        const [length, depth] = labelSize();
        const room = (g.tile * (LIFT - 1)) / 2 + 10;
        const after = from + g.tile + room;
        const at = after + length > long - LABEL_EDGE ? from - room - length : after;
        const middle = bottom + g.tile / 2 - depth / 2;
        drawLabel(Math.max(LABEL_EDGE, at), inside(middle, LABEL_EDGE, deep - depth - LABEL_EDGE), snap);
      }
    } else if (!d.vanish && !leaving) {
      // It glides home. An app taken out is not sent home: it stays where it was dropped (dimmed) and
      // the core's answer glides it to its real place, or removes it.
      el.style.transform = shift(edge, home, 0);
      mag.style.transform = '';
    }
  }

  // Files from other programs --------------------------------------------------------------------
  //
  // While something is dragged here from another program, the engine reports no pointer: that program holds the mouse. The
  // core hears of it from Windows and says where it is; the icons follow it as they follow the pointer. Every time the core
  // asks, and whenever another icon has come under it, the answer is the item that is there. The core knows what is dragged and
  // decides what the item does with it; it says only which item takes it, and that icon darkens as a pressed one does.
  //
  // Folders can stay in the dock, next to Downloads. For them the answer between two icons there is that place, and when the core
  // takes them there the icons make room.

  /** Where something is dragged, and the number of the core's last question about it; null while nothing is. */
  let files = $state.raw<Exclude<FilesEvent, { phase: 'leave' }> | null>(null);
  /** The answer that was given last. */
  let aimed: string | null = null;

  /** How far two icons move apart to make room, as a part of an icon. */
  const ROOM = 0.5;
  /** The room at each place where there is some, by the id of the item that follows it: 1 when it is all there. */
  const rooms = new Map<string, Spring>();
  let roomTimer: ReturnType<typeof setTimeout> | undefined;

  /** Makes room in front of the item with this id, or nowhere (null), and closes it everywhere else. */
  function makeRoom(id: string | null) {
    clearTimeout(roomTimer);
    if (id !== null && !rooms.has(id)) rooms.set(id, new Spring(0, 0.2, 1));
    for (const [at, room] of rooms) {
      const to = at === id ? 1 : 0;
      if (room.target === to) continue;
      if (keepStill()) room.snap(to);
      else room.target = to;
      schedule();
    }
  }

  /** The place between the folders that is at this point of the window, no higher than the icons beside it. */
  function placeUnder(x: number, y: number): ReturnType<typeof folderPlace> {
    const { along, up } = spotAt(win, x, y);
    const place = folderPlace(items, layout.slots, geo.gap, along);
    const beside = place ? layout.slots.slice(place.next - 1, place.next + 1) : [];
    return up <= base + geo.tile * Math.max(...beside.map((slot) => slot.scale)) ? place : null;
  }

  /** Tells the core what is under it. Unless `asked`, only when that is no longer what it was last told. */
  function tellAim(asked: boolean) {
    if (!files) return;
    const closed = drag || menuOpen || away;
    const place = closed || !files.folders ? null : placeUnder(files.x, files.y);
    // The tile of the date is the page's own and takes nothing that is dropped on it, which the core does not know of.
    const under = items[slotUnder(files.x, files.y)];
    const id = closed || place || under?.kind === 'today' ? null : (under?.id ?? null);
    makeRoom(place && taking.place ? items[place.next]!.id : null);
    const now = place ? `in front of ${place.before}` : id;
    if (!asked && now === aimed) return;
    aimed = now;
    const words = place ? t('dock.keep') : t('dock.openWith', { name: '%1' });
    void bridge().invoke('files_aim', { ask: files.ask, id, place: place && { before: place.before }, words });
  }

  function onTaken(payload: unknown) {
    taking = files ? takenBy(payload) : NOTHING_TAKES;
    tellAim(false);
  }

  function onFiles(payload: unknown) {
    const now = filesEvent(payload);
    if (!now) return;
    if (now.phase === 'leave') {
      files = null;
      taking = NOTHING_TAKES;
      makeRoom(null);
      pointerLeft();
      return;
    }
    files = now;
    if (now.phase === 'over') {
      if (!drag) follow(now.x, now.y);
      tellAim(true);
      return;
    }
    // Let go. What counts is what is under it as the icons stand now, so they are not moved first. The pointer is the dock's
    // again from here on: it is still over it, and the core says when it goes (`dock://pointer-left`).
    tellAim(true);
    files = null;
    taking = NOTHING_TAKES;
    // The room that was made stays until the folder is there, which is soon. If it does not come, it closes.
    roomTimer = setTimeout(() => makeRoom(null), 800);
  }

  /** Whether a click on it shows its newest files. */
  const listsFiles = (item: DockItem) => cfg.newestFiles && (item.kind === 'downloads' || item.kind === 'folder');

  function activate(item: DockItem) {
    if (item.kind === 'separator') return;
    pointerRest.clicked(item.id);
    if (item.kind === 'app') {
      // With several windows the person may want to choose one of them: the view of All Windows with only this app's.
      if (cfg.severalWindows === 'choose' && item.windows.length >= 2) void bridge().invoke('show_windows', { id: item.id });
      // `click` asks for what only the dock does: the app in front steps to its next window, or is minimised.
      else void bridge().invoke('activate_app', { id: item.id, click: true });
    } else if (item.kind === 'today') void showToday(item);
    else if (listsFiles(item)) void showNewest(item);
    else void bridge().invoke('open_item', { id: item.id });
  }

  /** A click on an icon, or on the shelf itself (null). */
  function clicked(item: DockItem | null) {
    const own = menuOpen && item?.id === openOf;
    // What is open closes, as it does at a click anywhere else. This window never takes the keyboard, so the core does not hear of
    // the click. On the icon that it belongs to the click does no more than that.
    if (menuOpen || !item) void bridge().invoke('close_panel');
    if (item && !own) activate(item);
  }

  /** The first of the quick clicks that the engine counts together; null when that was no click on an icon at all. */
  let firstClick: FirstClick | null = null;

  function onClick(e: MouseEvent) {
    pressed = -1;
    const on = pressedId;
    pressedId = null;
    if (e.detail === 0) {
      // From the keyboard or an assistive tool: the event has no position and no press before it, so go by its
      // target. It is never the end of a drag, so a flag left over from one must not swallow it.
      const el = (e.target as Element).closest<HTMLElement>('[data-slot]');
      const item = el && items[slotEls.indexOf(el)];
      if (item) clicked(item);
      return;
    }
    if (swallowClick) {
      swallowClick = false;
      firstClick = null;
      return;
    }
    // A press on one thing released over another is a click on neither. The engine still reports one, on the
    // nearest ancestor of both, and the icon under the pointer must not open because the person tried to drag
    // something that cannot move (Downloads, the Recycle Bin) and let go over another icon.
    const item = clickTarget(items, on, slotUnder(e.clientX, e.clientY));
    if (e.detail <= 1) firstClick = firstClickOf(item, cfg.severalWindows);
    // The second click of a double click does not undo the first: see `countsAsClick`.
    if (!item || countsAsClick(e.detail, item.id, firstClick)) clicked(item);
  }

  /** The icon that the middle button went down on, so that a release over another icon is no click on either. */
  let middleOn: string | null = null;

  function onMouseDown(e: MouseEvent) {
    // The middle button would start a scroll in a page that could scroll; this one cannot, but it must not start anything.
    if (e.button === 1) e.preventDefault();
  }

  /** The middle button on an icon: nothing, a new window, or the close of its windows (`dock.middleClick`). Not while an icon is held. */
  function onAuxClick(e: MouseEvent) {
    const on = middleOn;
    middleOn = null;
    if (e.button !== 1 || cfg.middleClick === 'none' || drag || held || menuOpen) return;
    const item = items[slotUnder(e.clientX, e.clientY)];
    if (!item || item.kind !== 'app' || item.id !== on) return;
    if (cfg.middleClick === 'window') void bridge().invoke('launch_app', { id: item.id });
    // Asks the windows to close and no more, so an app can still ask about what has not been saved; the menu's Quit does the same.
    else if (item.running && !item.elevated) void bridge().invoke('quit_app', { id: item.id, force: false });
  }

  /** Arrow keys walk along the icons when the dock has the keyboard; the menu key opens an icon's menu. */
  function onKeyDown(e: KeyboardEvent) {
    if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) {
      const tile = (e.target as Element).closest<HTMLElement>('button[data-slot]');
      const index = tile ? slotEls.indexOf(tile) : -1;
      if (!tile || index < 0) return;
      e.preventDefault();
      // Shift with the menu key asks for Force Quit as Shift with a right click does. Shift+F10 always has Shift
      // down, so it gives the plain menu.
      void showMenu(index, anchorOf(magEls[index] ?? tile, opensOn(edge), 'center'), e.key === 'ContextMenu' && e.shiftKey);
      return;
    }
    const [back, on] = upright ? ['ArrowUp', 'ArrowDown'] : ['ArrowLeft', 'ArrowRight'];
    if (e.key !== back && e.key !== on && e.key !== 'Home' && e.key !== 'End') return;
    const tiles = slotEls.filter((el) => el.tagName === 'BUTTON');
    if (tiles.length === 0) return;
    const at = tiles.indexOf(document.activeElement as HTMLElement);
    let next = e.key === 'Home' ? 0 : e.key === 'End' ? tiles.length - 1 : at + (e.key === on ? 1 : -1);
    next = (next + tiles.length) % tiles.length;
    tiles[next]!.focus();
    e.preventDefault();
  }

  /**
   * Opens something at the icon of `item` (null for the shelf itself), holds the dock still until that has closed, and answers what
   * was chosen in it. What was open before gives way.
   */
  async function hold(item: DockItem | null, open: () => Promise<string | null>): Promise<string | null> {
    menuOpen = true;
    openOf = item?.id ?? null;
    const turn = ++opened;
    try {
      return await open();
    } finally {
      if (turn === opened) {
        menuOpen = false;
        openOf = null;
        // The pointer has gone to what was open as a rule, and the dock is no longer under it.
        if (lastAt) follow(lastAt.x, lastAt.y);
        else disengage();
      }
    }
  }

  /**
   * Opens the menu of the icon in slot `index` (-1 for the shelf itself) beside `anchor` and carries out the choice.
   * `force` offers Force Quit in place of Quit. Both the pointer and the keys come here. A menu never opens
   * while an icon is held.
   */
  async function showMenu(index: number, anchor: Anchor, force: boolean) {
    if (drag) return;
    const item = items[index] ?? null;
    const choice = await hold(item, () => openMenu(dockMenu(item, s, force), anchor));
    if (!choice) return;
    // The tile of the date is the page's own, and so is what opens at it.
    if (choice === 'today' && item) return showToday(item);
    if (item && (choice === 'move:left' || choice === 'move:right')) expectMove(item.id);
    await runDockChoice(choice, item, s);
  }

  /** The icons as they are once they have stopped growing. What opens at one of them stands still while they go on, and must not be over them then. */
  const grown = () => layoutDock(separators, geo, engaged ? pointer : null, 1).slots;
  /** The place of the icon in slot `index` then, for what opens at it. */
  function besideIcon(index: number): Anchor {
    const { start, length, scale: larger } = grown()[index]!;
    return { rect: rectOf(win, { start, length, bottom: base, depth: geo.tile * larger }), side: opensOn(edge), align: 'center' };
  }

  /** Shows the Today panel at the tile of the date, as a click on the clock of the bar does (it never opens as a tab of the Control Hub from here). */
  async function showToday(item: DockItem) {
    const index = items.findIndex((one) => one.id === item.id);
    if (index < 0 || drag) return;
    await hold(item, () => openPanel({ kind: 'today' }, besideIcon(index)));
  }

  /** Shows the newest files of a folder at its icon. The button in the panel opens the folder. */
  async function showNewest(item: DockItem) {
    const index = items.findIndex((one) => one.id === item.id);
    if (index < 0 || drag) return;
    const choice = await hold(item, () => openNewest(item.id, besideIcon(index)));
    if (choice === OPEN_FOLDER) await runDockChoice('open', item, s);
  }

  function onContextMenu(e: MouseEvent) {
    e.preventDefault();
    if (swallowMenu) {
      swallowMenu = false;
      return;
    }
    if (drag) return;
    if (!within(engaged ? activeRect() : restRect(), e.clientX, e.clientY)) return;
    const index = slotUnder(e.clientX, e.clientY);
    const { along } = spotAt(win, e.clientX, e.clientY);
    // The menu of the shelf itself is above the icons beside the pointer, which may be magnified.
    const top = Math.max(shelfTop, base + geo.tile * Math.max(1, ...grown().map((slot) => slot.scale)));
    const anchor: Anchor =
      index >= 0 ? besideIcon(index) : { rect: rectOf(win, { start: along, length: 0, bottom: top, depth: 0 }), side: opensOn(edge), align: 'center' };
    hover = index;
    void showMenu(index, anchor, e.shiftKey);
  }

  function measure() {
    const before = lengthOf(win);
    width = window.innerWidth;
    height = window.innerHeight;
    // The window has gone to another display, or to another edge. The dock is in the middle of it, and does not glide there.
    if (lengthOf(win) === before) draw();
    else still(shelf ? [...slotEls, shelf] : slotEls, draw);
    report();
  }

  /** Does something to these elements that they do not glide to. A style that says how they move is given back to them. */
  function still(els: HTMLElement[], work: () => void) {
    const moves = els.map((el) => el.style.transition);
    for (const el of els) el.style.transition = 'none';
    work();
    void root.offsetWidth;
    els.forEach((el, i) => (el.style.transition = moves[i]!));
  }

  onMount(() => {
    measure();
    // The core sends this when the pointer leaves the part of the window that takes the mouse;
    // from then on the window is click-through and no more pointer events arrive.
    // A held icon keeps the whole window, so a pointer that has gone above it is still ours.
    const off = bridge().listen('dock://pointer-left', pointerLeft);
    // The core saw the button come up outside the window while an icon was held, where this page may not hear
    // it (a pointer that has gone far above the dock is not always still delivering events). That is the release:
    // work out the drop where the pointer was, as `onPointerUp` does. If the page heard the release itself the
    // icon is already landing and this is ignored.
    const released = bridge().listen<{ x: number; y: number }>('dock://drag-released', (at) => {
      const d = drag;
      if (!d || d.landing || !Number.isFinite(at?.x) || !Number.isFinite(at?.y)) return;
      d.x = at.x;
      d.y = at.y;
      try {
        // The engine never saw the button come up, so it may still hold the pointer for the root.
        root.releasePointerCapture(d.pointerId);
      } catch {
        // Not held, which is the usual case.
      }
      replan(d);
      land(d, d.plan);
    });
    // The core could not start an app (Windows shows nothing then): its icon shakes, and the label and the status line say so.
    const failed = bridge().listen<unknown>('dock://start-failed', failedToStart);
    // Something is dragged here from another program, and what takes it.
    const dragged = bridge().listen<unknown>('dock://files', onFiles);
    const taken = bridge().listen<unknown>('dock://files-takes', onTaken);
    // The windows of an app are on show above its icon, or no longer.
    const shown = bridge().listen<unknown>('dock://previews', (payload) => {
      previewed = shownIn(payload);
      pointerRest.shows(previewed);
    });
    // Needs the dock to have the keyboard, which it does not always have: a held icon can also be put back by pressing another mouse button.
    const escape = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || !drag || drag.landing) return;
      e.preventDefault();
      cancelDrag();
    };
    window.addEventListener('resize', measure);
    window.addEventListener('keydown', escape);
    document.documentElement.addEventListener('pointerleave', pointerLeft);
    return () => {
      void off.then((stop) => stop());
      void released.then((stop) => stop());
      void failed.then((stop) => stop());
      void dragged.then((stop) => stop());
      void taken.then((stop) => stop());
      void shown.then((stop) => stop());
      pointerRest.stop();
      clearTimeout(shakeTimer);
      clearTimeout(noticeTimer);
      clearTimeout(roomTimer);
      clearTimeout(slidingTimer);
      clearTimeout(spoken);
      stopWaiting();
      say.cancel();
      window.removeEventListener('resize', measure);
      window.removeEventListener('keydown', escape);
      document.documentElement.removeEventListener('pointerleave', pointerLeft);
      clearTimeout(drag?.timer);
      cancelAnimationFrame(raf);
    };
  });

  // New words take up other room, and a notice is above another icon than the pointer's: put the label where it belongs, before
  // it is seen anywhere else.
  $effect(() => {
    if (labelText === '') return;
    labelWidth = label.offsetWidth;
    labelHeight = label.offsetHeight;
    untrack(draw);
  });

  // Another edge ---------------------------------------------------------------------------------
  //
  // When another edge is chosen in Settings, the core has the dock slide out of sight (`dockHidden`), moves the window, and says so
  // (`dockEdge`). The dock is then drawn at the new edge, out of sight there too, and slides in when the core has it in view again.
  $effect(() => {
    const now = s.dockEdge;
    untrack(() => {
      if (now === edge) return;
      edge = now;
      turning = true;
    });
  });

  // Collect the slot elements again whenever the items or the sizes change, and put them in place. A new pixel ratio moves
  // them by less than a pixel: at rest they sit on whole device pixels.
  let lastShape = '';
  $effect(() => {
    void shape;
    void geo;
    void ratio;
    untrack(() => {
      slotEls = Array.from(root.querySelectorAll<HTMLElement>('[data-slot]'));
      magEls = slotEls.map((el) => el.querySelector<HTMLElement>('.mag'));
      // Only a change to the list is the core's answer to a drop. A new `geo` comes with any settings patch
      // (the core may publish those and the dock as two events), and must not end the landing on the old order.
      if (shape !== lastShape) {
        lastShape = shape;
        itemsChanged();
      }
      if (turning) {
        // All of it is somewhere else now, the dock itself included.
        shelf?.removeAttribute('style');
        still(shelf ? [root, shelf, ...slotEls] : [root, ...slotEls], draw);
        for (const el of slotEls) placed.add(el);
        turning = false;
        return;
      }
      // A new slot starts where it belongs, not sliding in from the corner.
      const fresh = slotEls.filter((el) => !placed.has(el));
      if (fresh.length > 0) still(fresh, draw);
      else draw();
      for (const el of fresh) placed.add(el);
      report();
    });
  });

  // Sliding away or back: let go of the pointer, and tell the core where clicks land now.
  $effect(() => {
    void away;
    untrack(() => {
      sliding = true;
      clearTimeout(slidingTimer);
      slidingTimer = setTimeout(() => (sliding = false), SLIDE_MS);
      if (away) disengage();
      report();
    });
  });

  /** By the size in the settings: when the icons are made to fit, their pictures are not asked for again at every size. */
  const iconSize = $derived(Math.ceil(dockGeometry(cfg).tile * geo.maxScale * ratio));
  /** What the mark under an icon says of its app, by the choices of the page. */
  const marked = (item: DockItem) => markFor(item, cfg.showRunningDots, cfg.mark);
  /** How far an icon hops, up from the edge. */
  const hop = $derived.by(() => {
    const far = Math.round(geo.tile * 0.42);
    return edge === 'bottom' ? `0, ${-far}px` : `${edge === 'left' ? far : -far}px, 0`;
  });
</script>

<div
  class={['dock', { settled, away, upright, sorting: dragId !== '' }]}
  data-scheme={look.pane.scheme}
  data-material={look.pane.material}
  data-glass={look.pane.step}
  data-edge={edge}
  data-shelf={cfg.shelf}
  bind:this={root}
  role="toolbar"
  tabindex="-1"
  aria-label={t('dock.label')}
  aria-orientation={upright ? 'vertical' : 'horizontal'}
  inert={away}
  style:--drop="{shelfTop + 28}px"
  style:--tile="{geo.tile}px"
  style:--sep="{geo.separator}px"
  style:--base="{base}px"
  style:--pad-bottom="{geo.padBottom}px"
  style:--margin="{geo.edge}px"
  style:--shelf-height="{geo.shelfHeight}px"
  style:--radius="{geo.radius}px"
  style:--hop={hop}
  style:--mark-ring={bareRing(cfg.shelf, look.pane.scheme)}
  style:--label="{LABEL_ZONE_BESIDE - LABEL_GAP - LABEL_EDGE}px"
  style={tintStyle(look.pane)}
  style:--strip={look.image && !look.sheet ? `url("${look.image}")` : 'none'}
  style:--solid={look.colour ?? 'var(--glass-solid)'}
  onpointermove={onPointerMove}
  onpointerdown={onPointerDown}
  onpointerup={onPointerUp}
  onpointercancel={onPointerCancel}
  onlostpointercapture={onLostCapture}
  onclick={onClick}
  onauxclick={onAuxClick}
  onmousedown={onMouseDown}
  onkeydown={onKeyDown}
  oncontextmenu={onContextMenu}
>
  <Shelf kind={cfg.shelf} {edge} {look} radius={geo.radius} frame={{ width, height }} {settled} bind:el={shelf} bind:this={sheet} />

  {#each items as item, i (item.id)}
    {#if item.kind === 'separator'}
      <div class="slot gapline" data-slot aria-hidden="true"><span></span></div>
    {:else}
      <button
        class={[
          'slot',
          'tile',
          {
            // With the icon under the pointer, so that it stops looking taken at once and not with the core's next word.
            pressed: pressed === i || (hover === i && taking.id === item.id),
            dragged: dragId === item.id,
            lifted: held && dragId === item.id,
            leaving: removing && dragId === item.id,
          },
        ]}
        data-slot
        aria-label={dockLabel(item, cfg.showRunningDots && cfg.mark === 'windows')}
        aria-haspopup={listsFiles(item) || item.kind === 'today' ? 'dialog' : undefined}
      >
        <span
          class={[
            'lift',
            {
              launching: item.kind === 'app' && item.launching,
              attention: item.kind === 'app' && item.attention && !item.launching,
              shake: shaking === item.id,
            },
          ]}
        >
          <span class="mag">
            {#if item.kind === 'today'}
              <Today {day} />
            {:else}
              <img src={bridge().iconUrl(item.icon, iconSize)} alt="" draggable="false" in:scale={{ duration: keepStill() ? 0 : 240, start: 0.4 }} />
            {/if}
          </span>
        </span>
        <Mark
          kind={cfg.mark}
          count={marked(item).count}
          on={marked(item).running && !(held && dragId === item.id)}
          colour={cfg.markColor}
          {edge}
          scheme={look.pane.scheme}
        />
      </button>
    {/if}
  {/each}

  <div class={['label', { show: labelText !== '' }]} bind:this={label} aria-hidden="true">{labelText}</div>
</div>
<!-- Always on the page: a live region has to exist before its text changes. Outside the dock, which is inert while it is slid away. -->
<div class="sr-only" role="status">{status}</div>

<style>
  .dock {
    position: absolute;
    inset: 0;
    color: var(--fg);
    outline: none;
    /* The dock slides by moving its box, not with a transform: a transform would carry the
       shelf's pinned picture along with it, and the glass would no longer match the wallpaper. */
    transition: inset 0.3s var(--ease-out);
    /* A finger or pen can drag an icon; there is nothing here to scroll. */
    touch-action: none;
  }
  /* Off the edge of the screen, far enough to take the shelf's shadow with it. */
  .dock.away {
    inset: var(--drop) 0 calc(-1 * var(--drop)) 0;
    visibility: hidden;
    transition:
      inset 0.24s var(--ease-press),
      visibility 0s 0.24s;
  }
  .dock.away[data-edge='left'] {
    inset: 0 var(--drop) 0 calc(-1 * var(--drop));
  }
  .dock.away[data-edge='right'] {
    inset: 0 calc(-1 * var(--drop)) 0 var(--drop);
  }

  /* No shelf: the line between the icons stands on the desktop itself, so it has the quieter colour of text and not the glass's own. Its ring is always
     there (`--mark-ring` is set on the root, from `bareRing`); the marks have a stronger one of their own (`Mark.svelte`). */
  @media not (forced-colors: active) {
    .dock[data-shelf='none'] .gapline span {
      background: var(--fg-dim);
    }
  }

  .slot {
    position: absolute;
    left: 0;
    bottom: var(--base);
    width: var(--tile);
    height: var(--tile);
    display: block;
  }
  .upright .slot {
    top: 0;
    bottom: auto;
    left: var(--base);
  }
  .dock[data-edge='right'] .slot {
    left: auto;
    right: var(--base);
  }

  /* While nothing is moving, a change of layout animates into place. */
  .settled .slot {
    transition: transform 0.3s var(--ease-out);
  }
  .settled .mag {
    transition: transform 0.18s var(--ease-out);
  }
  /* The icons part quickly enough to keep up with the pointer. */
  .sorting.settled .slot {
    transition-duration: 0.2s;
  }
  /* The one being moved stays above the others. */
  .slot.dragged {
    z-index: 5;
  }
  .gapline {
    width: var(--sep);
  }
  .upright .gapline {
    width: var(--tile);
    height: var(--sep);
  }
  .gapline span {
    position: absolute;
    left: 50%;
    top: 12%;
    bottom: 12%;
    width: 1px;
    margin-left: -0.5px;
    background: var(--separator);
    box-shadow:
      0 0 0 1px var(--mark-ring),
      1px 0 0 rgb(0 0 0 / 0.12);
  }
  .upright .gapline span {
    inset: 50% 12% auto;
    width: auto;
    height: 1px;
    margin: -0.5px 0 0;
    box-shadow:
      0 0 0 1px var(--mark-ring),
      0 1px 0 rgb(0 0 0 / 0.12);
  }

  .lift,
  .mag {
    display: block;
    width: 100%;
    height: 100%;
  }
  .mag {
    transform-origin: 50% 100%;
    /* The mark for an app that wants attention is placed against the icon, so it grows and hops with it. */
    position: relative;
  }
  .dock[data-edge='left'] .mag {
    transform-origin: 0 50%;
  }
  .dock[data-edge='right'] .mag {
    transform-origin: 100% 50%;
  }
  /* The picture of an icon: an image, or the tile of the date, which is drawn by the page and takes the same rules. */
  .mag img,
  .mag :global(.today) {
    display: block;
    width: 100%;
    height: 100%;
    filter: drop-shadow(0 1px 1.5px rgb(0 0 0 / 0.22));
    transition:
      filter 0.1s var(--ease-press),
      opacity 0.12s linear;
  }
  /* Lifted off the shelf. */
  .lifted .mag img,
  .lifted .mag :global(.today) {
    filter: drop-shadow(0 8px 12px rgb(0 0 0 / 0.4));
  }
  /* Letting go would remove it. */
  .leaving .mag img,
  .leaving .mag :global(.today) {
    opacity: 0.55;
  }
  .pressed .mag img,
  .pressed .mag :global(.today) {
    filter: drop-shadow(0 1px 1.5px rgb(0 0 0 / 0.22)) brightness(0.68);
  }

  /* An app that is starting hops until its first window arrives. */
  .lift.launching {
    animation: hop 0.72s infinite;
  }
  /* An app that wants attention hops three times to draw the eye. */
  .lift.attention {
    animation: hop 0.72s 3;
  }
  /* The mark is the state, and stays until the app is brought to the front, as the core keeps `attention` true
     until then: a hop that ends after two seconds cannot be the only cue. */
  .lift.attention .mag::after {
    content: '';
    position: absolute;
    top: -2px;
    right: -2px;
    width: max(9px, calc(var(--tile) * 0.2));
    aspect-ratio: 1;
    border-radius: 50%;
    background: var(--danger);
    box-shadow:
      0 0 0 1.5px #fff,
      0 1px 4px rgb(0 0 0 / 0.35);
  }
  /* An app that could not be started shakes from side to side once, which says "no" without a word. The label says it in words. */
  .lift.shake {
    animation: shake 0.45s;
  }
  /* Animation is switched off: the hop is replaced by cues that stand still. An app that is starting is dimmed
     until it has a window, which is when the hop would have ended. */
  @media (prefers-reduced-motion: reduce) {
    .lift.launching,
    .lift.attention,
    .lift.shake {
      animation: none;
    }
    .lift.launching {
      opacity: 0.6;
    }
  }
  /* The same when the person asked WowOS for fewer animations (lib/taste.svelte.ts puts data-still on the root element). */
  :global(html[data-still]) .lift.launching,
  :global(html[data-still]) .lift.attention,
  :global(html[data-still]) .lift.shake {
    animation: none;
  }
  :global(html[data-still]) .lift.launching {
    opacity: 0.6;
  }
  @keyframes shake {
    0%,
    100% {
      transform: translateX(0);
    }
    20% {
      transform: translateX(-7px);
    }
    40% {
      transform: translateX(6px);
    }
    60% {
      transform: translateX(-4px);
    }
    80% {
      transform: translateX(3px);
    }
  }
  @keyframes hop {
    0% {
      transform: translate(0, 0);
      animation-timing-function: cubic-bezier(0.2, 0.65, 0.4, 1);
    }
    50% {
      transform: translate(var(--hop));
      animation-timing-function: cubic-bezier(0.6, 0, 0.8, 0.35);
    }
    100% {
      transform: translate(0, 0);
    }
  }

  .label {
    position: absolute;
    left: 0;
    top: 0;
    padding: 4px 10px 5px;
    border-radius: 8px;
    font-size: 12.5px;
    font-weight: 500;
    max-width: calc(100vw - 12px);
    min-width: 0;
    overflow-x: clip;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--fg);
    /* Windows are behind a name and no picture: a ground of its own, the same at every strength and kind of glass (a panel's is thin on liquid glass). */
    background: var(--label-tint);
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      0 0 0 0.5px var(--glass-rim),
      0 4px 14px rgb(0 0 0 / 0.24);
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.1s linear;
  }
  .label.show {
    opacity: 1;
  }
  /* Beside the icons there is room for a few words, and below them for more. */
  .upright .label {
    max-width: var(--label);
    white-space: normal;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }

  /* A Windows contrast theme replaces colours and drops shadows (the shelf and the marks have their own rules: `Shelf.svelte`, `Mark.svelte`). The
     drag code writes inline transform, opacity and transition only, so nothing here meets it. */
  @media (forced-colors: active) {
    .gapline span {
      background: CanvasText;
      box-shadow: none;
    }
    .label {
      background: Canvas;
      box-shadow: none;
      outline: 1px solid CanvasText;
    }
    /* The mark for an app that wants attention: a disc of the theme's highlight colour with a ring, since its
       white halo is a shadow and is dropped. */
    .lift.attention .mag::after {
      background: Highlight;
      box-shadow: none;
      outline: 2px solid CanvasText;
    }
  }
</style>
