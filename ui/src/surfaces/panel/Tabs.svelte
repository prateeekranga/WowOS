<script lang="ts">
  import { piece } from '../../lib/glass/piece';
  import type { Hub } from '../../lib/hub-state.svelte';
  import { radioAfter } from '../../lib/roving';
  import { t } from '../../lib/strings';
  import Glyph from '../../lib/ui/Glyph.svelte';

  // What stands above the pages of the Control Hub while the day is a tab in it (`hub.today`): the two tabs, Controls and Today, and beside them the way
  // to the hub's page in Settings. A tab list with one stop for Tab, the tab of the page that shows; the left and the right arrow go to the other and turn
  // the page at once, as nothing has to be fetched for it. What a turn does besides is `show` in `lib/hub-state.svelte.ts`.

  /** `liquid`: the glass is liquid, and the mark under the chosen tab is a piece of it. */
  let { hub, liquid }: { hub: Hub; liquid: boolean } = $props();

  const tabs = [
    { page: 'main', name: t('hub.controls') },
    { page: 'today', name: t('status.today') },
  ] as const;
  const at = $derived(hub.page === 'today' ? 1 : 0);
  const buttons: HTMLElement[] = $state([]);

  function onKey(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    // Up and down are not for tabs that stand side by side: they scroll the page below.
    const beside = e.key === 'ArrowLeft' || e.key === 'ArrowRight' ? radioAfter(e.key, at, tabs.length) : null;
    const next = e.key === 'Home' ? 0 : e.key === 'End' ? tabs.length - 1 : beside;
    if (next === null) return;
    e.preventDefault();
    hub.show(tabs[next]!.page);
    buttons[next]?.focus({ preventScroll: true });
  }
</script>

<div class="tabs">
  <div class="choice" role="tablist" aria-label={t('hub.pages')} tabindex="-1" onkeydown={onKey} style:--at={at}>
    <span class="thumb" aria-hidden="true" {@attach liquid ? piece() : undefined}></span>
    {#each tabs as tab, i (tab.page)}
      <button
        class="tab"
        role="tab"
        id="hub-tab-{tab.page}"
        aria-selected={i === at}
        aria-controls={i === at ? 'hub-page' : undefined}
        tabindex={i === at ? 0 : -1}
        bind:this={buttons[i]}
        onclick={() => hub.show(tab.page)}>{tab.name}</button
      >
    {/each}
  </div>
  <button class="settings" aria-label={t('hub.settings')} title={t('hub.settings')} onclick={() => hub.act('settings:hub')}><Glyph name="gear" /></button>
</div>

<style>
  /* The page below begins with the padding of the look, which is also what is above and beside this. */
  .tabs {
    flex: none;
    display: flex;
    gap: 6px;
    padding: var(--look-padding) var(--look-padding) 0;
    --corner: 15px;
  }
  /* As round as the tiles of the look are. */
  :global([data-look='list']) .tabs,
  :global([data-look='board']) .tabs {
    --corner: 8px;
  }

  /* The track is a hairline and has no fill: the name of the tab that is not chosen is dim text, which the panel itself bears over any wallpaper and
     a darker or lighter ground would not (`app.contrast.test.ts` holds it on the panel and on a tile). The mark under the chosen one is a tile, like
     those below. */
  .choice {
    position: relative;
    flex: 1;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    height: 30px;
    padding: 2px;
    border-radius: var(--corner);
    box-shadow: inset 0 0 0 0.5px var(--separator);
  }
  .choice:focus-visible {
    outline: none;
  }
  .thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: calc(50% - 2px);
    height: 26px;
    border-radius: calc(var(--corner) - 2px);
    background: var(--tile);
    transform: translateX(calc(var(--at) * 100%));
    transition: transform 0.22s var(--ease-out);
  }
  /* A piece of glass has its edge and its light from `liquid.css`. */
  .thumb:not([data-piece]) {
    box-shadow:
      inset 0 0 0 0.5px var(--separator),
      0 1px 3px rgb(0 0 0 / 0.12);
  }
  .tab {
    position: relative;
    min-width: 0;
    padding: 0 8px;
    border-radius: calc(var(--corner) - 2px);
    font-size: 12.5px;
    font-weight: 600;
    text-align: center;
    color: var(--fg-dim);
    overflow-x: clip;
    white-space: nowrap;
    text-overflow: ellipsis;
    transition: color 0.18s var(--ease-out);
  }
  .tab[aria-selected='true'],
  .tab:hover {
    color: var(--fg);
  }

  .settings {
    flex: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: var(--corner);
    color: var(--fg-dim);
  }
  .settings:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .settings:active {
    background: var(--press);
  }

  /* Windows contrast themes: the track and the mark were a shadow and a tint. The chosen tab is a filled one, and the keyboard ring is said again
     after the edges, which would take its place. */
  @media (forced-colors: active) {
    .choice {
      outline: var(--ring-button);
      outline-offset: -1px;
    }
    .thumb {
      forced-color-adjust: none;
      background: Highlight;
    }
    .tab[aria-selected='true'] {
      forced-color-adjust: none;
      color: HighlightText;
    }
    .settings {
      outline: var(--ring-button);
      outline-offset: -1px;
    }
    .settings:hover {
      outline: var(--ring-hot);
      outline-offset: -2px;
    }
    .tab:focus-visible,
    .settings:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
  }
</style>
