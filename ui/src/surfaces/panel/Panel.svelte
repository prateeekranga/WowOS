<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { bridge } from '../../lib/bridge';
  import { TAB_STOPS, nextInRing } from '../../lib/focus-ring';
  import { LOOKS } from '../../lib/hub';
  import Liquid from '../../lib/glass/Liquid.svelte';
  import { prewarm } from '../../lib/glass/lens';
  import { drawsLiquid, paneOf, paneStyleText } from '../../lib/glass/steps';
  import { besidePanel } from '../../lib/panel';
  import { freeState, holdState, shell } from '../../lib/state.svelte';
  import type { PanelPlacement, PanelShow } from '../../lib/types';
  import Hub from './Hub.svelte';
  import Menu from './Menu.svelte';
  import Newest from './Newest.svelte';
  import Today from './Today.svelte';

  // One window draws every menu and drop-down panel. The core tells it what to show; it draws
  // that, reports its size, and the core then places the window and makes it visible.

  /** Room around the panel for its shadow. The core makes the window this much larger on each side. */
  const PAD = 28;

  let current = $state.raw<PanelShow | null>(null);
  /** The number of the panel that the box was drawn for. It stays when the Control Hub goes on in it under another number (`goesOn`). */
  let drawnFor = $state(0);
  /**
   * What is behind the panel, the newest picture first, and how high and wide the box was that it was made for. The one before it stays
   * under it until it has come. Empty for a panel on a plain sheet.
   */
  let glass = $state.raw<{ url: string; high: number; wide: number }[]>([]);
  let visible = $state(false);
  /** It has been closed, and fades: its window stays for that long (`goodbye.rs`). */
  let leaving = $state(false);
  /** It takes the place of one that was open, and is simply there. Going along the menu bar, an entrance each time would be a flicker. */
  let follows = $state(false);
  let box = $state<HTMLDivElement>();
  /** The Control Hub's contents, which become higher and lower while it is open: it has several pages, and now and then something to say. */
  let content = $state<HTMLDivElement>();
  /** How high and how wide the box of the Control Hub is, CSS pixels. Null until it is on screen, and for the other panels, which stay as they are. */
  let height = $state<number | null>(null);
  let width = $state<number | null>(null);
  /** How long it takes to become higher or lower, and wider or narrower (another look). */
  const GROW_MS = 180;

  /** The pane the panel was opened with, which it keeps until it is closed: what changes meanwhile (the theme, a setting) is for the next one. */
  const pane = $derived(current && paneOf(current));
  /** The glass is drawn by the sheet of liquid glass and not by the box (`Liquid.svelte`). */
  const liquid = $derived(pane !== null && drawsLiquid(pane, glass[0]?.url ?? null));
  /** The sheet, to ask it whether its lens is there before the panel is shown. */
  let sheet = $state<ReturnType<typeof Liquid>>();

  /**
   * Has the core place the window for a box of this size and show it, and takes the picture of what is behind it. False when another panel is asked for
   * by then. The width is the box's own unless the Control Hub is wider or narrower than it is (another look).
   */
  async function place(token: number, high: number, wide = box!.offsetWidth): Promise<boolean> {
    const placed = await bridge().invoke<PanelPlacement>('panel_ready', { token, width: wide, height: high, pad: PAD });
    if (current?.token !== token) return false;
    glass = placed.backdrop ? [{ url: placed.backdrop, high, wide }, ...glass.slice(0, 1)] : [];
    return true;
  }

  async function show(request: PanelShow) {
    // The core says it again when this page only started listening after the first one was sent (see
    // `Panels::loaded`). The panel is already being drawn: a second go would hide it and play the entrance twice.
    if (current?.token === request.token) return;
    freeState();
    if (goesOn(request)) {
      current = request;
      await tick();
      if (current?.token !== request.token) return;
      // The hub has turned its page by now. The core places the window for the new number and gives it the keyboard, whatever the size.
      anew = true;
      void fit();
      box?.querySelector<HTMLElement>('[role="dialog"]')?.focus({ preventScroll: true });
      return;
    }
    follows = visible && !leaving;
    visible = false;
    leaving = false;
    glass = [];
    height = null;
    width = null;
    drawnFor = request.token;
    current = request;
    await tick();
    if (current?.token !== request.token || !box) return;

    // Layout size, which the entrance transform does not affect.
    const high = box.offsetHeight;
    if (!(await place(request.token, high))) return;
    // Liquid glass is shown with its lens, or without it when that takes longer than 100 ms, and then it stays without it: a bend that came in later
    // would be a jump. The pane is the one of the message, whatever the setting is by now.
    if (liquid) await sheet?.ready(100);
    if (current?.token !== request.token) return;
    visible = true;
    // The core has just given this window the keyboard, so put the page's focus on the panel itself: a
    // screen reader then says what it is, and in a menu follows the highlighted row (aria-activedescendant).
    box?.querySelector<HTMLElement>('[role="menu"], [role="dialog"]')?.focus({ preventScroll: true });
    if (request.request.kind === 'hub') {
      height = high;
      width = box!.offsetWidth;
      // It may have changed since it was measured.
      void fit();
    }
  }

  /**
   * The Control Hub is on the screen and is asked for again: with the day as a tab in it, the clock and the symbol of the hub ask for its two tabs,
   * and the one that is pressed while the other's tab shows only turns to its own. The box, its glass and the hub in it stay as they are. A hub that
   * would open another way, on another display or with other glass is drawn anew, and so is one that is on its way out, and everything else.
   */
  function goesOn(next: PanelShow): boolean {
    const now = current;
    if (!now || !visible || leaving || now.request.kind !== 'hub' || next.request.kind !== 'hub' || shell.s?.settings.hub.today !== 'tab') return false;
    return (['side', 'align', 'room', 'clear', 'scheme', 'material', 'step'] as const).every((one) => now[one] === next[one]);
  }

  let fitting = false;
  /** The core has to place the window once more although the size is the same: the panel in it has another number. */
  let anew = false;
  /**
   * The contents have another height or width now (a page that is higher, another look of the Control Hub that is wider). Whatever is outside the
   * window is cut off, so the window is made larger before the box grows, and smaller only when the box has shrunk. One change after the other: what
   * comes in between is seen at the end of each.
   */
  async function fit() {
    if (fitting) return;
    fitting = true;
    try {
      while (current && content && height !== null && width !== null && (anew || content.offsetHeight !== height || content.offsetWidth !== width)) {
        const { token } = current;
        anew = false;
        const [wanted, wide] = [content.offsetHeight, content.offsetWidth];
        if (wanted < height || wide < width) {
          height = Math.min(height, wanted);
          width = Math.min(width, wide);
          await new Promise((done) => setTimeout(done, GROW_MS));
          if (current?.token !== token) continue;
        }
        if (await place(token, wanted, wide)) [height, width] = [wanted, wide];
      }
    } catch (error) {
      console.warn('panel: the window was not made to fit', error);
    } finally {
      fitting = false;
    }
  }

  $effect(() => {
    if (!content) return;
    const watch = new ResizeObserver(() => void fit());
    watch.observe(content);
    return () => watch.disconnect();
  });

  function close(value: string | null) {
    if (!current) return;
    void bridge().invoke('panel_close', { token: current.token, value });
  }

  /**
   * Menus handle their own keys (Tab closes one). The other panels close on Escape, and Tab goes round
   * their own controls: the panel is a window of its own, so there is nowhere else for it to go.
   */
  function onKey(e: KeyboardEvent) {
    if (!current || current.request.kind === 'menu') return;
    if (e.key === 'Escape') close(null);
    else if (e.key === 'Tab') {
      e.preventDefault();
      // Asked now and not once: the Control Hub's controls come and go with the system's state.
      const stops = [...(box?.querySelectorAll<HTMLElement>(TAB_STOPS) ?? [])];
      stops[nextInRing(stops.indexOf(document.activeElement as HTMLElement), stops.length, e.shiftKey)]?.focus();
    }
  }

  /**
   * A press beside the panel, in the room for its shadow, puts the panel away, as one outside the window does by taking the keyboard from it. What is
   * seen there is an icon of the dock or a page of Settings, and to press it and have nothing happen would be a panel that does not go away.
   */
  function onPress(e: PointerEvent) {
    if (besidePanel(e, box)) close(null);
  }

  onMount(() => {
    // While liquid glass is chosen, the lenses that this page draws with are made ahead in idle moments, so that the first panel does not make them: the
    // panel and the menu, and the Control Hub's own corners.
    const look = LOOKS[shell.s?.settings.hub.look ?? 'tiles'];
    if (shell.s?.settings.appearance.material === 'liquid') {
      prewarm([
        ['panel', 22],
        ['menu', 12],
        ['panel', look.radius],
      ]);
    }
    const b = bridge();
    const stops = [
      b.listen<PanelShow>('panel://show', (request) => void show(request)),
      b.listen<number>('panel://leave', (token) => {
        if (current?.token !== token) return;
        // One that had not appeared yet has nothing to fade.
        if (!visible) return void (current = null);
        leaving = true;
        holdState();
      }),
      b.listen('panel://hide', () => {
        current = null;
        visible = false;
        leaving = false;
        freeState();
      }),
    ];
    // A panel asked for before this page was listening was held back by the core, which sends it
    // once we say we are. Only now are both listeners in place (the state came with the page).
    void Promise.all(stops)
      .then(() => b.invoke('surface_loaded'))
      .catch((error: unknown) => console.error(error));
    return () => stops.forEach((stop) => void stop.then((off) => off()));
  });
</script>

<!-- While it fades no key counts, whatever stands in it and listens for some of its own. -->
<svelte:window onpointerdown={onPress} onkeydowncapture={(e) => leaving && e.stopImmediatePropagation()} onkeydown={onKey} />

{#if current && pane}
  {#key drawnFor}
    <!-- The pane is the one of the message, and goes on the box with its tints: what stands inside (the Control Hub) reads from there whether the glass is liquid. -->
    <div
      class={['box', { visible, follows, leaving, plain: glass.length === 0, roomy: current.request.kind !== 'menu', held: height !== null, liquid }]}
      data-scheme={pane.scheme}
      data-material={pane.material}
      data-glass={pane.step}
      data-side={current.side}
      data-align={current.align}
      style={paneStyleText(pane)}
      style:--pad="{PAD}px"
      style:--grow="{GROW_MS}ms"
      style:--backdrop={!liquid && glass[0] ? `url("${glass[0].url}")` : !liquid ? 'none' : undefined}
      style:--backdrop-high={height !== null && glass[0] ? `${glass[0].high}px` : '100%'}
      style:--backdrop-wide={width !== null && glass[0] ? `${glass[0].wide}px` : '100%'}
      style:--before={!liquid && glass[1] ? `url("${glass[1].url}")` : !liquid ? 'none' : undefined}
      style:--before-high={glass[1] ? `${glass[1].high}px` : '100%'}
      style:--before-wide={glass[1] ? `${glass[1].wide}px` : '100%'}
      style:height={height === null ? undefined : `${height}px`}
      style:width={width === null ? undefined : `${width}px`}
      inert={leaving}
      bind:this={box}
    >
      <!-- The sheet draws the glass of a liquid panel; the box draws the lift itself, outside what it clips. Where there is none, the box draws all (below). -->
      <Liquid
        {pane}
        surface="panel"
        edge={current.request.kind === 'menu' ? 'menu' : undefined}
        image={glass[0]?.url ?? null}
        high={height !== null ? (glass[0]?.high ?? null) : null}
        wide={width !== null ? (glass[0]?.wide ?? null) : null}
        before={glass[1]?.url ?? null}
        beforeHigh={glass[1]?.high ?? null}
        beforeWide={glass[1]?.wide ?? null}
        shadow={false}
        bind:this={sheet}
      />
      {#if current.request.kind === 'menu'}
        <Menu menu={current.request.menu} displayRoom={current.room} onpick={close} {liquid} />
      {:else if current.request.kind === 'newest'}
        <Newest request={current.request} clear={current.clear} onpick={close} {liquid} />
      {:else if current.request.kind === 'hub'}
        <div class="content" bind:this={content}><Hub clear={current.clear} token={current.token} page={current.request.page} /></div>
      {:else}
        <Today clear={current.clear} />
      {/if}
    </div>
  {/key}
{/if}

<style>
  .box {
    position: absolute;
    left: var(--pad);
    top: var(--pad);
    width: max-content;
    border-radius: var(--radius-menu);
    color: var(--fg);
    background-image: linear-gradient(var(--panel-tint), var(--panel-tint)), var(--backdrop), var(--before);
    /* The pictures begin at the top, where the hub stays when it grows. */
    background-size:
      auto,
      var(--backdrop-wide) var(--backdrop-high),
      var(--before-wide) var(--before-high);
    background-repeat: no-repeat;
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      var(--shadow-panel);
    opacity: 0;
    transform: scale(0.97);
  }
  .box.plain {
    background: var(--panel-solid);
  }
  .box.roomy {
    border-radius: var(--radius-panel);
  }
  .box.visible {
    opacity: 1;
    transform: none;
    transition:
      opacity 0.08s linear,
      transform 0.16s var(--ease-out),
      height var(--grow) var(--ease-out),
      width var(--grow) var(--ease-out);
  }
  .box.visible.follows {
    transition:
      height var(--grow) var(--ease-out),
      width var(--grow) var(--ease-out);
  }
  /* What is in it can be higher or wider than the box for a moment. */
  .box.held {
    overflow: clip;
  }
  /* As wide as the Control Hub is, whatever the box is for the moment: that is the width it is to have. */
  .content {
    width: max-content;
  }

  /* It grows out of what opened it, which is along the edge it opened from. */
  .box {
    --along: 50%;
    transform-origin: var(--along) 0;
  }
  .box[data-align='start'] {
    --along: 0%;
  }
  .box[data-align='end'] {
    --along: 100%;
  }
  .box[data-side='above'] {
    transform-origin: var(--along) 100%;
  }
  .box[data-side='right'] {
    transform-origin: 0 var(--along);
  }
  .box[data-side='left'] {
    transform-origin: 100% var(--along);
  }

  /* Liquid glass: the sheet draws the picture, the tint and the light on the rim, and the box only the lift, which it draws itself because it clips what
     is in it while it grows. It grows out of what opened it, as the rules above say for its origin, and is simply there when it takes the place of
     another or when fewer animations are asked for (`app.css` makes every time 1 ms then). Frosted glass opens as it always did. */
  @media not (forced-colors: active) {
    .box.liquid {
      isolation: isolate;
      background: none;
      box-shadow: var(--lift);
      transform: scale(var(--grow-from));
    }
    .box.liquid.visible {
      transform: none;
      transition:
        opacity 0.08s linear,
        transform 0.16s var(--grow-ease),
        height var(--grow) var(--ease-out),
        width var(--grow) var(--ease-out);
    }
    .box.liquid.visible.follows {
      transition:
        height var(--grow) var(--ease-out),
        width var(--grow) var(--ease-out);
    }
  }

  /* Closed: it fades where it stands, and its window goes when that is over (`goodbye.rs`). */
  .box.visible.leaving,
  .box.liquid.visible.leaving {
    opacity: 0;
    transform: scale(0.985);
    transition:
      opacity 0.1s linear,
      transform 0.1s var(--ease-press);
  }

  /* A Windows contrast theme draws no pictures and no shadows: the glass becomes one solid sheet with an edge. */
  @media (forced-colors: active) {
    .box,
    .box.plain {
      background-image: none;
      background-color: Canvas;
      box-shadow: none;
      outline: var(--ring);
      outline-offset: -1px;
    }
  }
</style>
