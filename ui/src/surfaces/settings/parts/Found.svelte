<script lang="ts">
  import { pointerMoved } from '../../../lib/search/selection';
  import type { Found } from '../../../lib/settings/find';
  import { PAGES } from '../../../lib/settings/pages';
  import { t } from '../../../lib/strings';
  import Glyph from '../../../lib/ui/Glyph.svelte';

  // What the find field found, in the place of the page: one line for each row, with the page it is on, best first. The keyboard stays in
  // the field (the arrow keys choose, Enter opens), so a line is no tab stop; a click opens it.
  //
  //   <Found {found} {chosen} onpoint={(i) => (pick = ...)} onopen={(name) => show(name)} />

  let {
    found,
    chosen,
    onpoint,
    onopen,
  }: {
    found: readonly Found[];
    /** The position of the line the arrow keys have chosen. */
    chosen: number;
    /** The pointer has moved over the line at this position. */
    onpoint: (index: number) => void;
    onopen: (name: string) => void;
  } = $props();

  let list = $state<HTMLElement>();
  /** Where the pointer was last seen: a list that changes under a pointer at rest must not take the choice from the keys (`pointerMoved`). */
  let last: { x: number; y: number } | null = null;

  const pageOf = (id: string) => PAGES.find((page) => page.id === id)!;

  // The chosen line stays in view while the arrow keys go through a list longer than the window.
  $effect(() => {
    void chosen;
    list?.querySelector(`#found-${chosen}`)?.scrollIntoView({ block: 'nearest' });
  });
</script>

{#if found.length > 0}
  <div class="results" id="found" role="listbox" aria-label={t('search.results')} bind:this={list}>
    {#each found as one, i (one.name)}
      <!-- A click is the pointer's way to open a line; the keyboard has the field, which names this line as its active one. -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class={['result', { chosen: i === chosen }]}
        id="found-{i}"
        role="option"
        tabindex="-1"
        aria-selected={i === chosen}
        aria-label={t('settings.find.where', { title: t(one.place.title), page: t(pageOf(one.place.page).label) })}
        data-found={one.name}
        onpointermove={(e) => {
          if (pointerMoved(last, e.clientX, e.clientY)) onpoint(i);
          last = { x: e.clientX, y: e.clientY };
        }}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => onopen(one.name)}
      >
        <span class="badge" aria-hidden="true"><Glyph name={pageOf(one.place.page).glyph} size={13} /></span>
        <span class="words" aria-hidden="true">
          <span class="title">{t(one.place.title)}</span>
          <span class="where">{t(pageOf(one.place.page).label)}</span>
        </span>
      </div>
    {/each}
  </div>
{:else}
  <p class="nothing">{t('settings.find.nothing')}</p>
{/if}

<style>
  .results {
    border-radius: 10px;
    background: var(--card);
    box-shadow: 0 0 0 0.5px var(--card-edge);
    padding: 4px;
  }
  .result {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
    padding: 5px 10px;
    border-radius: 7px;
  }
  .result:hover {
    background: var(--hover);
  }
  .result.chosen {
    background: var(--accent);
    color: var(--accent-fg);
  }
  .badge {
    flex: none;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: 6px;
    color: #fff;
    background: linear-gradient(#8e98ab, #646d80);
  }
  /* The glyph follows the text on the accent: black on a pale one. */
  .result.chosen .badge {
    color: var(--accent-fg);
    background: color-mix(in srgb, var(--accent-fg) 22%, transparent);
  }
  .words {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .title {
    overflow-wrap: anywhere;
  }
  .where {
    font-size: 12px;
    color: var(--fg-dim);
  }
  /* On the accent the dim colour could be too faint: the page keeps the text colour and is told apart by its size. */
  .result.chosen .where {
    color: inherit;
  }
  .nothing {
    margin: 0 4px;
    line-height: 1.45;
    color: var(--fg-dim);
  }

  @media (forced-colors: active) {
    .results {
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
    .result:hover {
      outline: 1px solid Highlight;
      outline-offset: -1px;
    }
    .result.chosen {
      forced-color-adjust: none;
      background: Highlight;
      color: HighlightText;
    }
    .badge {
      background-image: none;
      background-color: ButtonFace;
      color: ButtonText;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .result.chosen .badge {
      background: transparent;
      color: HighlightText;
      outline-color: HighlightText;
    }
    .result.chosen .where {
      color: HighlightText;
    }
  }
</style>
