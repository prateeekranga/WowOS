<script lang="ts">
  import { piece } from '../../../lib/glass/piece';
  import type { LookProps } from '../../../lib/hub-state.svelte';
  import { t } from '../../../lib/strings';
  import Glyph from '../../../lib/ui/Glyph.svelte';
  import StatusGlyphs from '../../../lib/ui/StatusGlyphs.svelte';
  import Battery from './Battery.svelte';
  import Level from './Level.svelte';
  import Mute from './Mute.svelte';
  import Network from './Network.svelte';
  import Note from './Note.svelte';
  import Playing from './Playing.svelte';
  import QuickSwitch from './QuickSwitch.svelte';
  import RadioPair from './RadioPair.svelte';
  import Readings from './Readings.svelte';
  import SoundLink from './SoundLink.svelte';

  // Tiles: the Control Hub as it was before there were looks, made from the model. Each part is a tile in a column; the switches stand two in a row.
  // What only opens a page of Windows, or does something once, stands together in one tile as round buttons with their names. The frame
  // (`Hub.svelte`) is the page, and this draws its contents as that page's grid cells.

  let { hub, blocks, liquid }: LookProps = $props();

  const quick = $derived(hub.quick);
  /** The quick switches that have a state, which stand in the grid with the connections, and the others, which stand together in one tile. */
  const switches = $derived(quick.filter((one) => one.kind === 'switch'));
  const buttons = $derived(quick.filter((one) => one.kind !== 'switch'));
</script>

{#each blocks as block (block.parts[0])}
  {#if block.kind === 'toggles'}
    {const wants = $derived(block.parts.includes('switches'))}
    {#if block.parts.includes('connections') || (wants && switches.length > 0)}
      <div class="switches">
        <div class="tiles">
          {#each block.parts as part (part)}
            {#if part === 'connections'}
              {#each hub.connections as connection (connection)}
                {#if connection === 'network'}
                  <Network {hub} class="tile toggle" {@attach liquid ? piece() : undefined} />
                {:else}
                  <RadioPair {hub} radio={connection} class="tile toggle split" {@attach liquid ? piece() : undefined} />
                {/if}
              {/each}
            {:else}
              {#each switches as one (one.id)}
                <QuickSwitch {hub} quick={one} class="tile toggle" {@attach liquid ? piece() : undefined} />
              {/each}
            {/if}
          {/each}
        </div>
        <Note {hub} class="tile" />
      </div>
    {/if}
    {#if wants && buttons.length > 0}
      <div class="tile shortcuts" style:--count={Math.min(buttons.length, 5)} {@attach liquid ? piece() : undefined}>
        {#each buttons as one (one.id)}
          <QuickSwitch {hub} quick={one}>
            {#snippet children()}
              <span class="disc" data-off><Glyph name={one.glyph} />{#if one.kind === 'page'}<span class="out"><Glyph name="out" size={9} /></span>{/if}</span>
              {one.name}
            {/snippet}
          </QuickSwitch>
        {/each}
      </div>
    {/if}
  {:else if block.kind === 'levels'}
    {#each block.parts as part (part)}
      {#if part === 'display'}
        <div class="tile" {@attach liquid ? piece() : undefined}>
          <div class="caption">{t('hub.display')}</div>
          <Level {hub} which="display" {liquid}><Glyph name="sun" size={14} /></Level>
        </div>
      {:else}
        <div class="tile" {@attach liquid ? piece() : undefined}>
          <SoundLink {hub} class="caption more" />
          <div class="with-button">
            <Level {hub} which="sound" {liquid}>
              <span class="tiny"><StatusGlyphs kind="volume" volume={{ level: 1, muted: false }} /></span>
            </Level>
            <Mute {hub} class="round" />
          </div>
        </div>
      {/if}
    {/each}
  {:else if block.kind === 'playing'}
    <Playing {hub} class="tile playing" {@attach liquid ? piece() : undefined} />
  {:else if block.kind === 'figures'}
    {#each block.parts as part (part)}
      {#if part === 'readings'}
        <Readings {hub} class="tile readings" {@attach liquid ? piece() : undefined} />
      {:else}
        <Battery {hub} class="tile row" {@attach liquid ? piece() : undefined} />
      {/if}
    {/each}
  {/if}
{/each}

<style>
  /* What the controls draw has no style of its own (it is the look's), so these rules are global; they are held to this look by the frame's
     attribute. The weight of each is what it was when the page drew the tiles itself, so that nothing here is stronger than before. */
  :global([data-look='tiles']) :global {
    .tiles {
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 10px;
    }
    /* An odd number: the first has a row to itself. */
    .tiles > :first-child:nth-last-child(odd) {
      grid-column: 1 / -1;
    }

    .toggle {
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 11px 12px;
      min-width: 0;
    }
    /* Two buttons in one tile. Together they are as large as the tile, so that there is no dead strip between them. */
    .split {
      gap: 0;
      padding: 0;
      transition: background-color 0.12s var(--ease-press);
    }
    .split .badge {
      margin: 11px 10px 11px 12px;
    }
    .split .badge::before {
      content: '';
      position: absolute;
      inset: -11px -8px -11px -12px;
    }
    .split .badge::after {
      content: '';
      position: absolute;
      inset: 0;
      border-radius: 50%;
      transition: background-color 0.12s var(--ease-press);
    }
    .split .badge:hover::after {
      background: rgb(255 255 255 / 0.14);
    }
    .split .badge:active::after {
      background: rgb(0 0 0 / 0.14);
    }
    .split .badge.busy {
      animation: breathe 0.7s ease-in-out infinite alternate;
    }
    .split .words {
      flex: 1;
      align-self: stretch;
      align-content: center;
      padding-right: 12px;
      border-radius: 0 15px 15px 0;
    }
    .split:has(.words:hover) {
      background: color-mix(in srgb, var(--tile), var(--fg) 6%);
    }
    .split:has(.words:active) {
      background: color-mix(in srgb, var(--tile), var(--fg) 12%);
    }

    /* The round buttons and their names, in one tile: as many columns as there are buttons, five at most. */
    .shortcuts {
      display: grid;
      grid-template-columns: repeat(var(--count), 1fr);
      padding: 7px 4px;
    }
    .shortcuts button {
      display: grid;
      justify-items: center;
      align-content: start;
      gap: 5px;
      min-width: 0;
      padding: 4px 2px 3px;
      border-radius: 10px;
      font-size: 11px;
      line-height: 1.2;
      text-align: center;
      transition: background-color 0.12s var(--ease-press);
    }
    .shortcuts button:hover {
      background: var(--hover);
    }
    .shortcuts button:active {
      background: var(--press);
    }
    .disc {
      position: relative;
      display: grid;
      place-items: center;
      width: 34px;
      height: 34px;
      border-radius: 50%;
      background: var(--well);
    }
    .out {
      position: absolute;
      right: -3px;
      top: -3px;
      display: grid;
      place-items: center;
      width: 14px;
      height: 14px;
      border-radius: 50%;
      background: var(--fg);
      color: var(--panel-solid);
    }

    /* The head of the sound tile leads to the page of sound. It reaches to the edges of the tile. */
    .more {
      display: flex;
      align-items: center;
      gap: 6px;
      width: calc(100% + 24px);
      margin: -10px -12px 0;
      padding: 9px 12px 8px;
      border-radius: 15px 15px 9px 9px;
      text-align: left;
      transition: background-color 0.12s var(--ease-press);
    }
    .more .detail {
      flex: 1;
      text-align: right;
    }
    .more:hover {
      background: var(--hover);
    }
    .more:active {
      background: var(--press);
    }
    .more svg {
      color: var(--fg-dim);
    }

    .playing {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 11px 8px 11px 12px;
      min-height: 54px;
    }
    .transport {
      flex: none;
      display: flex;
      align-items: center;
    }
    .transport button {
      display: grid;
      place-items: center;
      width: 30px;
      height: 30px;
      border-radius: 50%;
    }
    .transport button:hover:not(:disabled) {
      background: var(--hover);
    }
    .transport button:active:not(:disabled) {
      background: var(--press);
    }
    .transport button:disabled {
      color: var(--fg-faint);
    }

    /* Processor and memory side by side, each a name and a figure above a thin bar. */
    .readings {
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 16px;
      padding: 10px 12px 12px;
      width: 100%;
    }
    .readings .figure {
      display: block;
      min-width: 0;
    }
    .readings .reading {
      display: flex;
      justify-content: space-between;
      gap: 6px;
      margin-bottom: 6px;
      font-size: 12px;
    }
    .readings .meter {
      display: block;
      height: 4px;
      border-radius: 2px;
      background: var(--well);
    }
    .readings .meter i {
      display: block;
      height: 100%;
      border-radius: 2px;
      background: var(--fg);
    }
  }
  @keyframes -global-breathe {
    to {
      opacity: 0.55;
    }
  }

  /* Windows contrast themes: a tile's edge was a shadow, a badge's disc a tint. The frame keeps the ring and the "on" colours for what is shared;
     what is only here needs its hover, its disabled text and its keyboard ring said again. */
  @media (forced-colors: active) {
    :global([data-look='tiles']) :global {
      .split:has(.words:hover) {
        outline: var(--ring-hot);
        outline-offset: -2px;
      }
      .split .badge:hover::after,
      .split .badge:active::after {
        background: none;
        box-shadow: none;
        outline: var(--ring-hot);
      }
      .more:hover,
      .shortcuts button:hover {
        outline: var(--ring-hot);
        outline-offset: -2px;
      }
      .more:focus-visible,
      .shortcuts button:focus-visible {
        outline: 3px solid Highlight;
        outline-offset: 2px;
      }
      .disc,
      .out {
        outline: var(--ring-button);
        outline-offset: -1px;
      }
      .out {
        forced-color-adjust: none;
        background: ButtonText;
        color: ButtonFace;
      }
      .transport button:hover:not(:disabled) {
        forced-color-adjust: none;
        background: Highlight;
        color: HighlightText;
      }
      .transport button:disabled {
        forced-color-adjust: none;
        color: GrayText;
      }
    }
  }
</style>
