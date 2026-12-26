<script lang="ts">
  import { tick } from 'svelte';
  import { bridge } from '../../../lib/bridge';
  import { showAgain, watchHidden } from '../../../lib/grid/hidden';
  import type { PageProps } from '../../../lib/settings/pages';
  import { t } from '../../../lib/strings';
  import type { AppEntry } from '../../../lib/types';
  import GridPicture from '../art/GridPicture.svelte';
  import Cards from '../parts/Cards.svelte';
  import Group from '../parts/Group.svelte';
  import Row from '../parts/Row.svelte';
  import Segments from '../parts/Segments.svelte';
  import Select from '../parts/Select.svelte';
  import Toggle from '../parts/Toggle.svelte';
  import { countChoices } from '../parts/at';

  // The App Grid: how it opens, how its icons look and what is behind them. On top is the grid in small on the main display, with what is set below
  // and a line that says how many icons a page holds (`art/GridPicture.svelte`). The columns and the rows are lists, since there are more numbers than
  // segments take, and "Automatic" (the table's 0) is the first of each. The way it opens is two cards, each the grid in one of the frames. Every row is
  // always there; the last one is the apps that were hidden from the grid, each with a button that brings it back.

  let { s }: PageProps = $props();

  /** The cards are as wide and high as the display is, so that what they show is the proportion of the grid on it. */
  const display = $derived(s.displays.find((one) => one.primary) ?? s.displays[0]);
  const shape = $derived(display ? `${display.bounds.width} / ${display.bounds.height}` : '16 / 10');

  let hidden = $state.raw<AppEntry[]>([]);
  $effect(() => watchHidden((apps) => (hidden = apps)));

  let list = $state<HTMLElement>();
  /** What the screen reader is told when an app is back, which the line of that app (and its button) is gone for. */
  let said = $state('');
  /** The place in the list to put the keyboard when the app that had it has gone: the next one, or the last, or the line that says there are none. */
  let focusAt: number | null = null;

  function bringBack(app: AppEntry, at: number) {
    said = t('grid.unhidden', { name: app.name });
    focusAt = at;
    showAgain(app.id);
  }

  $effect(() => {
    void hidden;
    if (focusAt === null) return;
    const at = focusAt;
    focusAt = null;
    void tick().then(() => {
      const buttons = list?.querySelectorAll<HTMLElement>('button');
      (buttons?.[Math.min(at, (buttons?.length ?? 1) - 1)] ?? list?.querySelector<HTMLElement>('.none'))?.focus();
    });
  });
</script>

{#snippet drawing(word: string)}
  {#if word === 'screen' || word === 'window'}<GridPicture {s} frame={word} />{/if}
{/snippet}

<!-- What is chosen in the rows below, drawn small. -->
<div class="sample">
  <GridPicture {s} />
</div>
<Group>
  <Cards at="appGrid.frame" across={2} {shape} picture={drawing} />
</Group>
<Group>
  <Segments at="appGrid.size" />
  <Select at="appGrid.columns" options={countChoices('appGrid.columns', 'settings.gridAutomatic')} />
  <Select at="appGrid.rows" options={countChoices('appGrid.rows', 'settings.gridAutomatic')} />
  <Toggle at="appGrid.names" />
</Group>
<Group>
  <Segments at="appGrid.background" />
  <Segments at="appGrid.darkness" />
  <Toggle at="appGrid.dock" />
</Group>
<Group>
  <Segments at="appGrid.page" />
</Group>
<Group>
  <Row at="grid.hidden" wide>
    <div class="hidden" bind:this={list}>
      {#if hidden.length === 0}
        <p class="none" tabindex="-1">{t('settings.gridHidden.none')}</p>
      {:else}
        <ul aria-label={t('settings.gridHidden.list')}>
          {#each hidden as app, i (app.id)}
            <li>
              <img src={bridge().iconUrl(app.id, 48)} alt="" width="24" height="24" draggable="false" />
              <span class="app">{app.name}</span>
              <button class="push" aria-label={t('settings.gridHidden.showNamed', { name: app.name })} onclick={() => bringBack(app, i)}>
                {t('settings.gridHidden.show')}
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      <span class="sr-only" role="status">{said}</span>
    </div>
  </Row>
</Group>

<style>
  /* The small grid stands in the page like any other card. A box that stayed in view while the page scrolls would hide the control that the keyboard is on. */
  .sample {
    margin: -2px 0 12px;
  }

  .hidden {
    flex: 1 1 100%;
    min-width: 0;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
  }
  li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 0;
  }
  li + li {
    border-top: 0.5px solid var(--separator);
  }
  img {
    flex: none;
    border-radius: 5px;
  }
  .app {
    flex: 1;
    min-width: 0;
    overflow-x: clip;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .none {
    margin: 0;
    padding: 4px 0;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .push {
    flex: none;
    height: 26px;
    padding: 0 12px;
    border-radius: 6px;
    background: var(--well);
    box-shadow: inset 0 0 0 0.5px var(--separator);
  }
  .push:hover {
    background: var(--press);
  }

  @media (forced-colors: active) {
    .push {
      box-shadow: none;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .push:hover {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
    /* The edge above is stronger than the ring that every button has (`app.css`), so the ring is said again here. */
    .push:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
  }
</style>
