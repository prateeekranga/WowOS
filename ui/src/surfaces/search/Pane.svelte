<script lang="ts">
  import { bridge } from '../../lib/bridge';
  import type { PaneView } from '../../lib/search/pane';
  import { t } from '../../lib/strings';
  import Glyph from '../../lib/ui/Glyph.svelte';

  // The pane beside the list (Settings, Search, Look: List with a preview): what is chosen, larger, with what is known of it. It only draws
  // `PaneView` (`lib/search/pane.ts` works out what it says), and it is not asked about anything: the page hands it the view. It is a place to
  // read, not a place to act in: its buttons would only repeat what the rows and the keys already do.

  let { view, ratio }: { view: PaneView; ratio: number } = $props();

  /** The largest side of a picture of a file, CSS pixels. */
  const PICTURE = 148;
  /** What became of Windows' own picture of each file that was asked for, by its word: until it is there the picture of the kind stands in. */
  let seen = $state<Record<string, 'here' | 'none'>>({});
  const own = $derived(view.picture === null ? undefined : seen[view.picture]);
  const pictureUrl = (key: string) => bridge().iconUrl(key, Math.ceil(PICTURE * (ratio || 1)));

  function note(word: string, what: 'here' | 'none') {
    // A bound, so that a long session of choosing files does not keep a word for each of them.
    if (Object.keys(seen).length > 60) seen = {};
    seen[word] = what;
  }
</script>

<!-- Not a live region and not in the order of the list: the rows are read as they are chosen, and what the pane adds is there to be read when
     a person goes to it, and not said again for every row. -->
<div class="pane" role="region" aria-label={t('search.pane.label')}>
  <div class={['art', view.look]}>
    {#if view.look === 'sum'}
      <div class="sum tabular" dir="auto">= {view.title}</div>
    {:else}
      {#if own !== 'here'}
        {#if view.icon !== null}
          <img class="kind" src={pictureUrl(view.icon)} alt="" draggable="false" />
        {:else if view.glyph !== null}
          <span class="symbol"><Glyph name={view.glyph} size={30} /></span>
        {/if}
      {/if}
      {#if view.picture !== null && own !== 'none'}
        <!-- As large as it was made, which is in device pixels. -->
        <img
          class={['own', { here: own === 'here' }]}
          srcset="{pictureUrl(view.picture)} {ratio || 1}x"
          alt=""
          draggable="false"
          onload={() => note(view.picture!, 'here')}
          onerror={() => note(view.picture!, 'none')}
        />
      {/if}
    {/if}
  </div>

  <div class="words">
    {#if view.look !== 'sum'}
      <div class="name" dir="auto"><bdi>{view.title}</bdi></div>
    {/if}
    {#if view.subtitle !== ''}
      <div class="sub" dir="auto"><bdi>{view.subtitle}</bdi></div>
    {/if}
    {#each view.facts as fact, i (i)}
      <div class="fact">{fact}</div>
    {/each}
  </div>

  {#if view.text !== null}
    <pre class="text" dir="auto">{view.text}</pre>
  {/if}
  {#if view.windows.length > 0}
    <div class="heading">{t('search.pane.windows')}</div>
    <ul class="windows">
      {#each view.windows as title, i (i)}
        <li dir="auto"><bdi>{title}</bdi></li>
      {/each}
    </ul>
  {:else if view.closed}
    <div class="fact">{t('search.pane.windows.none')}</div>
  {/if}
  {#if view.note !== ''}
    <div class="note">{view.note}</div>
  {/if}
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    height: 100%;
    padding: 14px 16px 12px;
    overflow: hidden;
    color: var(--fg);
    border-left: 0.5px solid var(--separator);
    user-select: none;
  }

  /* One cell of exactly the room that there is: a picture of Windows is as large as it was made, and without a cell of fixed size it would be as high as it is
     and cover the name below it. */
  .art {
    flex: none;
    display: grid;
    grid-template: minmax(0, 1fr) / minmax(0, 1fr);
    place-items: center;
    height: 112px;
    min-height: 0;
  }
  .art img {
    grid-area: 1 / 1;
    max-width: 100%;
    max-height: 100%;
    min-height: 0;
    object-fit: contain;
  }
  /* The picture of the kind, which is there at once, and Windows' own picture of the file, which lies over it when it has come. */
  .art .kind {
    width: 72px;
    height: 72px;
  }
  .art .own {
    border-radius: 4px;
    filter: drop-shadow(0 1px 3px rgb(0 0 0 / 0.3));
    opacity: 0;
    transition: opacity 0.12s linear;
  }
  .art .own.here {
    opacity: 1;
  }
  .symbol {
    width: 64px;
    height: 64px;
    display: grid;
    place-items: center;
    border-radius: 16px;
    background: var(--tile);
    color: var(--fg);
  }
  .sum {
    min-width: 0;
    max-width: 100%;
    overflow-x: clip;
    text-overflow: ellipsis;
    white-space: nowrap;
    font: 500 34px/1.1 var(--font-display);
    letter-spacing: -0.01em;
  }

  .words {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    text-align: center;
  }
  .name {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
    font: 600 15px/1.25 var(--font-display);
  }
  .sub,
  .fact,
  .note,
  .heading {
    font-size: 12.5px;
    line-height: 1.35;
    color: var(--fg-dim);
  }
  .sub {
    min-width: 0;
    overflow-x: clip;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .heading {
    font-weight: 600;
    text-align: center;
  }
  .note {
    margin-top: auto;
    text-align: center;
  }
  .fact {
    text-align: center;
  }

  /* The beginning of a text, as a sheet of its own: it is as many lines as there is room for, and the rest is cut. */
  .text {
    flex: 1 1 0;
    min-height: 0;
    margin: 0;
    padding: 8px 10px;
    overflow: hidden;
    border-radius: 8px;
    background: var(--tile);
    font: 12px/1.45 ui-monospace, 'Cascadia Mono', Consolas, monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--fg);
  }

  .windows {
    flex: 0 1 auto;
    min-height: 0;
    margin: -4px 0 0;
    padding: 0;
    list-style: none;
    overflow: hidden;
  }
  .windows li {
    min-width: 0;
    overflow-x: clip;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 3px 8px;
    font-size: 12.5px;
    line-height: 1.3;
    text-align: center;
  }

  @media (forced-colors: active) {
    .pane {
      border-left-color: CanvasText;
    }
    .symbol,
    .text {
      background: Canvas;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
      color: CanvasText;
    }
    .sub,
    .fact,
    .note,
    .heading {
      color: CanvasText;
    }
  }
</style>
