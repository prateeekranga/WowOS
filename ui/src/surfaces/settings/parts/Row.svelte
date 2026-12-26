<script lang="ts">
  import type { Snippet } from 'svelte';
  import { noteOf, placeOf, whyOff } from '../../../lib/settings/places';
  import { shell } from '../../../lib/state.svelte';
  import { t, type StringKey } from '../../../lib/strings';
  import { noteId, rowId } from './at';

  // One row of a card: its words on the left (a title, and a note under it), its control on the right. `wide` puts the control below the
  // words over the whole width, for a control that needs room (picture cards, a list).
  //
  //   <Row at="windows.transparency"><span class="value">On</span></Row>
  //
  // `at` names the row in the index (`lib/settings/places`), which gives the title and the note; the row carries `data-at` so that a link into
  // Settings can scroll to it. The controls that go with a setting (`Toggle`, `Segments`, `Slide`, `OpenButton`) are rows themselves: use `Row`
  // for a control of another kind. A line that is no row of the index, such as a key and what it does, gives `title` instead of `at`.
  // `instead` stands in the place of the note, for a row that asks something while it is waiting for an answer (the taskbar's trial).
  //
  // A row whose place says `off` is dimmed while another setting makes it useless: the words under the title then say why, and the control
  // is switched off (a disabled `fieldset` does it for every control inside, whatever the control is).

  let {
    at,
    title,
    wide = false,
    instead,
    children,
  }: {
    at?: string;
    title?: StringKey;
    wide?: boolean;
    instead?: Snippet;
    children: Snippet;
  } = $props();

  const place = $derived(at === undefined ? undefined : placeOf(at));
  const text = $derived(place?.title ?? title);
  const note = $derived(place ? noteOf(place, shell.s) : undefined);
  const off = $derived(place ? whyOff(place, shell.s) !== undefined : false);
</script>

{#if text}
  <div class={['row', { wide, off }]} data-at={at}>
    <div class="words">
      <span class="title" id={at ? rowId(at) : undefined}>{t(text)}</span>
      {#if instead}
        {@render instead()}
      {:else if note}
        <span class="note" id={at ? noteId(at) : undefined}>{t(note)}</span>
      {/if}
    </div>
    {#if place?.off}
      <fieldset class="dimmable" role="none" disabled={off}>{@render children()}</fieldset>
    {:else}
      {@render children()}
    {/if}
  </div>
{/if}

<style>
  .row {
    /* A stacking context of its own, so that the mark below (which a link to this row lights, see `lib/settings/reveal.ts`) stands behind
       the row's words and controls and in front of the card. */
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 46px;
    padding: 8px 14px;
  }
  .row::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    background: var(--accent);
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.5s ease;
  }
  .row:global([data-lit])::before {
    opacity: 0.18;
  }
  /* The card has rounded corners and the mark must not square them off. */
  .row:first-child::before {
    border-radius: 10px 10px 0 0;
  }
  .row:last-child::before {
    border-radius: 0 0 10px 10px;
  }
  .row:only-child::before {
    border-radius: 10px;
  }
  .words {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .note {
    font-size: 12px;
    line-height: 1.35;
    color: var(--fg-dim);
  }

  /* The frame of a row that can be dimmed is only the switch that disables what is inside: it has a border, a padding and a width of its own. */
  .dimmable {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    max-width: 100%;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .dimmable:disabled {
    opacity: 0.45;
  }
  .off .title {
    color: var(--fg-dim);
  }

  /* The control below the words, over the whole width. */
  .wide {
    flex-wrap: wrap;
  }
  .wide .words {
    flex: 1 1 100%;
  }
  .wide > :global(:not(.words)) {
    flex: 1 1 100%;
    min-width: 0;
  }

  /* A window made narrower, or a page zoomed in (which narrows what it has to draw in): a row lets its control drop below its words. */
  @media (max-width: 620px) {
    .row {
      flex-wrap: wrap;
    }
    .words {
      flex: 1 1 14em;
    }
  }

  /* A contrast theme replaces the fill, so the lit row is drawn as an outline. */
  @media (forced-colors: active) {
    .dimmable:disabled {
      opacity: 1;
      color: GrayText;
    }
    .row::before {
      display: none;
    }
    .row:global([data-lit]) {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
  }
</style>
