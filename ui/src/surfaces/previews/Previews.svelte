<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { devicePixelRatio as pixelRatio } from 'svelte/reactivity/window';
  import { bridge } from '../../lib/bridge';
  import Liquid from '../../lib/glass/Liquid.svelte';
  import { prewarm } from '../../lib/glass/lens';
  import { piece } from '../../lib/glass/piece';
  import { drawsLiquid, paneOf, paneStyleText } from '../../lib/glass/steps';
  import { CARD_PAD, MORE, PANEL_PAD, TITLE, layoutPreviews } from '../../lib/previews';
  import { keepSecondClick } from '../../lib/second-click';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  import type { PanelPlacement, PreviewPlace, PreviewsShow } from '../../lib/types';

  // The windows of an app, at its icon in the dock while the pointer rests on it. The core says which windows; this page lays
  // them out, leaves a place free for the picture of each and says where that is. The core then places the window of this page, and
  // Windows draws the pictures over it. The window never has the keyboard: with the keys, the same windows are in the icon's menu.

  /** Room around the content for its shadow. The core makes the window this much larger on each side. */
  const PAD = 28;

  let current = $state.raw<PreviewsShow | null>(null);
  let backdrop = $state<string | null>(null);
  let visible = $state(false);
  /** They take the place of another app's, and are simply there. Going along the dock, a fade at every icon would be a flicker. */
  let follows = $state(false);
  /**
   * The window whose card the pointer is on, and the one whose card is pressed; 0 for none. Not left to `:hover`: the core lets the
   * pointer through as soon as it is off the content, and then this page does not hear that it has gone.
   */
  let over = $state(0);
  let pressed = $state(0);

  /** Their pane is the one they were opened with (the core keeps it for the app's windows until they are put away). */
  const pane = $derived(current && paneOf(current));
  /** The glass is drawn by the sheet of liquid glass and not by the box (`Liquid.svelte`). */
  const liquid = $derived(pane !== null && drawsLiquid(pane, backdrop));
  /** The sheet, to ask it whether its lens is there before the previews are shown. */
  let sheet = $state<ReturnType<typeof Liquid>>();

  const ratio = $derived(pixelRatio.current || 1);
  const layout = $derived(current && layoutPreviews(current.windows, current.room, ratio, current.more));
  const iconUrl = (size: number) => bridge().iconUrl(current!.icon, Math.ceil(size * ratio));

  async function show(next: PreviewsShow) {
    // The windows of the same app are brought up to date where they are. Those of another app are first drawn unseen.
    if (current?.app !== next.app) {
      follows = visible;
      visible = false;
      backdrop = null;
      left();
    }
    current = next;
    await tick();
    if (current?.token !== next.token || !layout) return;
    const { width, height, cards } = layout;
    const places: PreviewPlace[] = cards
      .filter(({ window }) => window.width > 0)
      .map(({ window, picture }) => ({ id: window.id, rect: { ...picture, x: PAD + picture.x, y: PAD + picture.y } }));
    const placed = await bridge().invoke<PanelPlacement>('previews_ready', { token: next.token, width, height, pad: PAD, places });
    if (current?.token !== next.token) return;
    backdrop = placed.backdrop;
    // Liquid glass is shown with its lens, or without it after 100 ms, and then stays without it.
    if (liquid) await sheet?.ready(100);
    if (current?.token !== next.token) return;
    visible = true;
  }

  /** The pointer has gone. */
  function left() {
    over = 0;
    pressed = 0;
  }

  // The core puts the previews away when a window is gone to, and brings them up to date when one has closed.
  const go = (id: number) => void bridge().invoke('activate_window', { id });
  const close = (id: number) => void bridge().invoke('close_window', { id });

  onMount(() => {
    // The lenses of liquid glass are made ahead in idle moments, so that the first previews do not make them.
    if (shell.s?.settings.appearance.material === 'liquid') {
      prewarm([['panel', 14]]);
    }
    const b = bridge();
    const stops = [
      b.listen<PreviewsShow>('previews://show', (next) => void show(next)),
      b.listen('previews://pointer-left', left),
      b.listen('previews://hide', () => {
        current = null;
        visible = false;
        left();
      }),
    ];
    // Nothing is asked of this page before it says that it is listening.
    void Promise.all(stops)
      .then(() => b.invoke('surface_loaded'))
      .catch((error: unknown) => console.error(error));
    return () => stops.forEach((stop) => void stop.then((off) => off()));
  });
</script>

{#if current && layout && pane}
  <div
    class={['box', { visible, follows, plain: backdrop === null, liquid }]}
    data-scheme={pane.scheme}
    data-material={pane.material}
    data-glass={pane.step}
    role="group"
    aria-label={t('previews.label', { name: current.name })}
    style={paneStyleText(pane)}
    style:left="{PAD}px"
    style:top="{PAD}px"
    style:width="{layout.width}px"
    style:height="{layout.height}px"
    style:--card-pad="{CARD_PAD}px"
    style:--title="{TITLE}px"
    style:--backdrop={liquid ? undefined : backdrop ? `url("${backdrop}")` : 'none'}
  >
    <!-- The glass is only round the pictures: Windows draws each one over this page, in the place that was left free for it. -->
    <Liquid {pane} surface="panel" image={backdrop} bind:this={sheet} />
    {#each layout.cards as { window, rect, picture } (window.id)}
      {const title = $derived(window.title.trim() === '' ? current.name : window.title)}
      <div
        class={['card', { over: over === window.id, pressed: pressed === window.id, minimized: window.minimized }]}
        role="presentation"
        style:left="{rect.x}px"
        style:top="{rect.y}px"
        style:width="{rect.width}px"
        style:height="{rect.height}px"
        onpointerenter={() => (over = window.id)}
        onpointerleave={() => {
          if (over === window.id) left();
        }}
      >
        <!-- Under everything else in the card, so that a press anywhere but on the close button is on it. -->
        <button
          class="go"
          aria-label={window.minimized ? t('previews.minimized', { title }) : title}
          onpointerdown={() => (pressed = window.id)}
          onpointerup={() => (pressed = 0)}
          onclick={(e) => {
            keepSecondClick(e);
            go(window.id);
          }}
          onauxclick={(e) => {
            // The middle button closes a window here, as it does on a tab of a browser.
            if (e.button === 1) close(window.id);
          }}
        ></button>
        <div class="title">
          <img src={iconUrl(16)} alt="" />
          <span dir="auto">{title}</span>
        </div>
        <button class="close" aria-label={t('previews.close', { title })} {@attach liquid ? piece() : undefined} onclick={() => close(window.id)}>
          <svg viewBox="0 0 10 10" width="8" height="8" aria-hidden="true"><path d="M1 1l8 8M9 1L1 9" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" fill="none" /></svg>
        </button>
      </div>
      <div
        class={['picture', { minimized: window.minimized }]}
        style:left="{picture.x}px"
        style:top="{picture.y}px"
        style:width="{picture.width}px"
        style:height="{picture.height}px"
        aria-hidden="true"
      >
        <!-- Only where Windows draws nothing: one that is seen through its picture is that of a minimized window. -->
        {#if window.width <= 0}<img src={iconUrl(48)} alt="" />{/if}
      </div>
    {/each}
    {#if layout.more > 0}
      <p class="more" style:bottom="{PANEL_PAD}px" style:height="{MORE}px">
        {layout.more === 1 ? t('previews.more.one') : t('previews.more', { count: layout.more })}
      </p>
    {/if}
  </div>
{/if}

<style>
  .box {
    position: absolute;
    border-radius: 14px;
    color: var(--fg);
    background-image: linear-gradient(var(--panel-tint), var(--panel-tint)), var(--backdrop);
    background-size:
      auto,
      100% 100%;
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      var(--shadow-panel);
    opacity: 0;
  }
  .box.plain {
    background: var(--panel-solid);
  }
  /* Liquid glass: the sheet draws the picture, the tint, the light on the rim and the lift. It only fades as well. */
  @media not (forced-colors: active) {
    .box.liquid {
      isolation: isolate;
      background: none;
      box-shadow: none;
    }
  }
  /* It only fades. The pictures are not the page's, so they would not move with it. */
  .box.visible {
    opacity: 1;
    transition: opacity 0.1s linear;
  }
  .box.visible.follows {
    transition: none;
  }

  .card {
    position: absolute;
    border-radius: 9px;
  }
  .card.over {
    background: var(--hover);
  }
  .card.pressed {
    background: var(--press);
  }
  .go {
    position: absolute;
    inset: 0;
    border-radius: inherit;
  }
  .title {
    position: relative;
    display: flex;
    align-items: center;
    gap: 7px;
    height: var(--title);
    margin: var(--card-pad) var(--card-pad) 0;
    font-size: 12px;
    pointer-events: none;
  }
  .title img {
    width: 16px;
    height: 16px;
    flex: none;
  }
  .title span {
    flex: 1;
    min-width: 0;
    overflow-x: clip;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .minimized .title {
    color: var(--fg-dim);
  }
  /* The title makes room for the close button only while that is there. */
  .over .title {
    margin-right: calc(var(--card-pad) + 24px);
  }
  .close {
    position: absolute;
    top: var(--card-pad);
    right: var(--card-pad);
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    opacity: 0;
    background: var(--well);
  }
  .over .close {
    opacity: 1;
  }
  .close:hover {
    color: #fff;
    background: var(--danger);
  }

  .picture {
    position: absolute;
    display: grid;
    place-items: center;
    border-radius: 5px;
    background: var(--tile);
    box-shadow: 0 0 0 0.5px var(--glass-rim);
    pointer-events: none;
  }
  .picture img {
    width: 48px;
    height: 48px;
  }
  .picture.minimized img {
    opacity: 0.55;
  }

  .more {
    position: absolute;
    left: 0;
    right: 0;
    margin: 0;
    display: grid;
    place-items: center;
    font-size: 12px;
    color: var(--fg-dim);
  }

  /* A Windows contrast theme draws no pictures of the page and no shadows: the glass becomes one solid sheet with an edge. */
  @media (forced-colors: active) {
    .box,
    .box.plain {
      background-image: none;
      background-color: Canvas;
      box-shadow: none;
      outline: var(--ring);
      outline-offset: -1px;
    }
    .card.over {
      background: Canvas;
      outline: var(--ring-hot);
      outline-offset: -2px;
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
    .picture {
      background: Canvas;
      box-shadow: none;
      outline: var(--ring);
    }
  }
</style>
