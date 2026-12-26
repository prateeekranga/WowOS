<script lang="ts">
  import { BARE_MARK_RING, ringFor } from '../../lib/dock/marks';
  import type { DockMark, DockPosition, MarkColour, Scheme } from '../../lib/types';

  // What stands under the icon of an app that is open: a dot, a dash, or a dot for each of its windows (up to three). It lies in the slot of the icon, in
  // the shelf's lower padding, and is turned for a dock at the side. The dock draws it, and so does the sample on the page of Settings.
  //
  // Every mark has a fine ring of the opposite shade, so that it is seen over a clear shelf (`--mark-ring`, which is none where the glass has a tint that
  // holds the mark, `app.css`). The colour of the mark is the text colour, or the accent in force; the accent has no shade that is the opposite, so its ring
  // is stronger and of its own (`marks.ts`). With no shelf (an ancestor says `data-shelf="none"`) the ring is always there, wider and nearly whole, and the
  // mark is whole itself: it is seen on any ground, also where the picture changes from light to dark under it (`BARE_MARK_RING`).

  let {
    kind,
    count,
    on,
    colour = 'auto',
    edge,
    scheme,
  }: {
    kind: DockMark;
    /** How many dots or dashes: one, or one for each window with the kind `windows`. */
    count: number;
    /** The app is open and the mark is not being hidden (an icon that is held has none). */
    on: boolean;
    colour?: MarkColour;
    edge: DockPosition;
    scheme: Scheme;
  } = $props();

  /** The number drawn while it fades out is the last one that there was, so that three dots do not turn into one on their way. */
  let drawn = $state(1);
  $effect(() => {
    if (count > 0) drawn = count;
  });
</script>

<span
  class={['marks', kind, colour, { on }]}
  data-edge={edge}
  style:--ring={ringFor(colour, scheme)}
  style:--ring-bare={BARE_MARK_RING[colour][scheme]}
  aria-hidden="true"
>
  {#each { length: kind === 'windows' ? drawn : 1 } as _, i (i)}<i></i>{/each}
</span>

<style>
  .marks {
    position: absolute;
    left: 50%;
    bottom: calc(2.5px - var(--pad-bottom));
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 3px;
    opacity: 0;
    transform: translateX(-50%) scale(0.4);
    transition:
      opacity 0.2s var(--ease-out),
      transform 0.2s var(--ease-out);
    pointer-events: none;
  }
  .marks.on {
    opacity: 0.82;
    transform: translateX(-50%);
  }
  i {
    display: block;
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: var(--fg);
    /* The fine ring of a mark on clear glass (empty where there is none). */
    box-shadow: 0 0 0 1px var(--ring);
  }
  .accent i {
    background: var(--accent);
  }
  /* No shelf: a wider ring and a mark that is whole, a little farther apart where there are several. */
  @media not (forced-colors: active) {
    :global([data-shelf='none']) .marks {
      gap: 5px;
    }
    :global([data-shelf='none']) .marks.on {
      opacity: 1;
    }
    :global([data-shelf='none']) .marks i {
      box-shadow: 0 0 0 1.5px var(--ring-bare);
    }
  }
  /* A dash is as long as a part of the icon and as thick as a dot. */
  .dash i {
    width: clamp(8px, calc(var(--tile) * 0.3), 22px);
    height: 3px;
    border-radius: 1.5px;
  }

  /* At the side of the screen the dock stands and its marks stand with it, in the padding beside the icons that is toward the edge. */
  .marks[data-edge='left'],
  .marks[data-edge='right'] {
    top: 50%;
    bottom: auto;
    flex-direction: column;
    transform: translateY(-50%) scale(0.4);
  }
  .marks[data-edge='left'] {
    left: calc(2.5px - var(--pad-bottom));
  }
  .marks[data-edge='right'] {
    left: auto;
    right: calc(2.5px - var(--pad-bottom));
  }
  .marks.on[data-edge='left'],
  .marks.on[data-edge='right'] {
    transform: translateY(-50%);
  }
  .dash[data-edge='left'] i,
  .dash[data-edge='right'] i {
    width: 3px;
    height: clamp(8px, calc(var(--tile) * 0.3), 22px);
  }

  /* A Windows contrast theme draws the mark in its own text colour; whether it shows is the opacity above, which is left alone. */
  @media (forced-colors: active) {
    i,
    .accent i {
      background: CanvasText;
      box-shadow: none;
    }
  }
</style>
