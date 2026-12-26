<script lang="ts">
  import { untrack, type Snippet } from 'svelte';
  import Drop from '../glass/Drop.svelte';
  import { Grip } from '../grip.svelte';
  import {
    alongBar,
    alongUp,
    clampLevel,
    grabbedAt,
    knobAt,
    levelAfterKey,
    levelAt,
    ratioOf,
    ringFollow,
    ringPoint,
    ringPress,
    ringShare,
    type Shape,
  } from '../slider';
  import { t } from '../strings';

  // A thick slider for brightness and volume, in four shapes: the `bar` with room for a symbol at its start (the Control Hub as it was), a thin
  // `line` with a round knob, an `upright` well with a cap, and a `ring` of 270 degrees open at the bottom. Grip, pacing, echo and keys are the
  // same for all; only where a pointer puts the level, and the drawing, differ (`lib/slider.ts` has the arithmetic).

  let {
    value,
    min = 0,
    label,
    size = 22,
    shape = 'bar',
    thick,
    length = 120,
    liquid = false,
    level = $bindable(),
    onchange,
    children,
  }: {
    /** 0 to 1. */
    value: number;
    /** The lowest level, from 0 to just under 1. The track spans `min` to 1. Brightness never goes to black, so the Control Hub gives it 0.05. */
    min?: number;
    label: string;
    /**
     * The knob, in CSS pixels. `bar`: the height of the track and the width of the knob (a symbol has room in the usual one only); `line`: the knob's
     * width; `upright`: the length of the cap; `ring`: the knob's width.
     */
    size?: number;
    shape?: Shape;
    /**
     * What the track measures across, in CSS pixels. `line`: the thin rail, 4; `upright`: the well's width, 50; `ring`: the whole ring's box, 124.
     * `bar`: its height is `size`.
     */
    thick?: number;
    /** How tall an `upright` well is. */
    length?: number;
    /** The glass is liquid: while the knob is held it becomes a drop of glass. The caller reads that once, from the pane it was opened with. */
    liquid?: boolean;
    /** What the slider shows, on the scale of `value`: the level the pointer or the keys asked for until the core says the same. For a figure beside it. */
    level?: number;
    onchange: (value: number) => void;
    /** A symbol drawn at the start of a `bar`, or what stands in the middle of a `ring`. */
    children?: Snippet;
  } = $props();

  /** What each shape measures across when nothing is said. */
  const THICK: Record<Shape, number> = { bar: 22, line: 4, upright: 50, ring: 124 };
  const across = $derived(thick ?? THICK[shape]);
  /** The ring is drawn in a box of 124 whatever its size: a circle of radius 53 with a stroke of 10, and the knob on it. */
  const BOX = 124;
  const RADIUS = 53;
  /** The cap of an upright well is held in from its edges, so that its shadow shows. */
  const INSET = 3;

  let track: HTMLDivElement;
  // Who holds the knob, what is shown meanwhile and what the core is told: `grip.svelte.ts`.
  const grip = new Grip((v) => onchange(v));
  const shown = $derived(clampLevel(grip.asked ?? value, min));
  $effect.pre(() => {
    level = shown;
  });
  const ratio = $derived(ratioOf(shown, min));
  const held = $derived(grip.held);
  /** How far off the middle of the knob the pointer took it: pixels along the travel, on the ring a share of it. None when it was pressed beside the knob. */
  let off: number | null = null;
  /** Where a drag on the ring has got to, which may be a little past an end (`ringFollow`). */
  let spin = 0;

  /**
   * The level for where the pointer is. A press that lands on the knob takes it there, off its middle, and the level stays as it is; a press beside it
   * takes the middle of the knob to the pointer.
   */
  function fromPointer(e: PointerEvent, press: boolean): number {
    const r = track.getBoundingClientRect();
    if (shape === 'ring') {
      const [dx, dy] = [e.clientX - (r.left + r.width / 2), e.clientY - (r.top + r.height / 2)];
      spin = press ? ringPress(dx, dy, ratio) : ringFollow(spin, dx, dy, r.width);
      // The knob's half width, as a share of the travel, at the radius of the ring as it is drawn here.
      if (press) off = grabbedAt(spin, ratio, ringShare(size / 2, (r.width * RADIUS) / BOX));
      return levelAt(spin - (off ?? 0), min);
    }
    if (shape === 'upright') {
      // The cap is held in from the ends of the well, so that the cap's middle travels between the inset and the length less the inset.
      const [y, room] = [e.clientY - r.top, size + 2 * INSET];
      if (press) off = grabbedAt(r.height - y, knobAt(ratio, r.height, room), size / 2);
      return levelAt(alongUp(y + (off ?? 0), r.height, room), min);
    }
    const x = e.clientX - r.left;
    if (press) off = grabbedAt(x, knobAt(ratio, r.width, size), size / 2);
    return levelAt(alongBar(x - (off ?? 0), r.width, size), min);
  }

  $effect(() => {
    const said = value;
    untrack(() => grip.heard(said));
  });
  $effect(() => () => grip.end());

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    const to = fromPointer(e, true);
    track.setPointerCapture(e.pointerId);
    grip.take(e.pointerId, off === null ? to : shown, off !== null);
  }

  function move(e: PointerEvent) {
    if (grip.owns(e.pointerId)) grip.drag(e.pointerId, fromPointer(e, false));
  }

  function up(e: PointerEvent) {
    grip.drop(e.pointerId, value);
  }

  function key(e: KeyboardEvent) {
    // From what is on screen, so that a held arrow goes on from the last step and not from the core's older level.
    const next = levelAfterKey(e.key, e.shiftKey, shown, min);
    if (next === null) return;
    e.preventDefault();
    e.stopPropagation();
    grip.step(next);
  }

  /** The knob of the ring, in the drawing's own units, the middle of the box being (62, 62). */
  const knob = $derived(ringPoint(ratio, RADIUS));
  /** The drop of glass is a little larger than the knob (`Drop.svelte` keeps these proportions: 34 by 24 for a track of 22). */
  const wide = $derived(Math.round((size * 34) / 22));
  const high = $derived(Math.round((size * 24) / 22));
</script>

<div
  class={['track', shape]}
  bind:this={track}
  role="slider"
  tabindex="0"
  aria-label={label}
  aria-orientation={shape === 'upright' ? 'vertical' : undefined}
  aria-valuemin={Math.round(clampLevel(min) * 100)}
  aria-valuemax={100}
  aria-valuenow={Math.round(shown * 100)}
  aria-valuetext={t('slider.percent', { percent: Math.round(shown * 100) })}
  style:--knob="{size}px"
  style:--across="{across}px"
  style:--length="{length}px"
  style:--inset="{INSET}px"
  style:--at={ratio}
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  onlostpointercapture={up}
  onkeydown={key}
>
  {#if shape === 'ring'}
    <svg class="dial" viewBox="0 0 {BOX} {BOX}" aria-hidden="true">
      <circle class="arc" cx={BOX / 2} cy={BOX / 2} r={RADIUS} pathLength="100" />
      <!-- A dash of no length with round ends would still draw a dot. -->
      {#if ratio > 0}<circle class="level" cx={BOX / 2} cy={BOX / 2} r={RADIUS} pathLength="100" />{/if}
      <circle class="knob" cx={BOX / 2 + knob.x} cy={BOX / 2 + knob.y} r={size / 2} />
      <circle class="hole" cx={BOX / 2 + knob.x} cy={BOX / 2 + knob.y} r={size / 6} />
    </svg>
    {#if children}<span class="inside">{@render children()}</span>{/if}
    {#if liquid}
      <span
        class="holder"
        style:left="{((BOX / 2 + knob.x) * across) / BOX}px"
        style:top="{((BOX / 2 + knob.y) * across) / BOX}px"
        style:width="{wide}px"
        style:height="{high}px"
      >
        <Drop {held} at={0.5} {size} />
      </span>
    {/if}
  {:else if shape === 'upright'}
    <div class="marks">
      {#each [0, 25, 50, 75, 100] as mark (mark)}<i style:bottom="{mark}%"></i>{/each}
    </div>
    <div class="travel">
      <div class="fill"></div>
      <div class="cap"></div>
    </div>
    {#if liquid}
      <span class="holder" style:width="{wide}px" style:height="{high}px">
        <Drop {held} at={0.5} {size} />
      </span>
    {/if}
  {:else}
    <div class="fill"></div>
    {#if shape === 'line'}<span class="knob"></span>{/if}
    {#if children && shape === 'bar'}<span class="symbol">{@render children()}</span>{/if}
    {#if liquid}<Drop {held} at={ratio} {size} />{/if}
  {/if}
</div>

<style>
  /* --control-edge: a 1px ring just outside the track and the fill, invisible in the dark scheme (see Switch). */
  .track {
    position: relative;
    touch-action: none;
  }
  .bar {
    height: var(--knob);
    border-radius: calc(var(--knob) / 2);
    background: var(--well);
    box-shadow:
      inset 0 0 0 0.5px var(--separator),
      0 0 0 1px var(--control-edge);
  }
  /* The filled part ends in a round knob of the same colour. */
  .bar .fill {
    position: absolute;
    inset: 0 auto 0 0;
    width: calc(var(--knob) + (100% - var(--knob)) * var(--at));
    border-radius: inherit;
    background: #fff;
    box-shadow:
      0 0 0 0.5px rgb(0 0 0 / 0.12),
      0 1px 3px rgb(0 0 0 / 0.22),
      0 0 0 1px var(--control-edge);
  }
  .symbol {
    position: absolute;
    left: 5px;
    top: 50%;
    translate: 0 -50%;
    color: rgb(0 0 0 / 0.55);
    pointer-events: none;
  }

  /* A thin rail with a round knob. The box is as high as a finger needs, and the rail and the knob stand in the middle of it. */
  .line {
    height: calc(var(--knob) + 16px);
    /* Only the keyboard ring follows it: the ring of a rail is a rounded one, like that of the rows it stands between. */
    border-radius: 8px;
  }
  .line::before {
    content: '';
    position: absolute;
    inset: 50% 0 auto;
    height: var(--across);
    translate: 0 -50%;
    border-radius: calc(var(--across) / 2);
    background: var(--well);
    box-shadow:
      0 0 0 0.5px var(--separator),
      0 0 0 1px var(--control-edge);
  }
  .line .fill {
    position: absolute;
    left: 0;
    top: 50%;
    height: var(--across);
    translate: 0 -50%;
    width: calc(var(--knob) / 2 + (100% - var(--knob)) * var(--at));
    border-radius: calc(var(--across) / 2);
    background: var(--fg);
  }
  .line .knob {
    position: absolute;
    left: calc((100% - var(--knob)) * var(--at));
    top: 50%;
    width: var(--knob);
    height: var(--knob);
    margin-top: calc(var(--knob) / -2);
    border-radius: 50%;
    background: #fff;
    box-shadow:
      0 1px 2px rgb(0 0 0 / 0.3),
      0 0 0 0.5px rgb(0 0 0 / 0.08),
      0 0 0 1px var(--control-edge);
  }

  /* A well with a cap that slides up and down, as a fader does. The start is at the bottom. */
  .upright {
    width: var(--across);
    height: var(--length);
    border-radius: 8px;
    background: var(--well);
    box-shadow:
      inset 0 0 0 1px var(--separator),
      0 0 0 1px var(--control-edge);
  }
  .marks {
    position: absolute;
    inset: calc(var(--inset) + var(--knob) / 2) 0;
    pointer-events: none;
  }
  .marks i {
    position: absolute;
    left: 0;
    right: 0;
    height: 1px;
  }
  .marks i::before,
  .marks i::after {
    content: '';
    position: absolute;
    top: 0;
    width: 6px;
    height: 1px;
    background: var(--fg-faint);
  }
  .marks i::before {
    left: 0;
  }
  .marks i::after {
    right: 0;
  }
  /* The cap's own travel: from the lowest it goes to the highest, so that its position is a share of this box. */
  .travel {
    position: absolute;
    left: 0;
    right: 0;
    bottom: var(--inset);
    top: calc(var(--inset) + var(--knob));
    pointer-events: none;
  }
  .upright .fill {
    position: absolute;
    left: 50%;
    width: 4px;
    translate: -50% 0;
    bottom: calc(var(--knob) / 2);
    height: calc(var(--at) * 100%);
    border-radius: 2px;
    background: var(--fg);
  }
  .cap {
    position: absolute;
    left: 6px;
    right: 6px;
    bottom: calc(var(--at) * 100%);
    height: var(--knob);
    border-radius: 5px;
    background: var(--fg);
    box-shadow:
      0 1px 3px rgb(0 0 0 / 0.3),
      0 0 0 1px var(--panel-solid);
  }
  .cap::after {
    content: '';
    position: absolute;
    left: 6px;
    right: 6px;
    top: 50%;
    height: 2px;
    translate: 0 -50%;
    border-radius: 1px;
    background: var(--panel-solid);
  }

  /* A ring of 270 degrees, open at the bottom: it starts at the lower left and ends at the lower right. */
  .ring {
    width: var(--across);
    height: var(--across);
  }
  .dial {
    display: block;
    width: 100%;
    height: 100%;
    overflow: visible;
    pointer-events: none;
  }
  .dial circle {
    fill: none;
    stroke-linecap: round;
    stroke-width: 10;
    transform-origin: 50% 50%;
  }
  .arc,
  .level {
    transform: rotate(135deg);
  }
  .arc {
    stroke: var(--well);
    stroke-dasharray: 75 100;
  }
  .level {
    stroke: var(--fg);
    stroke-dasharray: calc(75 * var(--at)) 100;
  }
  /* The knob is a disc with a hole in the colour of the panel, so that it reads as a small closed ring. */
  .dial .knob {
    fill: var(--fg);
    stroke: none;
  }
  .dial .hole {
    fill: var(--panel-solid);
    stroke: none;
  }
  .inside {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    pointer-events: none;
  }

  /* The drop of glass of a held knob, for the shapes in which the knob does not travel along the x axis: a box as large as the drop itself, which is
     moved to the knob's place. */
  .holder {
    position: absolute;
    translate: -50% -50%;
    pointer-events: none;
  }
  .upright .holder {
    left: 50%;
    bottom: calc(var(--inset) + var(--knob) / 2 + var(--at) * (100% - 2 * var(--inset) - var(--knob)));
    translate: -50% 50%;
  }

  /* A Windows contrast theme drops shadows: the track gets an outline and the fill, which is the level, Highlight. */
  @media (forced-colors: active) {
    .track {
      forced-color-adjust: none;
    }
    .track:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
    .bar,
    .upright {
      background: Canvas;
      box-shadow: none;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .bar:focus-visible,
    .upright:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
    .bar .fill {
      background: Highlight;
      box-shadow: none;
    }
    .symbol {
      color: HighlightText;
    }
    .line::before {
      background: Canvas;
      box-shadow: none;
      outline: 1px solid ButtonText;
    }
    .line .fill {
      background: Highlight;
    }
    .line .knob {
      background: ButtonText;
      box-shadow: none;
    }
    .marks i::before,
    .marks i::after {
      background: ButtonText;
    }
    .upright .fill,
    .cap {
      background: Highlight;
      box-shadow: none;
    }
    .cap::after {
      background: Canvas;
    }
    .arc {
      stroke: ButtonText;
      stroke-opacity: 0.4;
    }
    .level,
    .dial .knob {
      stroke: Highlight;
    }
    .dial .knob {
      fill: Highlight;
    }
    .dial .hole {
      fill: Canvas;
    }
  }
</style>
