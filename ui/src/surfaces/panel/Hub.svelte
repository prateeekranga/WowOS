<script module lang="ts">
  import type { Component } from 'svelte';
  import { LOOKS } from '../../lib/hub';
  import type { LookProps } from '../../lib/hub-state.svelte';
  import { shell } from '../../lib/state.svelte';
  import type { HubLook } from '../../lib/types';
  import Tiles from './hub/Tiles.svelte';

  // The looks other than Tiles are found by what is there: the files are loaded when they are wanted, and a look whose file is not there is drawn as
  // Tiles. Tiles is part of this file, since nothing may come later than it did before there were looks.
  const files = import.meta.glob<{ default: Component<LookProps> }>('./hub/{List,Board,Rings}.svelte');

  /** What is drawn: the look that was asked for, the look that it is (Tiles when the asked one has no file), and its drawing. */
  interface Drawn {
    asked: HubLook;
    look: HubLook;
    component: Component<LookProps>;
  }

  const tiles: Drawn = { asked: 'tiles', look: 'tiles', component: Tiles };
  /** The looks that are here already: a hub that opens with one of them is drawn with it from its first frame. */
  const ready = new Map<HubLook, Drawn>([['tiles', tiles]]);

  async function draw(asked: HubLook): Promise<Drawn> {
    const here = ready.get(asked);
    if (here) return here;
    const file = files[`./hub/${asked.charAt(0).toUpperCase()}${asked.slice(1)}.svelte`];
    if (file) {
      try {
        const drawn: Drawn = { asked, look: asked, component: (await file()).default };
        ready.set(asked, drawn);
        return drawn;
      } catch (error) {
        console.warn('hub: the look could not be loaded', asked, error);
      }
    }
    return { asked, look: 'tiles', component: Tiles };
  }

  // The look that was chosen is loaded with this file, before the first hub is drawn: `Panel.svelte` measures the hub once, right after it is put
  // on the page, and a look that came later would be measured as another one, shown so and then change its size. The state is there before any
  // surface is loaded.
  const chosen = shell.s?.settings.hub.look;
  if (chosen !== undefined) await draw(chosen);
  // This file is loaded once and the page stays up, so a look that is chosen later is fetched when it is chosen, not when the hub opens next.
  $effect.root(() => {
    $effect(() => {
      const asked = shell.s?.settings.hub.look;
      if (asked !== undefined) void draw(asked);
    });
  });
</script>

<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { Attachment } from 'svelte/attachments';
  import { Hub } from '../../lib/hub-state.svelte';
  import { t } from '../../lib/strings';
  import Calendar from './Calendar.svelte';
  import Sound from './Sound.svelte';
  import Tabs from './Tabs.svelte';
  import Level from './hub/Level.svelte';
  import Mute from './hub/Mute.svelte';
  import StatusGlyphs from '../../lib/ui/StatusGlyphs.svelte';

  // The frame of the Control Hub: the dialog, its keys, its pages and the shared looks of what they are made of. What is on the page of controls is
  // a look's to draw (`hub/Tiles.svelte`, `List`, `Board`, `Rings`), from the model in `lib/hub.ts` and the controls in `hub/`; what the page does is
  // `lib/hub-state.svelte.ts`. The page of sound has the outputs and the volume of each app.
  //
  // A person can have the day as a tab in the hub (`hub.today` is `tab`). Two tabs then stand above the page of controls, whatever the look
  // (`Tabs.svelte`), and the other of them shows the calendar of the Today panel (`Calendar.svelte`). They are the frame's, so a look knows nothing
  // of them. Without the setting nothing here is another than it was.

  /**
   * `clear` is how high the panel can be without running off the display, CSS pixels, when the core says it. `token` is the number of the panel and
   * `page` the page it is to begin with, the controls when nothing is said.
   */
  let { clear, token = 0, page }: { clear?: number | null; token?: number; page?: 'today' } = $props();

  const hub = new Hub(untrack(() => ({ token, page })));
  const blocks = $derived(hub.blocks);
  /** The tabs are above the controls and the day, and not above the page about sound, which has a way back instead. */
  const tabs = $derived(hub.tabbed && hub.page !== 'sound');

  // The look -----------------------------------------------------------------------------------------

  let drawn = $state.raw<Drawn>(untrack(() => ready.get(hub.settings.look)) ?? tiles);
  const look = $derived(drawn.look);
  const frame = $derived(LOOKS[look]);
  $effect(() => {
    const asked = hub.settings.look;
    if (asked === untrack(() => drawn.asked)) return;
    // The new look is loaded first, and then takes the old one's place, with the hub open all the time.
    let stale = false;
    void draw(asked).then((next) => {
      if (!stale) drawn = next;
    });
    return () => (stale = true);
  });

  /** The hub is never higher than this, and what is on its page scrolls instead (the one about sound does). The tabs come on top. */
  const HIGHEST = 620;
  /** How high the tabs are (`Tabs.svelte`), without the padding of the look above them. */
  const TABS_HIGH = 30;
  const most = $derived(HIGHEST + (tabs ? TABS_HIGH + frame.padding : 0));
  const highest = $derived(Math.min(most, clear ?? most));

  /** The sliders on the page about sound are always straight, whatever the look: a thin line in List, and the bar in the others. */
  const straight = $derived(look === 'list' ? ({ shape: 'line', size: 14, thick: 4 } as const) : ({ shape: 'bar', size: undefined, thick: undefined } as const));

  /**
   * The glass is liquid. Read once, when the hub is drawn, from the box that Panel draws round it, which carries the pane the panel was opened
   * with: it keeps it while it is open.
   */
  let liquid = $state(false);
  /** The box that Panel draws round the hub, whose corners are the look's. */
  let box = $state.raw<HTMLElement | null>(null);
  const outside: Attachment<HTMLElement> = (root) => {
    liquid = root.closest('[data-material]')?.getAttribute('data-material') === 'liquid';
    box = root.closest<HTMLElement>('.box');
    return () => (box = null);
  };
  // Panel gives its box the corner of a panel (`--radius-panel`); another look has another one (`LOOKS`).
  $effect(() => {
    box?.style.setProperty('--radius-panel', `${frame.radius}px`);
  });

  // The radios, the pages and the readings -------------------------------------------------------------------

  // The core has opened the hub anew while it was on the screen, and `Panel.svelte` has kept it: it goes on, on the page that is asked for now.
  $effect(() => {
    const asked = { token, page };
    untrack(() => hub.goOn(asked));
  });
  $effect(() => hub.settle());
  $effect(() => hub.arrive());
  $effect(() => hub.syncLoad());
  onMount(() => () => hub.stop());
</script>

<svelte:window onkeydown={(e) => hub.onKey(e)} />

{#snippet volume()}
  <div class="with-button">
    <Level {hub} which="sound" {...straight} {liquid}>
      <span class="tiny"><StatusGlyphs kind="volume" volume={{ level: 1, muted: false }} /></span>
    </Level>
    <Mute {hub} class="round" />
  </div>
{/snippet}

<div
  class={['hub', { tabbed: tabs }]}
  role="dialog"
  aria-label={hub.page === 'sound' ? t('hub.sound') : hub.page === 'today' ? t('status.today') : t('status.hub')}
  tabindex="-1"
  data-look={look}
  style:max-height="{highest}px"
  style:--look-width="{frame.width}px"
  style:--look-padding="{frame.padding}px"
  style:--look-gap="{frame.gap}px"
  {@attach outside}
>
  <!-- What opens Windows Settings or Task Manager, and what the page of sound has, as a description of the control that leads there. A
       description may be a node that is not shown. -->
  <span id="hub-opens-settings" hidden>{t('hub.opensSettings')}</span>
  <span id="hub-opens-manager" hidden>{t('hub.opensManager')}</span>
  <span id="hub-sound-more" hidden>{t('hub.sound.more')}</span>

  {#if tabs}<Tabs {hub} {liquid} />{/if}
  {#if hub.page === 'sound'}
    <div class={['page', 'second', { turned: hub.turned }]}><Sound {volume} {liquid} shape={straight.shape} onback={() => hub.back()} /></div>
  {:else if hub.page === 'today'}
    <!-- The calendar is a piece of glass where the tiles are; List has no tiles, and a lens over nothing would only bend the panel. -->
    <div class={['page', 'day', { turned: hub.turned }]} id="hub-page" role="tabpanel" aria-labelledby="hub-tab-today">
      <Calendar liquid={liquid && look !== 'list'} />
    </div>
  {:else}
    <div
      class={['page', { turned: hub.turned }]}
      id={tabs ? 'hub-page' : undefined}
      role={tabs ? 'tabpanel' : undefined}
      aria-labelledby={tabs ? 'hub-tab-main' : undefined}
    >
      {#if blocks.length === 0}
        <div class="tile empty">
          <p>{t('hub.empty')}</p>
          <button class="pill" onclick={() => hub.act('settings:hub')}>{t('hub.emptyChoose')}</button>
        </div>
      {:else}
        <drawn.component {hub} {blocks} {liquid} />
      {/if}
    </div>
  {/if}
</div>

<style>
  .hub {
    display: flex;
    width: var(--look-width);
  }
  /* The panel puts the page's focus here so a screen reader names it; the controls carry the visible ring. */
  .hub:focus-visible {
    outline: none;
  }
  .page {
    flex: 1;
    min-width: 0;
    display: grid;
    /* One column that is never wider than the panel: a long name (a network, an output, a track) is cut short with an ellipsis and does not push
       the page out to the right, which the panel would cut off. */
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    gap: var(--look-gap);
    padding: var(--look-padding);
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--fg-faint) transparent;
    --from: -10px;
  }
  /* This one scrolls inside, between its head and its foot. */
  .page.second {
    grid-template-rows: minmax(0, 1fr);
    overflow: hidden;
    --from: 10px;
  }
  /* The day comes from the side of its tab. The calendar asks this page how wide it is. */
  .page.day {
    --from: 10px;
    container-type: inline-size;
  }
  /* The tabs stand above the page, which has the height that they leave and scrolls in it. */
  .hub.tabbed {
    flex-direction: column;
  }
  .hub.tabbed > .page {
    flex: 1 1 auto;
    min-height: 0;
  }
  .page.turned {
    animation: turn 0.18s var(--ease-out);
  }
  @keyframes turn {
    from {
      opacity: 0;
      transform: translateX(var(--from));
    }
  }

  /* What the pages are made of, in every look. Without a weight of its own, so that what is said about one of them alone is stronger. */
  :where(.hub) :global {
    .tile {
      display: block;
      padding: 10px 12px 12px;
      border-radius: 15px;
      background: var(--tile);
      box-shadow: inset 0 0 0 0.5px var(--separator);
      text-align: left;
    }
    button.tile {
      transition: background-color 0.12s var(--ease-press);
    }
    button.tile:hover {
      background: color-mix(in srgb, var(--tile), var(--fg) 6%);
    }
    button.tile:active {
      background: color-mix(in srgb, var(--tile), var(--fg) 12%);
    }

    .badge {
      position: relative;
      flex: none;
      display: grid;
      place-items: center;
      width: 30px;
      height: 30px;
      border-radius: 50%;
      background: var(--well);
      color: var(--fg);
      transition: background-color 0.18s var(--ease-out);
    }
    .badge.on {
      background: var(--accent);
      color: var(--accent-fg);
    }

    .words {
      display: grid;
      min-width: 0;
      gap: 1px;
      text-align: left;
    }
    .name {
      font-size: 12.5px;
      font-weight: 600;
      min-width: 0;
      overflow-x: clip;
      white-space: nowrap;
      text-overflow: ellipsis;
    }
    .detail {
      font-size: 11.5px;
      font-weight: 400;
      color: var(--fg-dim);
      min-width: 0;
      overflow-x: clip;
      white-space: nowrap;
      text-overflow: ellipsis;
    }
    .caption {
      margin: 0 0 8px;
      font-size: 12px;
      font-weight: 600;
    }

    .with-button {
      display: grid;
      grid-template-columns: 1fr auto;
      gap: 10px;
      align-items: center;
    }
    .tiny {
      display: block;
      scale: 0.82;
    }
    .round {
      display: grid;
      place-items: center;
      width: 26px;
      height: 26px;
      border-radius: 50%;
      background: var(--well);
    }
    .round.on {
      background: var(--accent);
      color: var(--accent-fg);
    }

    .row {
      display: flex;
      align-items: center;
      gap: 9px;
      padding: 10px 12px;
      width: 100%;
    }
    .grow {
      flex: 1;
    }

    .pill {
      flex: none;
      padding: 5px 11px;
      border-radius: 13px;
      font-size: 12px;
      font-weight: 600;
      background: var(--well);
    }
    .pill:hover {
      background: color-mix(in srgb, var(--well), var(--fg) 8%);
    }
    .pill:active {
      background: color-mix(in srgb, var(--well), var(--fg) 16%);
    }
  }

  /* A hub with nothing in it says so, and offers the way to choose what to show. */
  .empty {
    display: grid;
    justify-items: start;
    gap: 10px;
  }
  .empty p {
    margin: 0;
    font-size: 12px;
    line-height: 1.35;
  }

  /* Windows contrast themes: a tile's edge was a shadow, a badge's disc a tint. Highlight and HighlightText stand for
     --accent and --accent-fg there already, so the "on" states only need their edge kept. */
  @media (forced-colors: active) {
    :where(.hub) :global {
      .tile {
        box-shadow: none;
        outline: var(--ring);
        outline-offset: -1px;
      }
      button.tile:hover {
        outline: var(--ring-hot);
        outline-offset: -2px;
      }
      .badge,
      .round {
        outline: var(--ring-button);
        outline-offset: -1px;
      }
      .badge.on,
      .round.on {
        forced-color-adjust: none;
        background: Highlight;
        color: HighlightText;
        outline-color: HighlightText;
      }
      /* The keyboard ring of app.css (3px Highlight) loses to the edge rules above, which name a class as well, so a
         focused tile would look like every other tile. Said again here, after them, and with the weight of the hover
         rule, because a tile under the pointer is the one most likely to be focused too. */
      button.tile:focus-visible,
      button.badge:focus-visible,
      .round:focus-visible,
      .pill:focus-visible {
        outline: 3px solid Highlight;
        outline-offset: 2px;
      }
      .pill {
        outline: var(--ring-button);
        outline-offset: -1px;
      }
      .pill:hover {
        outline: var(--ring-hot);
        outline-offset: -2px;
      }
    }
  }
</style>
