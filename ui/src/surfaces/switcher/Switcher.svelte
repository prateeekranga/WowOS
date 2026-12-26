<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { devicePixelRatio as pixelRatio } from 'svelte/reactivity/window';
  import { bridge } from '../../lib/bridge';
  import Liquid from '../../lib/glass/Liquid.svelte';
  import { prewarm } from '../../lib/glass/lens';
  import { piece } from '../../lib/glass/piece';
  import { drawsLiquid, paneOf, paneStyleText } from '../../lib/glass/steps';
  import { pointerMoved } from '../../lib/search/selection';
  import { keepSecondClick } from '../../lib/second-click';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  import { NAME_GAP, NAME_HEIGHT, PAD, TILE_REACH, firstShown, iconLeft, layoutSwitcher, nameLeft } from '../../lib/switcher';
  import type { PanelPlacement, SwitcherItem, SwitcherShow } from '../../lib/types';

  // The App Switcher: one icon for each open app, the one used last first, on a sheet of glass in the middle of the display, with the chosen one
  // on a thinner piece of glass and its name below. The core says which apps and which one is chosen, and moves the choice as the keys come; this
  // page only draws. The window never has the keyboard, so nothing here listens for a key: the program in front keeps it the whole time.

  /** Room around the sheet for its shadow. The core makes the window this much larger on each side. */
  const WINDOW_PAD = 28;

  let current = $state.raw<SwitcherShow | null>(null);
  let selected = $state(0);
  /** The first app in sight: 0, but for a row with more apps than fit in the room. */
  let first = $state(0);
  let backdrop = $state<string | null>(null);
  let visible = $state(false);
  /** Where the pointer was last, so that the one that the sheet opened under is not taken for a wish. */
  let lastPointer: { x: number; y: number } | null = null;
  let nameWidth = $state(0);

  const pane = $derived(current && paneOf(current));
  /** The glass is drawn by the sheet of liquid glass and not by the box (`Liquid.svelte`). */
  const liquid = $derived(pane !== null && drawsLiquid(pane, backdrop));
  let sheet = $state<ReturnType<typeof Liquid>>();
  let box = $state<HTMLDivElement>();

  const ratio = $derived(pixelRatio.current || 1);
  const layout = $derived(current && layoutSwitcher(current.apps.length, current.room.width));
  const chosen = $derived(current?.apps[selected]);
  const iconUrl = (app: SwitcherItem, size: number) => bridge().iconUrl(app.icon, Math.ceil(size * ratio));
  const spoken = (app: SwitcherItem) => t(app.attention ? 'switcher.attention' : app.minimized ? 'switcher.minimized' : 'switcher.app', { name: app.name });

  /** The icons, drawn: all together and for no longer than `limit` ms, so that they come at once and not one after another as they load. */
  function iconsReady(limit: number) {
    const drawn = Promise.allSettled([...(box?.querySelectorAll('img') ?? [])].map((icon) => icon.decode()));
    return Promise.race([drawn, new Promise((done) => setTimeout(done, limit))]);
  }

  /** The choice is on the app at `at`. */
  function select(at: number) {
    selected = at;
    if (current && layout) first = firstShown(layout, current.apps.length, at, first);
  }

  async function show(next: SwitcherShow) {
    visible = false;
    backdrop = null;
    lastPointer = null;
    current = next;
    first = 0;
    select(next.selected);
    await tick();
    if (current?.token !== next.token || !layout) return;
    const placed = await bridge().invoke<PanelPlacement>('switcher_ready', {
      token: next.token,
      width: layout.width,
      height: layout.height,
      pad: WINDOW_PAD,
    });
    if (current?.token !== next.token) return;
    backdrop = placed.backdrop;
    // Liquid glass is shown with its lens, or without it after 100 ms, and then stays without it. The icons are waited for in the same 100 ms.
    await Promise.all([liquid ? sheet?.ready(100) : undefined, iconsReady(100)]);
    if (current?.token !== next.token) return;
    visible = true;
  }

  const choose = (app: SwitcherItem) => void bridge().invoke('switcher_pick', { id: app.id, go: false });
  const go = (app: SwitcherItem) => void bridge().invoke('switcher_pick', { id: app.id, go: true });

  onMount(() => {
    // The lenses of liquid glass are made ahead in idle moments, so that the first sheet does not make them.
    if (shell.s?.settings.appearance.material === 'liquid') {
      prewarm([['panel', 26]]);
    }
    const b = bridge();
    const stops = [
      b.listen<SwitcherShow>('switcher://show', (next) => void show(next)),
      b.listen<{ selected: number }>('switcher://move', (moved) => {
        if (current && Number.isInteger(moved.selected) && moved.selected >= 0 && moved.selected < current.apps.length) select(moved.selected);
      }),
      b.listen('switcher://hide', () => {
        current = null;
        visible = false;
      }),
    ];
    // Nothing is asked of this page before it says that it is listening.
    void Promise.all(stops)
      .then(() => b.invoke('surface_loaded'))
      .catch((error: unknown) => console.error(error));
    return () => stops.forEach((stop) => void stop.then((off) => off()));
  });
</script>

<!-- Always there, so that what is put into it is announced. The keyboard is not in this window, so nothing else would say which app is chosen. -->
<p class="sr-only" role="status">{visible && chosen ? spoken(chosen) : ''}</p>

{#if current && layout && pane}
  <div
    class={['box', { visible, plain: backdrop === null, liquid }]}
    data-scheme={pane.scheme}
    data-material={pane.material}
    data-glass={pane.step}
    role="group"
    bind:this={box}
    aria-label={t('switcher.label')}
    style={paneStyleText(pane)}
    style:left="{WINDOW_PAD}px"
    style:top="{WINDOW_PAD}px"
    style:width="{layout.width}px"
    style:height="{layout.height}px"
    style:--icon="{layout.icon}px"
    style:--reach="{TILE_REACH}px"
    style:--pad="{PAD}px"
    style:--backdrop={liquid ? undefined : backdrop ? `url("${backdrop}")` : 'none'}
    onpointerleave={() => (lastPointer = null)}
  >
    <Liquid {pane} surface="panel" radius={26} image={backdrop} bind:this={sheet} />
    <!-- The chosen one's glass glides to the next icon; it is one piece for the whole sheet. -->
    <span
      class="tile"
      aria-hidden="true"
      {@attach liquid ? piece() : undefined}
      style:width="{layout.icon + 2 * TILE_REACH}px"
      style:height="{layout.icon + 2 * TILE_REACH}px"
      style:transform="translate({iconLeft(layout, selected - first) - TILE_REACH}px, {PAD - TILE_REACH}px)"
    ></span>
    {#each current.apps as app, i (app.id)}
      {const place = $derived(i - first)}
      {const more = $derived((place === 0 && i > 0) || (place === layout.fits - 1 && i < current.apps.length - 1))}
      <!-- Never reached by the keyboard, which stays with the program in front; a button so that assistive tools can press it as they press the dock's. -->
      <button
        class={['app', { attention: app.attention, away: place < 0 || place >= layout.fits, more: more && i !== selected }]}
        tabindex="-1"
        aria-label={spoken(app)}
        aria-current={i === selected ? 'true' : undefined}
        style:left="{iconLeft(layout, place)}px"
        style:top="{PAD}px"
        style:width="{layout.icon}px"
        style:height="{layout.icon}px"
        onpointermove={(e) => {
          // Only a pointer that really moved chooses: the sheet may have opened under one that is at rest.
          if (pointerMoved(lastPointer, e.clientX, e.clientY) && i !== selected) choose(app);
          lastPointer = { x: e.clientX, y: e.clientY };
        }}
        onclick={(e) => {
          keepSecondClick(e);
          go(app);
        }}
      >
        <img src={iconUrl(app, layout.icon)} alt="" draggable="false" />
      </button>
    {/each}
    {#if chosen}
      <p
        class="name"
        dir="auto"
        aria-hidden="true"
        bind:clientWidth={nameWidth}
        style:left="{nameLeft(layout, selected - first, nameWidth)}px"
        style:top="{PAD + layout.icon + NAME_GAP}px"
        style:height="{NAME_HEIGHT}px"
        style:max-width="{layout.width - 2 * PAD}px"
      >
        {chosen.name}
      </p>
    {/if}
  </div>
{/if}

<style>
  .box {
    position: absolute;
    border-radius: 26px;
    color: var(--fg);
    background-image: linear-gradient(var(--panel-tint), var(--panel-tint)), var(--backdrop);
    background-size:
      auto,
      100% 100%;
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      var(--shadow-panel);
    opacity: 0;
    user-select: none;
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
  /* A soft fade when it comes, and none when it goes: the next thing that is on the screen is the app that was chosen. */
  .box.visible {
    opacity: 1;
    transition: opacity 0.08s linear;
  }

  /* The thinner piece of glass under the chosen icon. Liquid glass puts the light on its rim (`data-piece`); the others have a rim of their own. */
  .tile {
    position: absolute;
    left: 0;
    top: 0;
    border-radius: 19px;
    background: var(--tile);
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      inset 0 1px 0.5px -0.5px rgb(255 255 255 / 0.5);
    transition: transform 0.09s var(--ease-out);
  }
  :global(html[data-still]) .tile {
    transition: none;
  }
  .box.liquid .tile {
    box-shadow: var(--piece);
  }
  /* White on a pale sheet has no edge to see; a faint shadow gives it one. */
  .box[data-scheme='light']:not(.liquid) .tile {
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      0 0 0 0.5px rgb(0 0 0 / 0.08),
      0 1px 5px rgb(0 0 0 / 0.1);
  }

  .app {
    position: absolute;
    display: grid;
    place-items: center;
    padding: 0;
    border-radius: 16px;
    background: none;
    cursor: default;
  }
  .app img {
    width: 100%;
    height: 100%;
    pointer-events: none;
    filter: drop-shadow(0 1px 1.5px rgb(0 0 0 / 0.25));
  }
  /* A row with more apps than fit: those out of sight, and the faint one at the edge that says there are more that way. */
  .app.away {
    visibility: hidden;
  }
  .app.more {
    opacity: 0.4;
  }
  /* The dock's mark for an app that asks for attention, on the corner of its icon. */
  .app.attention::after {
    content: '';
    position: absolute;
    top: -2px;
    right: -2px;
    width: max(9px, calc(var(--icon) * 0.2));
    aspect-ratio: 1;
    border-radius: 50%;
    background: var(--danger);
    box-shadow:
      0 0 0 1.5px #fff,
      0 1px 4px rgb(0 0 0 / 0.35);
  }

  .name {
    position: absolute;
    margin: 0;
    font: 500 13px/18px var(--font-text);
    white-space: nowrap;
    overflow-x: clip;
    text-overflow: ellipsis;
    min-width: 0;
    pointer-events: none;
  }

  /* A Windows contrast theme draws no picture and no shadow: the sheet becomes one solid surface with an edge, and the chosen one a frame. */
  @media (forced-colors: active) {
    .box,
    .box.plain {
      background-image: none;
      background-color: Canvas;
      box-shadow: none;
      outline: var(--ring);
      outline-offset: -1px;
    }
    .tile {
      forced-color-adjust: none;
      background: Canvas;
      box-shadow: none;
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
    .app.attention::after {
      background: Highlight;
      box-shadow: none;
      outline: 2px solid CanvasText;
    }
  }
</style>
