<script module lang="ts">
  import { MediaQuery } from 'svelte/reactivity';
  import { warm } from './lens';

  // The first canvas of a page is slow, and the first panel that is opened must not be the one that waits for it: it is made when the page is idle.
  if (typeof requestIdleCallback === 'function') requestIdleCallback(warm, { timeout: 3000 });

  // One question to the browser for all the sheets of the page, asked when the first one is there: a page has a dozen, and each would ask for itself.
  let forcedColors: MediaQuery | undefined;
  const forced = () => (forcedColors ??= new MediaQuery('(forced-colors: active)'));
</script>

<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { still } from '../taste.svelte';
  import type { Pane } from '../types';
  import { follow, type Follow } from './follow';
  import { EDGES, lens, specOf, type EdgeName, type Lens } from './lens';
  import { followMoves } from './moves';
  import { radiusOf } from './piece';
  import { rimOf, rimStyle, scaleOf } from './rim';
  import { tintCss, tintOf, type Surface } from './steps';
  import { bandOf } from './strip';

  // One sheet of liquid glass behind the contents of a surface: the picture, bent along the edge; the tint; the light on the rim; and a lamp on the
  // rim that follows the pointer. It is the first child of the surface's root element, which must have `position` and `isolation: isolate` (the sheet
  // lies at `z-index: -1`, under everything that is drawn above it), and its corners are the root's (`border-radius`) or `radius`: never rounder than
  // half its shorter side, and the lens is made for 64 pixels at most (`MAX_RADIUS`; a pill or a circle is cut by the clip, which is exact).
  //
  // Nothing is drawn where there is no liquid glass: frosted glass, solid glass, no picture (the surface then draws its solid colour, as it does
  // today), and a Windows contrast theme.
  //
  //   <Liquid {pane} surface="panel" image={backdrop} />                                a panel: the picture fills the box
  //   <Liquid {pane} surface="panel" image={now} high={420} before={old} beforeHigh={300} />   while it grows, the one before lies under it
  //   <Liquid {pane} surface="bar" image={strip} />                                     only its lower edge is an edge of glass
  //   <Liquid {pane} surface="panel" image={window} frame={{ width, height }} at={{ x: 28, y: 28 }} />
  //       Search: the picture is that of the whole window, and the box stands in the same place in it, which is told and not measured
  //   <Liquid {pane} surface="shelf" image={window} frame manual bind:this={sheet} />
  //       the dock: the picture is the whole window (`frame` alone is the size of the page, `frame={{ width, height }}` is another), and the sheet is told
  //       where it lies in it, from the frame loop that moves the shelf: sheet.size(length, 64); sheet.place(left, top).
  //       When the shelf, or what carries it, can be moved by a CSS transition, call sheet.measure() after the style is written instead (one layout):
  //       the numbers of `size` and `place` are those of the end of the transition, and would show for the one frame in which it starts. A transition
  //       that is running is followed by the sheet itself, on every frame.

  interface Props {
    pane: Pane;
    /** Which tint and which edge: the menu bar, the shelf of the dock, or anything that opens. */
    surface: Surface;
    /** The kind of edge, if it is not the one of the surface (`menu` for the menus, which are less deep than a panel). */
    edge?: EdgeName;
    /** The picture the core cut for it, as an address; null for none. */
    image: string | null;
    /** How high the picture was cut for, in pixels, when it is not as high as the sheet (a panel that has grown since). Null: as high. */
    high?: number | null;
    /** The same for its width (a panel of another look, which is wider since). Null: as wide. */
    wide?: number | null;
    /** The picture of the box before this one, which lies under it until the new one is there. */
    before?: string | null;
    beforeHigh?: number | null;
    beforeWide?: number | null;
    /** The radius of the corners in pixels. Default: that of the parent. */
    radius?: number;
    /**
     * The picture is that of a whole window, and the sheet lies in it somewhere (see `place`), as the shelf of the dock does. `true` for a window that is
     * as large as the page, or its size in pixels. The sheet finds where it lies when it is resized, when the window is, and while a transition runs.
     */
    frame?: { width: number; height: number } | true | null;
    /**
     * Where the sheet lies in the picture of its window, when that is known and does not change (Search: the box stands in the same place in its window
     * whatever its entrance does). It is then not measured, which would count the transform of the entrance.
     */
    at?: { x: number; y: number } | null;
    /** The sheet draws the lift of the surface (`--lift`). A surface that clips its contents draws it itself, outside the clip. */
    shadow?: boolean;
    /** The size and place are set by hand (`size`, `place`, `measure`), from a frame loop, and not followed from the element but in a transition. */
    manual?: boolean;
    /** How much the picture is bent, 0 to 1. */
    strength?: number;
    /** The light on the rim follows the pointer. */
    follows?: boolean;
  }

  let {
    pane,
    surface,
    edge,
    image,
    high = null,
    wide = null,
    before = null,
    beforeHigh = null,
    beforeWide = null,
    radius,
    frame = null,
    at = null,
    shadow = true,
    manual = false,
    strength = 1,
    follows = true,
  }: Props = $props();

  /** The bar is a strip that reaches the edges of its window: only its lower edge is an edge of glass, so the lens is wider than the strip. */
  const BLEED = 40;

  const tint = $derived(tintOf(pane, surface));
  const active = $derived(pane.material === 'liquid' && pane.step !== 'solid' && image !== null && tint !== null && !forced().current);
  const kind = $derived<EdgeName>(edge ?? surface);
  const bleed = $derived(kind === 'bar' ? BLEED : 0);
  /** The height of a bar's strip, in pixels: only its lowest part is bent (`bandOf`), the rest is the plain picture. */
  let stripHeight = $state(0);
  const band = $derived(kind === 'bar' ? bandOf(stripHeight) : null);
  /** Where the sheet lies in the picture of its window, when it is told (only for a sheet that has a `frame`). */
  const fixed = $derived(frame ? at : null);

  let root = $state<HTMLDivElement>();
  let bent = $state<HTMLDivElement>();
  let pic = $state<HTMLDivElement>();
  let rim = $state<HTMLDivElement>();
  let lampEl = $state<HTMLElement>();
  /** The radius that was last measured from the parent, for a sheet that was given none. */
  let measured = $state(0);
  /** Half the shorter side of the sheet: a corner is not rounder than that, whatever the style says (a pill has exactly this). */
  let half = $state(Number.POSITIVE_INFINITY);
  const r = $derived(kind === 'bar' ? 0 : Math.min(radius ?? measured, half));

  let current: Lens | null = null;
  let width = 0;
  let height = 0;
  let follower: Follow | null = null;
  /** The lens that `ready` gave up waiting for. It is not put on later. */
  let givenUp: Lens | null = null;

  const lensSize = (w: number, h: number): [number, number] => (kind === 'bar' ? [w + 2 * bleed, bandOf(h).reach] : [w, h]);

  /** The size of the sheet is another one: the lens is told, and nothing else is done. */
  export function size(w: number, h: number): void {
    width = w;
    height = h;
    if (w > 0 && h > 0) {
      const next = Math.round(Math.min(w, h)) / 2;
      if (next !== untrack(() => half)) half = next;
      if (Math.round(h) !== untrack(() => stripHeight)) stripHeight = Math.round(h);
    }
    current?.size(...lensSize(w, h));
    follower?.dirty();
  }

  /** Where the sheet lies in the picture of the window (`frame`): its top left, in pixels. */
  export function place(x: number, y: number): void {
    if (pic) pic.style.backgroundPosition = `${-x}px ${-y}px`;
    follower?.dirty();
  }

  /**
   * Reads size and place from the element, for a sheet that is set by hand but moved by a transition: one layout, so call it after the style writes.
   * A sheet in a window is measured as it is seen on the page (no scale above it, which the picture of the window could not follow either).
   */
  export function measure(): void {
    if (!root) return;
    if (!frame || fixed) {
      size(root.offsetWidth, root.offsetHeight);
      if (fixed) place(fixed.x, fixed.y);
      return;
    }
    const box = root.getBoundingClientRect();
    size(box.width, box.height);
    place(box.left, box.top);
  }

  /**
   * Resolves when the sheet is there with its lens (true), or after `ms` without it (false: it is drawn with the picture unbent, and stays so while it
   * is open: the bend does not come in later). A panel is shown when this has answered. A sheet that nobody asks is bent as soon as its lens is ready.
   */
  export async function ready(ms = 100): Promise<boolean> {
    await tick();
    const asked = current;
    if (!asked) return false;
    const there = await asked.within(ms);
    // A surface that was shown without its lens keeps the unbent picture while it is open: a bend that came in under the eyes of the person would be a jump.
    if (!there) givenUp = asked;
    return there;
  }

  function take(kindNow: EdgeName, radiusNow: number) {
    current?.release();
    const next = lens(specOf(kindNow, radiusNow));
    current = next;
    next.strength(strength);
    if (width > 0) next.size(...lensSize(width, height));
    void next.ready.then(() => {
      if (current === next && next !== givenUp && bent) bent.style.filter = `url(#${next.id})`;
    });
  }

  // The corners of the parent, for a sheet that was given no radius. Read again when the size changes, because a radius can depend on it. In steps of
  // half a pixel, so that the rounding of a display at 125 % does not take another lens.
  function readRadius() {
    if (!root) return;
    const value = Math.round(radiusOf(root, width, height) * 2) / 2;
    if (value !== measured) measured = value;
  }

  // The lens: taken when the sheet is there, taken again for another radius or kind of edge, given back when it goes. The size and corners are read
  // first, so that the lens is made once for the corners that the sheet has.
  $effect(() => {
    if (!active || !root || !bent) return;
    untrack(() => {
      if (width === 0) size(root!.offsetWidth, root!.offsetHeight);
      if (radius === undefined) readRadius();
    });
    const kindNow = kind;
    const radiusNow = r;
    untrack(() => take(kindNow, radiusNow));
    return () => {
      current?.release();
      current = null;
    };
  });

  $effect(() => {
    current?.strength(strength);
  });

  // Its size, followed from the element unless it is set by hand.
  $effect(() => {
    if (!active || !root || manual) return;
    const watch = new ResizeObserver((entries) => {
      const box = entries[entries.length - 1]?.borderBoxSize[0];
      if (!box) return;
      size(box.inlineSize, box.blockSize);
      if (radius === undefined) readRadius();
      if (fixed) place(fixed.x, fixed.y);
      else if (frame) {
        const spot = root!.getBoundingClientRect();
        place(spot.left, spot.top);
      }
    });
    watch.observe(root);
    if (radius === undefined) untrack(readRadius);
    return () => watch.disconnect();
  });

  // A sheet that lies in the picture of a window, or is set by hand, is moved by the transitions of what carries it (see `moves.ts`); a window that is
  // resized moves it as well.
  $effect(() => {
    if (!active || !root || !(manual || frame)) return;
    measure();
    // A sheet whose place is given has nothing to follow, and nothing moves it.
    if (fixed) return;
    const stop = followMoves(root, measure);
    addEventListener('resize', measure);
    return () => {
      stop();
      removeEventListener('resize', measure);
    };
  });

  // The light along the rim: a picture made for the scale of the display, so that it is sharp on it. A change of the scale that comes with a resize is
  // heard (the setting of Windows); a window that goes to another display and keeps its size in CSS pixels is not, and keeps the picture until it is resized.
  let scale = $state(scaleOf(typeof devicePixelRatio === 'number' ? devicePixelRatio : 1));
  $effect(() => {
    if (!active || !rim || kind === 'bar') return;
    const again = () => {
      const now = scaleOf(devicePixelRatio);
      if (now !== scale) scale = now;
    };
    addEventListener('resize', again);
    Object.assign(rim.style, rimStyle(rimOf(r, EDGES[kind].bevel, pane.scheme, scale, half), half));
    return () => removeEventListener('resize', again);
  });

  // The lamp on the rim that follows the pointer (off with fewer animations: `follow` asks `still()` of the page's taste at every move). The bar has
  // none, and then nothing listens for the pointer on its account.
  $effect(() => {
    if (!active || !root || !lampEl || !follows || kind === 'bar') return;
    const f = follow(root, lampEl, document, still);
    follower = f;
    return () => {
      f.stop();
      follower = null;
    };
  });

  const pictures = $derived(
    [image, before]
      .filter((url): url is string => !!url)
      .map((url) => `url("${url}")`)
      .join(', '),
  );
  const sizes = $derived.by(() => {
    // The lowest part of a bar's strip is a window on the picture, which is as high as the strip.
    if (kind === 'bar') return `100% ${stripHeight}px`;
    if (frame) return frame === true ? '100vw 100vh' : `${frame.width}px ${frame.height}px`;
    return [
      [wide, high],
      [beforeWide, beforeHigh],
    ]
      .slice(0, before ? 2 : 1)
      .map(([w, h]) => `${w === null ? '100%' : `${w}px`} ${h === null ? '100%' : `${h}px`}`)
      .join(', ');
  });

  if (import.meta.env?.DEV) {
    $effect(() => {
      const parent = root?.parentElement;
      if (active && parent && getComputedStyle(parent).isolation !== 'isolate') {
        console.warn('Liquid: its parent needs `isolation: isolate`, or the glass lies behind the page');
      }
    });
  }
</script>

{#if active && tint}
  <div
    class={['liquid', { lifts: shadow }]}
    bind:this={root}
    data-edge={kind}
    aria-hidden="true"
    style:--tint={tintCss(tint)}
    style:--bleed="{bleed}px"
    style:--shown={band ? `${band.shown}px` : null}
    style:--reach={band ? `${band.reach}px` : null}
    style:border-radius={radius === undefined ? 'inherit' : `${radius}px`}
  >
    {#if band}
      <!-- The strip of a bar is the plain picture, and only its lowest part is bent, over it. -->
      <div class="plain" style:background-image={pictures}></div>
    {/if}
    <div class="clip">
      <div class={['bent', { moving: manual || (!!frame && !fixed) }]} bind:this={bent}>
        <div class="pic" bind:this={pic} style:background-image={pictures} style:background-size={sizes}></div>
      </div>
    </div>
    <div class="tint"></div>
    <div class="rim" bind:this={rim}></div>
    <div class="glow"><i bind:this={lampEl}></i></div>
  </div>
{/if}

<style>
  .liquid {
    position: absolute;
    inset: 0;
    z-index: -1;
    pointer-events: none;
  }
  .liquid.lifts {
    box-shadow: var(--lift, none);
  }
  .liquid[data-edge='bar'] {
    border-radius: 0;
    box-shadow: none;
  }
  .clip,
  .tint,
  .rim,
  .glow {
    position: absolute;
    inset: 0;
    border-radius: inherit;
  }
  .clip {
    overflow: hidden;
  }
  /* The picture and its filter are alone in an element that has nothing else in it: what is drawn above the glass is never bent again. It has no layer
     of its own. A filter on a layer is drawn again by the compositor with every frame of the page (a clock that ticks, a lamp that moves: five times
     the work, measured), and a layer of a bar that reaches out of the window drew its top rows darker. Only a sheet that is moved by the frame has one,
     the shelf of the dock. */
  .bent {
    position: absolute;
    inset: calc(-1 * var(--bleed)) calc(-1 * var(--bleed)) 0;
  }
  .bent.moving {
    will-change: transform;
  }
  .pic {
    position: absolute;
    inset: var(--bleed) var(--bleed) 0;
    background-repeat: no-repeat;
    background-position: 0 0;
  }
  /* A bar: the strip is the plain picture (`.plain`), and the bent one lies over its lowest `--shown` pixels only. Its lens is `--reach` high: the part that is
     shown, and above it the picture that the bend takes from and the upper edge of the lens, which `.clip` cuts off. */
  .plain {
    position: absolute;
    inset: 0;
    background-repeat: no-repeat;
    background-size: 100% 100%;
  }
  .liquid[data-edge='bar'] .clip {
    inset: auto 0 0;
    height: var(--shown);
  }
  .liquid[data-edge='bar'] .bent {
    inset: auto calc(-1 * var(--bleed)) 0;
    height: var(--reach);
  }
  .liquid[data-edge='bar'] .pic {
    inset: 0 var(--bleed);
    background-position: 0 100%;
  }
  .tint {
    background: var(--tint);
  }
  /* The light along the bar's lower edge, a row of pixels per step, 0.32 at the edge to 0.01 seven rows up. It is hard bands
     (each alpha below is the sum of the bands from the edge up to it) and not a gradient: a gradient is dithered, and when the
     clock ticked it came out one level different somewhere else in the bar, so more than the clock's pixels were painted. */
  .liquid[data-edge='bar'] .rim {
    background: none;
    box-shadow:
      inset 0 -1px 0 0 rgb(255 255 255 / 0.1605),
      inset 0 -2px 0 0 rgb(255 255 255 / 0.1099),
      inset 0 -3px 0 0 rgb(255 255 255 / 0.0215),
      inset 0 -4px 0 0 rgb(255 255 255 / 0.0211),
      inset 0 -5px 0 0 rgb(255 255 255 / 0.0206),
      inset 0 -6px 0 0 rgb(255 255 255 / 0.0202),
      inset 0 -7px 0 0 rgb(255 255 255 / 0.01);
  }
  /* The light that follows the pointer is only a ring along the rim: none falls on the glass itself, where text would lose contrast. */
  .glow {
    padding: 1.5px;
    opacity: 0;
    transition: opacity 0.25s;
    mask:
      linear-gradient(#000 0 0) exclude,
      linear-gradient(#000 0 0) content-box;
  }
  .liquid[data-edge='bar'] .glow {
    display: none;
  }
  /* `follow` puts the attribute on, from the page, which the compiler cannot see. */
  .liquid:global([data-lit]) .glow {
    opacity: 1;
  }
  .glow i {
    position: absolute;
    left: -130px;
    top: -130px;
    width: 260px;
    height: 260px;
    background: radial-gradient(circle closest-side, rgb(255 255 255 / 0.95), transparent 75%);
    will-change: transform;
  }
  @media (forced-colors: active) {
    .liquid {
      display: none;
    }
  }
</style>
