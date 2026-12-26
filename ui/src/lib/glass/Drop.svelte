<script lang="ts">
  import type { Attachment } from 'svelte/attachments';
  import { EDGES, lens, specOf } from './lens';

  // The knob of a slider, which becomes a drop of glass while it is held: it grows a little, and bends what lies behind it (the track, the tile, the
  // picture) the way a lens does. Put it inside the track, which must have `position: relative`:
  //
  //   <div class="track" ...> ... <Drop held={grip !== null} at={ratioOf(shown, min)} size={knob} /> </div>
  //
  // It is only there for the liquid glass: the caller puts it in `{#if liquid}`. A Windows contrast theme draws nothing of it.

  let {
    held,
    at,
    size = 22,
  }: {
    /** Whether the knob is held: the drop is seen only then. */
    held: boolean;
    /** Where it is on the track, 0 at the start and 1 at the end. */
    at: number;
    /** How high the track is, and so how wide the knob is: the drop is a little larger than that. */
    size?: number;
  } = $props();

  // The drop is 34 by 24 on a track of 22: the proportions of the drawing, for any size of track.
  const high = $derived(Math.round((size * 24) / 22));
  const wide = $derived(Math.round((size * 34) / 22));
  const k = $derived(high / 24);

  /** Seen: while it is held, and until it has faded (0.14 s, below). */
  let seen = $state(false);
  $effect(() => {
    if (held) {
      seen = true;
      return;
    }
    const faded = setTimeout(() => (seen = false), 200);
    return () => clearTimeout(faded);
  });

  /**
   * The lens, at the size of the drop. It lives as long as the drop does, but is put on it only while the drop is seen: the engine keeps graphics
   * memory for every filter of a page, also for one that nobody sees.
   */
  const bend: Attachment<HTMLElement> = (element) => {
    if (typeof matchMedia === 'function' && matchMedia('(forced-colors: active)').matches) return;
    const edge = EDGES.drop;
    const l = lens({ ...specOf('drop', high / 2), bevel: Math.round(edge.bevel * k), shift: edge.shift * k });
    l.size(wide, high);
    $effect(() => {
      if (seen) element.style.backdropFilter = `url(#${l.id})`;
      else element.style.removeProperty('backdrop-filter');
    });
    return () => {
      element.style.removeProperty('backdrop-filter');
      l.release();
    };
  };
</script>

<i
  class={['drop', { held }]}
  aria-hidden="true"
  style:left="calc({size / 2}px + (100% - {size}px) * {Math.min(1, Math.max(0, at))})"
  style:width="{wide}px"
  style:height="{high}px"
  style:margin="{-high / 2}px 0 0 {-wide / 2}px"
  style:border-radius="{high / 2}px"
  {@attach bend}
></i>

<style>
  .drop {
    position: absolute;
    z-index: 3;
    top: 50%;
    opacity: 0;
    transform: scale(0.6);
    transition:
      transform 0.32s cubic-bezier(0.3, 1.6, 0.5, 1),
      opacity 0.14s;
    pointer-events: none;
    /* The body and the light of the drop come from the tokens of the scheme (`liquid.css`); a drop on a page that has none is a plain clear one. */
    background: var(--drop-body, none);
    box-shadow:
      var(
        --drop,
        0 2px 8px rgb(0 0 0 / 0.28),
        0 0 0 0.5px rgb(0 0 0 / 0.18),
        inset 0 1.5px 2px -0.5px rgb(255 255 255 / 0.95),
        inset 0 -1.5px 2px -0.5px rgb(255 255 255 / 0.6),
        inset 0 0 6px rgb(255 255 255 / 0.35)
      );
  }
  .drop.held {
    opacity: 1;
    transform: scale(1.25, 1.3);
  }
  @media (forced-colors: active) {
    .drop {
      display: none;
    }
  }
</style>
