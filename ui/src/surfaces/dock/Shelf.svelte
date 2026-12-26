<script lang="ts">
  import { EDGES } from '../../lib/glass/lens';
  import Liquid from '../../lib/glass/Liquid.svelte';
  import type { Look } from '../../lib/glass/strip';
  import type { DockPosition, DockShelf } from '../../lib/types';

  // The panel the dock's icons stand on. The dock draws it from the strip that the core sent, and Settings draws the same one, smaller and still, in the
  // sample of the page and on the cards of the four looks (`pages/Dock.svelte`), so that what is chosen there is the thing that is drawn here.
  //
  // The parent says where it is: `left` and `width` of a dock that lies, `top` and `height` of one that stands (written by hand every frame in the dock),
  // and the custom properties `--margin` (space to the edge of the screen), `--shelf-height` (its thickness) and `--radius`. This file draws what is on
  // it: the frosted glass of a strip pinned to the window, or the sheet of liquid glass, or the plain colour of solid glass, and in each of the three
  // shapes that the setting has.
  //
  //   free  floats, round on all four corners.
  //   edge  is joined to the edge of the screen: only its two inner corners are round, and there is no light along the foot, which is no edge of glass. In
  //         liquid glass the sheet reaches that far under the edge of the window (`foot`), where the window cuts it off: the lens then has no edge to
  //         bend the picture along at the foot, and the round corners are the inner two.
  //   none  is not drawn at all. The icons stand on the picture of the desktop (their rings keep them seen: `pages` set the ring for it). A contrast theme
  //         draws it anyway, because there the marks need a ground.

  interface Props {
    kind: DockShelf;
    /** The edge of the display the dock is at. */
    edge: DockPosition;
    look: Look;
    /** The radius of the round corners, CSS pixels. */
    radius: number;
    /** The size of the window that the picture of the glass is of; null for a picture that is no window's (a sample draws its own ground behind). */
    frame?: { width: number; height: number } | null;
    /** Nothing moves it now, so a change of its length is a transition (the dock is settled). */
    settled?: boolean;
    /** The ground behind it is blurred by the page itself, as in the sample on a page of Settings, which has no strip from the core and draws no sheet. */
    blurred?: boolean;
    /** The element, for a parent that sets its box by hand. */
    el?: HTMLDivElement;
  }

  let { kind, edge, look, radius, frame = null, settled = false, blurred = false, el = $bindable() }: Props = $props();

  const upright = $derived(edge !== 'bottom');
  /** How far the sheet of a shelf at the edge reaches past it: where the lens bends the picture along the foot, which the window cuts off. */
  const FOOT = Math.ceil(EDGES.shelf.bevel) + 2;
  const foot = $derived(kind === 'edge' && look.sheet ? FOOT : 0);
  /** The shelf itself is one pixel longer than the one that was asked for at the foot (see its style), and the sheet reaches `foot` past that. */
  const reach = $derived(foot > 0 ? foot + 1 : 0);

  let liquid = $state<ReturnType<typeof Liquid>>();

  /** Where the sheet of liquid glass lies, in the window: the parent says where the shelf is, and the sheet reaches past it at the foot. */
  export function size(width: number, height: number): void {
    liquid?.size(edge === 'bottom' ? width : width + reach, edge === 'bottom' ? height + reach : height);
  }
  export function place(x: number, y: number): void {
    liquid?.place(edge === 'left' ? x - reach : x, y);
  }
  /** For a shelf that is moved by a transition: reads its box from the page (one layout). */
  export function measure(): void {
    liquid?.measure();
  }
</script>

<div
  class={['shelf', { upright, settled, blurred, solid: look.solid, sheet: look.sheet }]}
  data-shelf={kind}
  data-edge={edge}
  bind:this={el}
>
  <!-- Liquid glass only: the picture of the whole window, bent along the edge of the shelf, its tint and the light on its rim. Nothing is drawn here
       otherwise. At the edge of the screen it lies in a box that reaches past the shelf at its foot. -->
  {#if kind !== 'none' && !blurred}
    <div class={['under', { foot: foot > 0 }]} style:--foot="{foot}px">
      <Liquid pane={look.pane} surface="shelf" image={look.image} {radius} {frame} manual bind:this={liquid} />
    </div>
  {/if}
</div>

<style>
  /* The shelf: the blurred wallpaper behind this part of the screen, a tint, a bright top edge. */
  .shelf {
    position: absolute;
    bottom: var(--margin);
    height: var(--shelf-height);
    border-radius: var(--radius);
    background-image:
      linear-gradient(180deg, rgb(255 255 255 / 0.1), rgb(255 255 255 / 0) 55%),
      linear-gradient(var(--glass-tint), var(--glass-tint)),
      var(--strip);
    /* `fixed` pins the picture to the window, so it stays put while the shelf changes width. */
    background-attachment: scroll, scroll, fixed;
    background-size: auto, auto, 100vw 100vh;
    background-position: 0 0;
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      inset 0 1px 0 var(--glass-edge),
      0 0 0 0.5px var(--glass-rim),
      0 10px 30px rgb(0 0 0 / 0.26),
      0 2px 8px rgb(0 0 0 / 0.16);
  }
  .shelf.solid {
    background-image: linear-gradient(var(--solid), var(--solid));
  }
  /* A sample has no strip to pin: the ground is behind it on the page, and the page blurs what is behind the shelf. */
  .shelf.blurred {
    backdrop-filter: blur(14px) saturate(1.25);
  }
  /* Liquid glass: the sheet (Liquid.svelte) draws the picture, the tint, the light on the rim and the shadow, so none of these is the shelf's own. A
     contrast theme draws no sheet and keeps the rules of its own block below. */
  @media not (forced-colors: active) {
    .shelf.sheet {
      isolation: isolate;
      background-image: none;
      box-shadow: none;
      backdrop-filter: none;
    }
  }
  .shelf.upright {
    bottom: auto;
    left: var(--margin);
    height: auto;
    width: var(--shelf-height);
  }
  .shelf[data-edge='right'] {
    left: auto;
    right: var(--margin);
  }

  /* Joined to the edge: only the two corners away from it are round, and the shelf reaches one pixel past the edge, so that the line of light along the
     inside of its rim is not drawn along the foot. */
  .shelf[data-shelf='edge'] {
    border-radius: var(--radius) var(--radius) 0 0;
    bottom: -1px;
    height: calc(var(--shelf-height) + 1px);
  }
  .shelf[data-shelf='edge'].upright {
    border-radius: 0 var(--radius) var(--radius) 0;
    bottom: auto;
    height: auto;
    left: -1px;
    width: calc(var(--shelf-height) + 1px);
  }
  .shelf[data-shelf='edge'][data-edge='right'] {
    border-radius: var(--radius) 0 0 var(--radius);
    left: auto;
    right: -1px;
  }

  /* Not there: the icons stand on the desktop. */
  @media not (forced-colors: active) {
    .shelf[data-shelf='none'] {
      display: none;
    }
  }

  .under {
    position: absolute;
    inset: 0;
    border-radius: inherit;
  }
  .under.foot {
    isolation: isolate;
    inset: 0 0 calc(-1 * var(--foot)) 0;
  }
  .upright .under.foot {
    inset: 0 0 0 calc(-1 * var(--foot));
  }
  .shelf[data-edge='right'] .under.foot {
    inset: 0 calc(-1 * var(--foot)) 0 0;
  }

  .shelf.settled {
    transition:
      left 0.3s var(--ease-out),
      width 0.3s var(--ease-out);
  }
  .shelf.upright.settled {
    transition:
      top 0.3s var(--ease-out),
      height 0.3s var(--ease-out);
  }

  /* A Windows contrast theme replaces colours and drops shadows. The shelf's glass is a picture, so it becomes a plain pill of the theme's own
     background with a ring, in every one of the three shapes. */
  @media (forced-colors: active) {
    .shelf,
    .shelf.solid {
      background-image: none;
      background-color: Canvas;
      box-shadow: none;
      outline: 1px solid CanvasText;
    }
  }
</style>
