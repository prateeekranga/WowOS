<script lang="ts">
  import { onMount } from 'svelte';
  import { devicePixelRatio as pixelRatio } from 'svelte/reactivity/window';
  import { bridge } from '../../lib/bridge';
  import { dockGeometry } from '../../lib/dock/metrics';
  import { connectOverlay, dismiss } from '../../lib/overlay';
  import { LABEL, LEAST, besideGone, spread, stepTo, type Step } from '../../lib/overview';
  import { pointerMoved } from '../../lib/search/selection';
  import { keepSecondClick } from '../../lib/second-click';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  import type { OverviewShow, OverviewWindow, PreviewPlace, Rect } from '../../lib/types';

  // All Windows: every open window as a live picture, side by side over the blurred desktop, to choose one from. This page lays them
  // out, leaves the place of each picture free and tells the core where it is. Windows draws the pictures there, over whatever the
  // page has (`src-tauri/src/overview.rs`). They glide from where the windows are on the screen to their places, and back when the
  // view is left; what is drawn here around them comes when they have arrived, and is gone before they leave.

  /** Room at the edges of the display, and between the windows and the dock, CSS pixels. The menu bar is under the first of them. */
  const EDGE = 40;
  const ABOVE_DOCK = 18;

  let current = $state.raw<OverviewShow | null>(null);
  let backdrop = $state<string | null>(null);
  let visible = $state(false);
  let leaving = $state(false);
  /** The window that Enter goes to, by its number; 0 for none. */
  let chosen = $state(0);
  /** It was chosen with the keys, so it stays chosen when the pointer is not on it. */
  let keyed = false;
  /** Where the pointer last was, so that one that lies still chooses nothing when a window comes under it. */
  let last: { x: number; y: number } | null = null;
  let width = $state(window.innerWidth);
  let height = $state(window.innerHeight);
  let list = $state<HTMLElement>();
  /** The core has been told where the pictures go. */
  let told: Promise<unknown> = Promise.resolve();

  const s = $derived(shell.s);
  const ratio = $derived(pixelRatio.current || 1);
  const windows = $derived(current?.windows ?? []);
  /** The part of the display that the windows may use. The dock stays in view, in front of this page. */
  const area = $derived.by((): Rect => {
    // The dock's top edge, from the edge of the display, and a little more.
    const geo = s ? dockGeometry(s.settings.dock) : null;
    const dock = (geo ? geo.edge + geo.shelfHeight : 0) + ABOVE_DOCK;
    const at = s?.dockEdge ?? 'bottom';
    const [left, right, bottom] = [at === 'left' ? dock : EDGE, at === 'right' ? dock : EDGE, at === 'bottom' ? dock : EDGE];
    return { x: left, y: EDGE, width: Math.max(1, width - left - right), height: Math.max(1, height - EDGE - bottom) };
  });
  const layout = $derived(spread(windows.map(({ rect, picture }) => (picture ? rect : { ...rect, width: 0, height: 0 })), area, ratio));
  /** The windows from left to right and from the top down, as they are read and stepped through. */
  const cards = $derived(layout.rows.flat().map((i) => ({ window: windows[i]!, place: layout.places[i]! })));
  const label = $derived(current?.app ? t('previews.label', { name: current.app }) : t('overview.title'));
  const picked = $derived(cards.find(({ window }) => window.id === chosen));
  /** The part of the page behind the picture of the desktop, up to a whole device pixel: half of one would be seen as a line. */
  const floor = $derived.by(() => {
    const desktop = current?.desktop;
    if (!desktop) return null;
    const { x, y } = desktop;
    const [left, top, right, bottom] = [x, y, x + desktop.width, y + desktop.height].map((css) => `${Math.round(css * ratio) / ratio}px`);
    return `polygon(${left} ${top}, ${right} ${top}, ${right} ${bottom}, ${left} ${bottom})`;
  });

  const iconUrl = (key: string, size: number) => bridge().iconUrl(key, Math.ceil(size * ratio));
  const titleOf = ({ title, name }: OverviewWindow) => (title.trim() === '' ? name : title);
  /** What a screen reader says: the title, the app where the title does not name it, and whether the window is minimized. */
  function spoken(window: OverviewWindow): string {
    const title = titleOf(window);
    const named = title.includes(window.name) ? title : t('overview.window', { title, app: window.name });
    return window.minimized ? t('previews.minimized', { title: named }) : named;
  }

  // The core puts the view away once the windows are back where they were, the one that was picked in front.
  const pick = (id: number) => void bridge().invoke('overview_pick', { id });
  // The view stays, and closes up.
  const close = (id: number) => void bridge().invoke('close_window', { id });

  /** Shows other windows, or the same ones as they are now. */
  function renew(next: OverviewShow) {
    // A late word to a view that has been put away.
    if (!current) return;
    const before = cards.map(({ window }) => window.id);
    const now = next.windows.map(({ id }) => id);
    chosen = keyed ? besideGone(before, now, chosen) : now.includes(chosen) ? chosen : 0;
    current = next;
  }

  const steps: Record<string, Step> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Home: 'first', End: 'last' };

  function step(how: Step) {
    keyed = true;
    const from = windows.findIndex(({ id }) => id === chosen);
    chosen = windows[stepTo(layout, from, how)]?.id ?? 0;
  }

  function onKey(e: KeyboardEvent) {
    if (!visible || leaving || e.ctrlKey || e.altKey || e.metaKey) return;
    const how = steps[e.key];
    if (how) step(how);
    // From one window to the next, and round again at the end.
    else if (e.key === 'Tab') step(e.shiftKey ? (picked === cards[0] ? 'last' : 'left') : picked && picked === cards.at(-1) ? 'first' : 'right');
    else if (e.key === 'Escape') dismiss();
    else if ((e.key === 'Enter' || e.key === ' ') && !e.repeat) picked && pick(chosen);
    else if (e.key === 'Delete' && !e.repeat) picked && close(chosen);
    else return;
    e.preventDefault();
  }

  function onPoint(e: PointerEvent) {
    const moved = pointerMoved(last, e.screenX, e.screenY);
    last = { x: e.screenX, y: e.screenY };
    if (!moved || leaving) return;
    const on = Number((e.target as Element).closest<HTMLElement>('[data-window]')?.dataset.window ?? 0);
    if (on !== 0 || !keyed) chosen = on;
    if (on !== 0) keyed = false;
  }

  // Said each time that something about it changes: the windows, or the room there is for them.
  $effect(() => {
    if (!current) return;
    const places: PreviewPlace[] = cards.map(({ window, place }) => ({ id: window.id, rect: place }));
    told = bridge()
      .invoke('overview_places', { token: current.token, places })
      .catch((error: unknown) => console.warn('overview_places', error));
  });

  onMount(() => {
    const b = bridge();
    const stops = [
      connectOverlay({
        prepare(info) {
          backdrop = info.backdrop;
          current = info.overview ?? null;
          visible = false;
          leaving = false;
          chosen = 0;
          keyed = false;
          last = null;
        },
        drawn: () => told,
        reveal() {
          visible = true;
          list?.focus();
        },
        hide() {
          visible = false;
          current = null;
        },
      }),
      b.listen<OverviewShow>('overview://windows', renew),
      b.listen('overview://leave', () => (leaving = true)),
    ];
    return () => stops.forEach((stop) => void stop.then((off) => off()));
  });
</script>

<svelte:window bind:innerWidth={width} bind:innerHeight={height} onkeydown={onKey} />

<div
  class={['view', { visible, leaving, plain: backdrop === null }]}
  data-scheme="dark"
  role="presentation"
  style:--backdrop={backdrop ? `url("${backdrop}")` : 'none'}
  style:--label="{LABEL}px"
  onpointermove={onPoint}
  onpointerleave={() => {
    if (!keyed) chosen = 0;
  }}
  onpointerdown={(e) => {
    // Anywhere that is not a window is "elsewhere".
    if (!(e.target as Element).closest('[data-window]')) dismiss();
  }}
  onmousedown={(e) => e.preventDefault()}
>
  <div class="backdrop"></div>
  <!-- The picture of the desktop that is seen at first fades away here. This is under it from the start, so that the real windows are not
       seen through it. -->
  {#if floor}<div class="backdrop floor" style:clip-path={floor}></div>{/if}

  <div class="content" role="dialog" aria-label={label}>
    <!-- It has the keyboard, and says which window is chosen. It is there without any window too, so that the keys work. -->
    <div class="windows" role="listbox" tabindex="0" aria-label={label} aria-activedescendant={picked ? `window-${chosen}` : undefined} bind:this={list}>
      {#each cards as { window, place } (window.id)}
        {const across = $derived(Math.max(LEAST, place.width))}
        <button
          class={['window', { chosen: window.id === chosen, minimized: window.minimized }]}
          role="option"
          id="window-{window.id}"
          data-window={window.id}
          aria-selected={window.id === chosen}
          aria-label={spoken(window)}
          tabindex="-1"
          style:translate="{place.x + (place.width - across) / 2}px {place.y}px"
          style:width="{across}px"
          style:height="{place.height + LABEL}px"
          onclick={(e) => {
            keepSecondClick(e);
            pick(window.id);
          }}
          onauxclick={(e) => {
            // The middle button closes a window here, as it does on a tab of a browser.
            if (e.button === 1) close(window.id);
          }}
        >
          <span class="picture" style:width="{place.width}px" style:height="{place.height}px">
            <!-- Only where Windows draws nothing. -->
            {#if !window.picture}<img src={iconUrl(window.icon, 64)} alt="" />{/if}
          </span>
          <span class="title">
            <img src={iconUrl(window.icon, 16)} alt="" />
            <span class="words" dir="auto">{titleOf(window)}</span>
          </span>
        </button>
      {/each}
    </div>
    {#if picked}
      {const { window, place } = $derived(picked)}
      {const across = $derived(Math.max(LEAST, place.width))}
      <!-- For the pointer. With the keys, Delete does the same. -->
      <button
        class="close"
        data-window={window.id}
        tabindex="-1"
        aria-label={t('previews.close', { title: titleOf(window) })}
        style:translate="{place.x + (place.width + across) / 2 - 24}px {place.y + place.height}px"
        onclick={() => close(window.id)}
      >
        <svg viewBox="0 0 10 10" width="8" height="8" aria-hidden="true"><path d="M1 1l8 8M9 1L1 9" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" fill="none" /></svg>
      </button>
    {/if}
    <!-- Always there, and empty: a screen reader says what comes into it, when the view opens without a window and when the last one is closed. -->
    <p class="none" role="status">{visible && current && cards.length === 0 ? t('overview.none') : ''}</p>
  </div>
</div>

<style>
  /* The same times as in `src-tauri/src/overview.rs`: how long the pictures take to their places, from one place to another, and back.
     The page is gone a little sooner than they are back, since it hears of it a little later. */
  .view {
    --open: 0.32s;
    --move: 0.22s;
    --leave: 0.21s;
    --glide: cubic-bezier(0.32, 0.08, 0.16, 1);
    position: absolute;
    inset: 0;
    color: var(--fg);
  }

  .backdrop {
    position: absolute;
    inset: 0;
    background-image: linear-gradient(var(--grid-overlay-top), var(--grid-overlay-bottom)), var(--backdrop);
    background-size:
      auto,
      100% 100%;
    opacity: 0;
  }
  .plain .backdrop {
    background: rgb(22 24 30);
  }
  .backdrop.floor {
    opacity: 1;
  }
  .visible .backdrop:not(.floor) {
    opacity: 1;
    transition: opacity var(--open) linear;
  }
  .leaving .backdrop:not(.floor) {
    opacity: 0;
    transition: opacity var(--leave) linear;
  }

  .content {
    position: absolute;
    inset: 0;
    opacity: 0;
  }
  .visible .content {
    opacity: 1;
    transition: opacity 0.16s calc(var(--open) * 0.7) linear;
  }
  .leaving .content {
    opacity: 0;
    transition: opacity 0.07s linear;
  }

  .windows {
    position: absolute;
    inset: 0;
    outline: none;
  }
  .window {
    position: absolute;
    left: 0;
    top: 0;
  }
  .visible .window,
  .visible .close {
    transition: translate var(--move) var(--glide);
  }
  /* What is inside is covered by the picture, so all that shows of it is around that. */
  .picture {
    display: grid;
    place-items: center;
    margin: 0 auto;
    border-radius: 9px;
    box-shadow: 0 10px 30px rgb(0 0 0 / 0.34);
  }
  .picture:has(img) {
    background: rgb(255 255 255 / 0.1);
  }
  .picture img {
    width: min(64px, 40%);
  }
  .minimized .picture img {
    opacity: 0.55;
  }
  /* A white ring is 3.2:1 or better against the blurred wallpaper under the overlay. */
  .chosen .picture {
    outline: 3px solid #fff;
    outline-offset: 4px;
  }

  .title {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    height: 24px;
    margin-top: calc(var(--label) - 24px);
    font-size: 12.5px;
    text-shadow:
      0 0 1px rgb(0 0 0 / 0.5),
      0 1px 3px rgb(0 0 0 / 0.45);
  }
  .title img {
    width: 16px;
    height: 16px;
    flex: none;
  }
  .words {
    min-width: 0;
    overflow-x: clip;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .minimized .title {
    color: var(--fg-dim);
  }
  /* The end of a long title goes under the close button, and nothing moves for it. */
  .chosen .title {
    mask-image: linear-gradient(to left, transparent 24px, #000 48px);
  }

  .close {
    position: absolute;
    left: 0;
    top: calc(var(--label) - 23px);
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--well);
  }
  .close:hover {
    color: #fff;
    background: var(--danger);
  }

  .none {
    position: absolute;
    inset: 0;
    margin: 0;
    display: grid;
    place-items: center;
    font-size: 15px;
    color: var(--fg-dim);
    pointer-events: none;
  }

  /* Windows contrast themes: a plain canvas, an edge around every window, and a thick ring around the chosen one. */
  @media (forced-colors: active) {
    .backdrop,
    .plain .backdrop {
      background-image: none;
      background-color: Canvas;
    }
    /* Windows are the colour of the canvas too. */
    .picture {
      box-shadow: none;
      outline: var(--ring);
    }
    .picture:has(img) {
      background: Canvas;
    }
    .chosen .picture {
      outline: 3px solid Highlight;
    }
    .close {
      color: ButtonText;
      background: ButtonFace;
      outline: var(--ring-button);
      outline-offset: -1px;
    }
    .close:hover {
      forced-color-adjust: none;
      color: HighlightText;
      background: Highlight;
    }
  }
</style>
