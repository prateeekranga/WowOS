<script lang="ts">
  import { onMount } from 'svelte';
  import { bridge } from '../../../lib/bridge';
  import { shownItems } from '../../../lib/dock/items';
  import { LOOKS, type LookName } from '../../../lib/dock/looks';
  import { bareRing, markFor } from '../../../lib/dock/marks';
  import { CARD_ITEMS, CARD_SIDE, SAMPLE_ITEMS, sampleItems, samplePane, samplePlan, type Moving } from '../../../lib/dock/sample';
  import { dayOf, watchDay, type Day } from '../../../lib/dock/today';
  import { tintStyle, type Look } from '../../../lib/glass/strip';
  import { isDark } from '../../../lib/wallpaper';
  import type { DockItem, ShellState } from '../../../lib/types';
  import Mark from '../../dock/Mark.svelte';
  import Shelf from '../../dock/Shelf.svelte';
  import Today from '../../dock/Today.svelte';

  // The dock in small: the person's first icons on a shelf of the glass they have, over a wallpaper of its own. It is the dock's own drawing (`Shelf`,
  // `Mark`, `Today`) laid out by the dock's own sums (`lib/dock/sample.ts`), made smaller to fit, so that a choice of the page is seen as the dock will
  // show it. With nothing else said it is the whole sample on the top of the page, with the pointer on the third icon so that magnification is seen.
  //
  //   <DockSample {s} {moving} />            what is set now, and what a slider moves while its thumb is down
  //   <DockSample {s} look="capsule" />      one card of the four looks: five icons, no pointer, the values of that look
  //
  // It is a still drawing, not the glass library: a sheet of liquid glass with a lens costs a filter as large as itself, and a sample that never moves
  // would pay it for nothing. The shelf is blurred by the page here (`blurred`) over the wallpaper behind it, with the tint of the glass the person has
  // chosen, so the strength and the kind of the glass, the shape, the gap and the marks are all what they will be. It always lies at the bottom, whatever
  // side the dock is on: it is a picture of the shelf and the icons and not of the screen, and the bottom is where the sums of the dock are made.

  let { s, moving = {}, look = null }: { s: ShellState; moving?: Moving; look?: LookName | null } = $props();

  const card = $derived(look !== null);
  /** The settings of the dock the sample is of: the page's own, the sliders as they move, or a look's five values on the usual icons, without magnification. */
  const dock = $derived(card ? { ...s.settings.dock, ...LOOKS[look!], size: 48, magnify: false } : { ...s.settings.dock, ...moving });

  let day = $state.raw<Day>(dayOf(new Date()));
  // Only while the tile of the date is in the dock: once a minute, and the tile is drawn again only for another day.
  $effect(() => (s.settings.dock.items.today === 'off' ? undefined : watchDay((now) => (day = now))));

  const items = $derived<DockItem[]>(sampleItems(shownItems(s.dock, dock, day.full), card ? CARD_ITEMS : SAMPLE_ITEMS));
  /**
   * Whether the picture behind the shelf is a dark one. With the text colour on Automatic the core has judged the picture under the real dock, and the
   * sample goes with that, whatever the wallpaper is and whoever made it. With a colour of the person's own the judgement is not known: then it is the
   * picture that WowOS draws, which has a light and a dark version, or else the theme of Windows.
   */
  const night = $derived(
    s.settings.appearance.text === 'auto'
      ? s.glass.dock.scheme === 'dark'
      : s.settings.wallpaper.source === 'drawn'
        ? isDark(s.settings.wallpaper.scheme, s.appearance.theme)
        : s.appearance.theme === 'dark',
  );
  const pane = $derived(samplePane(s.settings.appearance, dock.glass, night ? 'dark' : 'light'));
  const glass = $derived<Look>({ pane, image: null, colour: null, solid: pane.step === 'solid', sheet: false });

  // The pictures of the icons come from the core, and a page that is only drawn as text (a test, a first frame on a server) has no core to ask.
  let mounted = $state(false);
  onMount(() => {
    mounted = true;
  });

  let width = $state(0);
  let height = $state(0);
  const plan = $derived(card ? samplePlan(items, dock, { width, height }, false, CARD_SIDE) : samplePlan(items, dock, { width, height }, true));
  const geo = $derived(plan.geo);

  /** The pictures are asked for in steps of 32 pixels, at twice the size of the icon, so a slider does not ask for a new picture with every step. */
  const iconSize = $derived(Math.ceil((Math.max(geo.tile * geo.maxScale, 48) * 2) / 32) * 32);

  /** Where each item stands in the drawing: the slot at its rest size, moved by the layout, with the scale its icon has. */
  const boxes = $derived(
    items.map((item, i) => {
      const slot = plan.layout.slots[i]!;
      const rest = item.kind === 'separator' ? geo.separator : geo.tile;
      return { item, left: plan.width / 2 + slot.start + (slot.length - rest) / 2, scale: slot.scale, mark: markFor(item, dock.showRunningDots, dock.mark) };
    }),
  );

  let shelf = $state<HTMLDivElement>();
  $effect(() => {
    if (!shelf) return;
    shelf.style.left = `${plan.width / 2 + plan.layout.shelfStart}px`;
    shelf.style.width = `${plan.layout.shelfLength}px`;
  });
</script>

<div
  class={['ground', { card }]}
  data-wall={night ? 'night' : 'day'}
  data-scheme={pane.scheme}
  data-material={pane.material}
  data-glass={pane.step}
  data-shelf={dock.shelf}
  bind:clientWidth={width}
  bind:clientHeight={height}
  style={tintStyle(pane)}
  style:--strip="none"
  style:--solid="var(--glass-solid)"
  style:--mark-ring={bareRing(dock.shelf, pane.scheme)}
  aria-hidden="true"
>
  <div
    class="stage"
    style:width="{plan.width}px"
    style:height="{plan.height}px"
    style:margin-left="{-plan.width / 2}px"
    style:transform="scale({plan.scale})"
    style:--tile="{geo.tile}px"
    style:--sep="{geo.separator}px"
    style:--base="{geo.edge + geo.padBottom}px"
    style:--pad-bottom="{geo.padBottom}px"
    style:--margin="{geo.edge}px"
    style:--shelf-height="{geo.shelfHeight}px"
    style:--radius="{geo.radius}px"
  >
    <Shelf kind={dock.shelf} edge="bottom" look={glass} radius={geo.radius} blurred bind:el={shelf} />
    {#each boxes as { item, left, scale, mark } (item.id)}
      {#if item.kind === 'separator'}
        <div class="slot gap" style:left="{left}px"><span></span></div>
      {:else}
        <div class="slot" style:left="{left}px">
          <span class="mag" style:transform={scale === 1 ? undefined : `scale(${scale.toFixed(4)})`}>
            {#if item.kind === 'today'}
              <Today {day} />
            {:else if mounted}
              <img src={bridge().iconUrl(item.icon, iconSize)} alt="" draggable="false" />
            {/if}
          </span>
          <Mark kind={dock.mark} count={mark.count} on={mark.running} colour={dock.markColor} edge="bottom" scheme={pane.scheme} />
        </div>
      {/if}
    {/each}
  </div>
</div>

<style>
  /* The ground is a wallpaper of its own, with light behind where the shelf stands, so that what the glass lets through can be seen: a night sky and
     a day sky, as on the small desktops of the page Appearance. */
  .ground {
    position: relative;
    overflow: hidden;
    width: 100%;
    height: 150px;
    /* The sun is a circle of its own size: a percentage of a box that is four times as wide as it is high would flatten it into an oval. */
    --sun: 14px;
    border-radius: 12px;
    color: var(--fg);
    box-shadow: inset 0 0 0 0.5px rgb(0 0 0 / 0.2);
  }
  .ground.card {
    --sun: 9px;
    height: auto;
    aspect-ratio: 10 / 7;
    border-radius: 8px;
  }
  .ground[data-wall='night'] {
    background:
      radial-gradient(ellipse 34% 30% at 22% 100%, rgb(255 190 140 / 0.85), transparent 72%),
      radial-gradient(ellipse 30% 24% at 80% 96%, rgb(255 140 170 / 0.55), transparent 70%),
      radial-gradient(circle var(--sun) at 62% 36%, rgb(255 240 212 / 0.9) 0 32%, rgb(255 199 154 / 0.35) 33%, transparent 72%),
      linear-gradient(180deg, #1b1236 0%, #4a2458 42%, #b8605f 78%, #ea9869 100%);
  }
  .ground[data-wall='day'] {
    background:
      radial-gradient(ellipse 34% 30% at 24% 100%, rgb(47 75 146 / 0.9), transparent 72%),
      radial-gradient(ellipse 30% 24% at 78% 96%, rgb(255 255 255 / 0.9), transparent 70%),
      linear-gradient(180deg, #f2f6fc 0%, #bcd0ea 38%, #6f8fc9 72%, #2f4b92 100%);
  }

  /* The drawing is made at the size of the real dock and then smaller, from the middle of its lower edge. */
  .stage {
    position: absolute;
    left: 50%;
    bottom: 0;
    transform-origin: 50% 100%;
  }
  .slot {
    position: absolute;
    bottom: var(--base);
    width: var(--tile);
    height: var(--tile);
  }
  .gap {
    width: var(--sep);
  }
  .gap span {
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
  @media not (forced-colors: active) {
    .ground[data-shelf='none'] .gap span {
      background: var(--fg-dim);
    }
  }
  .mag {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    transform-origin: 50% 100%;
  }
  .mag img,
  .mag :global(.today) {
    display: block;
    width: 100%;
    height: 100%;
    filter: drop-shadow(0 1px 1.5px rgb(0 0 0 / 0.22));
  }

  /* A contrast theme drops the wallpaper's colours, but the sample is a picture of what is chosen: it keeps them, with a frame of the theme's own. The
     shelf and the marks in it already take the theme's colours (`Shelf.svelte`, `Mark.svelte`). */
  @media (forced-colors: active) {
    .ground {
      forced-color-adjust: none;
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
  }
</style>
