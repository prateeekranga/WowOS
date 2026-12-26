<script lang="ts">
  import { piece } from '../../../lib/glass/piece';
  import { batteryDetail, outputName } from '../../../lib/hub';
  import { boardOf } from '../../../lib/hub-board';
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

  // Board: the Control Hub as a small mixing desk, wide and low. The keys (connections and quick switches) stand at the left, each with a lamp that
  // burns while it is on, and the two faders (display and sound) at the right, whatever places the person gave them; below them stand the track
  // that is playing, the battery and the readings. What does something once, or only opens a page, is a pad: it has an edge and no lamp. The rows
  // are `boardOf` (`lib/hub-board.ts`); the frame (`Hub.svelte`) is the page.

  let { hub, blocks, liquid }: LookProps = $props();

  const bands = $derived(boardOf(blocks));
  const quick = $derived(hub.quick);
  /** The quick switches that have a state are keys with a lamp, and the others are pads. */
  const switches = $derived(quick.filter((one) => one.kind === 'switch'));
  const pads = $derived(quick.filter((one) => one.kind !== 'switch'));

  /** What each fader shows, for the figure above it: the level just asked for, which is ahead of the core's while a cap is held. */
  let display = $state(0);
  let sound = $state(0);
  const percent = (level: number) => Math.round(level * 100);
</script>

{#each bands as band (band[0]!.parts[0])}
  {#if band[0]!.kind === 'toggles' || band[0]!.kind === 'levels'}
    <div class={['desk', { alone: band.length === 1 }]}>
      {#each band as block (block.parts[0])}
        {#if block.kind === 'toggles'}
          <div class="left">
            {#if block.parts.includes('connections') || switches.length > 0}
              <div class="keys">
                {#each block.parts as part (part)}
                  {#if part === 'connections'}
                    {#each hub.connections as connection (connection)}
                      {#if connection === 'network'}
                        <Network {hub} class="key radio" {@attach liquid ? piece() : undefined} />
                      {:else}
                        <RadioPair {hub} radio={connection} class="key radio" {@attach liquid ? piece() : undefined}>
                          <span class="chev"><Glyph name="chevron" size={10} /></span>
                        </RadioPair>
                      {/if}
                    {/each}
                  {:else}
                    {#each switches as one (one.id)}
                      <QuickSwitch {hub} quick={one} class="key lamp" {@attach liquid ? piece() : undefined} />
                    {/each}
                  {/if}
                {/each}
              </div>
            {/if}
            <Note {hub} class="part" />
            {#if block.parts.includes('switches') && pads.length > 0}
              <div class="pads">
                {#each pads as one (one.id)}
                  <QuickSwitch {hub} quick={one} class="key pad" {@attach liquid ? piece() : undefined}>
                    {#snippet children()}
                      <Glyph name={one.glyph} />
                      {#if one.kind === 'page'}<span class="out"><Glyph name="out" size={10} /></span>{/if}
                      <span class="name">{one.name}</span>
                    {/snippet}
                  </QuickSwitch>
                {/each}
              </div>
            {/if}
          </div>
        {:else}
          <div class="faders">
            {#each block.parts as part (part)}
              {#if part === 'display'}
                <div class="strip">
                  <span class="num tabular" aria-hidden="true">{percent(display)}<small>%</small></span>
                  <div class="well"><Level {hub} which="display" shape="upright" size={22} thick={50} length={90} {liquid} bind:level={display} /></div>
                  <span class="foot"><Glyph name="sun" /><span class="name">{t('hub.display')}</span></span>
                </div>
              {:else}
                <div class={['strip', 'sided', { muted: hub.status.volume.muted }]}>
                  <span class="num tabular" aria-hidden="true">{percent(sound)}<small>%</small></span>
                  <div class="well"><Level {hub} which="sound" shape="upright" size={22} thick={50} length={90} {liquid} bind:level={sound} /></div>
                  <Mute {hub} class="small" {@attach liquid ? piece() : undefined} />
                  <!-- After the two above it, as it is drawn: Tab goes in this order. -->
                  <SoundLink {hub} class="foot link">
                    <span class="top">
                      <StatusGlyphs kind="volume" volume={hub.status.volume} />
                      <span class="name">{t('hub.sound')}</span>
                      <Glyph name="chevron" size={10} />
                    </span>
                    <!-- The name of an output comes from its driver. -->
                    <span class="detail" dir="auto">{outputName(hub.status.output)}</span>
                  </SoundLink>
                </div>
              {/if}
            {/each}
          </div>
        {/if}
      {/each}
    </div>
  {:else}
    <div class={['base', { two: band.length === 2, last: band[0]!.parts[0] === 'battery' }]}>
      {#each band as block (block.parts[0])}
        {#if block.kind === 'playing'}
          <Playing {hub} class="part playing" {@attach liquid ? piece() : undefined} />
        {:else if block.kind === 'figures'}
          {#each block.parts as part (part)}
            {#if part === 'readings'}
              <Readings {hub} class="part readings" {@attach liquid ? piece() : undefined}>
                {#snippet children()}
                  {#each hub.readings as reading (reading.id)}
                    <span class="reading">
                      <span class="meter"><i style:height="{reading.percent ?? 0}%"></i></span>
                      <span class="text">
                        <span class="name">{reading.name}</span>
                        <span class="figure tabular">{reading.text}</span>
                      </span>
                    </span>
                  {/each}
                {/snippet}
              </Readings>
            {:else}
              <Battery {hub} class="part battery" {@attach liquid ? piece() : undefined}>
                {#snippet children()}
                  <StatusGlyphs kind="battery" battery={hub.status.battery} />
                  <span class="words">
                    <span class="sr-only">{t('hub.battery')}</span>
                    <span class="detail">{batteryDetail(hub.status.battery)}</span>
                    <span class="name tabular">{hub.status.battery.percent}%</span>
                  </span>
                {/snippet}
              </Battery>
            {/if}
          {/each}
        {/if}
      {/each}
    </div>
  {/if}
{/each}

<style>
  /* What the controls draw has no style of its own (it is the look's), so these rules are global; they are held to this look by the frame's attribute.
     Rhythm: 12 between the frame and what is in it, 8 between the parts, 4 inside a key. Corners: the panel 20, a part 8 (20 less 12), what is inside a
     key 4 (8 less 4). */
  :global([data-look='board']) {
    --edge: inset 0 0 0 1px var(--separator);
    --light: inset 0 1px 0 var(--glass-edge);
    --lit-soft: color-mix(in srgb, var(--accent-fg) 22%, transparent);
  }
  :global([data-look='board']) :global {
    /* The upper block: keys at the left, two faders at the right. The one that is taller sets the height of both, and the wells of the faders (never
       less than their length) and the rows of keys share what is left. */
    .desk {
      display: grid;
      grid-template-columns: minmax(0, 1fr) auto;
      gap: 12px;
      align-items: stretch;
    }
    .desk.alone {
      grid-template-columns: minmax(0, 1fr);
    }
    /* Faders alone have the whole width: each stands in the middle of its half. */
    .desk.alone .faders {
      justify-content: space-around;
    }
    .left {
      display: flex;
      flex-direction: column;
      min-width: 0;
    }
    /* The keys fill their rows: a row that is not full is shared out between the keys that stand in it, so that none has an empty place beside it. A key is
       at least 10 em wide (two to a row beside the faders; one to a row when the text is larger), a pad 5.2 em (four to a row). Rows share the height. */
    .keys,
    .pads {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;
    }
    .keys {
      flex: 1;
      align-content: stretch;
    }
    .keys > .key {
      flex: 1 1 10em;
      min-height: 56px;
    }
    /* Without faders the keys have the whole width: two to a row. */
    .desk.alone .keys > .key {
      flex-basis: 16em;
    }
    /* Two keys beside the faders stand one above the other, so that they are not one tall block each, and fill the height of the faders. */
    .desk:not(.alone) .keys > .key:first-child:nth-last-child(2),
    .desk:not(.alone) .keys > .key:last-child:nth-child(2) {
      flex-basis: 100%;
    }
    .pads {
      margin-top: 8px;
    }
    .pads > .key {
      flex: 1 1 5.2em;
      min-height: 58px;
      font-size: 12px;
    }
    .left > [role='status'] {
      min-width: 0;
    }
    div.part.note {
      margin-top: 8px;
    }

    /* A key. A latching key carries a lamp slit in its top edge and is filled while it is on; the radio keys' cap switches the radio, their words open
       its page. */
    .key {
      position: relative;
      min-width: 0;
      border-radius: 8px;
      background: var(--tile);
      color: var(--fg);
      text-align: left;
    }
    .key:not([data-piece]) {
      box-shadow: var(--light), var(--edge);
    }
    button.key {
      transition: background-color 0.12s var(--ease-press);
    }
    .key.radio::before,
    .key.lamp::before {
      content: '';
      position: absolute;
      top: 0;
      left: 16px;
      width: 16px;
      height: 3px;
      border-radius: 0 0 3px 3px;
      background: var(--fg-faint);
      pointer-events: none;
    }
    .key.lamp::before {
      left: 12px;
    }
    .key:has(.badge.on) {
      background: linear-gradient(color-mix(in srgb, var(--accent), white 7%), var(--accent) 55%);
      color: var(--accent-fg);
    }
    .key:has(.badge.on):not([data-piece]) {
      box-shadow: var(--light);
    }
    .key:has(.badge.on)::before {
      background: var(--accent-fg);
      box-shadow: 0 1px 6px var(--accent-fg);
    }
    .key:has(.badge.on) .detail {
      color: var(--accent-fg);
    }

    .key.radio {
      display: grid;
      grid-template-columns: 36px minmax(0, 1fr);
      gap: 4px;
      padding: 4px;
    }
    .key.radio .badge {
      width: auto;
      height: auto;
      border-radius: 4px;
      background: var(--well);
      box-shadow: none;
      padding-top: 2px;
    }
    .key.radio .badge.on {
      background: var(--lit-soft);
      color: var(--accent-fg);
    }
    .key.radio .badge:hover {
      background: color-mix(in srgb, var(--well), var(--fg) 8%);
    }
    .key.radio .badge.on:hover {
      background: color-mix(in srgb, var(--accent-fg) 32%, transparent);
    }
    .key.radio .badge.busy {
      animation: board-breathe 0.7s ease-in-out infinite alternate;
    }
    .key.radio .words {
      align-content: center;
      min-width: 0;
      padding: 0 16px 0 5px;
      border-radius: 4px;
    }
    .key.radio .words:hover {
      background: var(--hover);
    }
    .key.radio .words:active {
      background: var(--press);
    }
    /* The two halves of a filled key stand on the accent, where the usual ring is blue on blue: it has the colour of the words there. In a contrast theme the ring
       is that of the theme (below). */
    @media not (forced-colors: active) {
      .key:has(.badge.on) :is(.badge, .words):focus-visible {
        outline-color: var(--accent-fg);
      }
    }
    .key.radio .chev {
      position: absolute;
      right: 9px;
      top: 50%;
      translate: 0 -50%;
      opacity: 0.7;
      pointer-events: none;
    }
    /* The network, when it is a cable: the whole key is one button. */
    button.key.radio:hover {
      background: color-mix(in srgb, var(--tile), var(--fg) 6%);
    }
    button.key.radio:has(.badge.on):hover {
      background: linear-gradient(color-mix(in srgb, var(--accent), var(--fg) 8%), color-mix(in srgb, var(--accent), var(--fg) 8%));
    }

    /* A key for a quick switch: the symbol, then its name and its state. */
    .key.lamp {
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 8px 12px 6px;
    }
    .key.lamp:hover {
      background: color-mix(in srgb, var(--tile), var(--fg) 6%);
    }
    .key.lamp:has(.badge.on):hover {
      background: linear-gradient(color-mix(in srgb, var(--accent), var(--fg) 8%), color-mix(in srgb, var(--accent), var(--fg) 8%));
    }
    .key.lamp:active {
      background: color-mix(in srgb, var(--tile), var(--fg) 12%);
    }
    .key.lamp .name {
      overflow: visible;
      white-space: normal;
      text-overflow: clip;
    }
    .key.lamp .badge {
      width: auto;
      height: auto;
      border-radius: 0;
      background: none;
      box-shadow: none;
      color: inherit;
    }

    /* A pad: an edge and no lamp. The arrow says that it leads to a page of Windows Settings. */
    .key.pad {
      display: flex;
      flex-direction: column;
      justify-content: space-between;
      align-items: flex-start;
      padding: 9px 7px 7px;
      background: none;
    }
    .key.pad:hover {
      background: var(--hover);
    }
    .key.pad:active {
      background: var(--press);
    }
    .key.pad .name {
      font-size: 1em;
      line-height: 1.15;
      white-space: normal;
      text-overflow: clip;
    }
    .key.pad .out {
      position: absolute;
      top: 7px;
      right: 6px;
      color: var(--fg-dim);
    }

    /* A fader: its figure above, a well with a fill from below and a wide cap with a line across it, and its name below. */
    .faders {
      display: flex;
      gap: 12px;
      min-height: 0;
    }
    .strip {
      display: grid;
      grid-template-columns: 50px;
      grid-template-rows: auto minmax(0, 1fr) auto;
      row-gap: 6px;
      justify-items: center;
    }
    .strip.sided {
      grid-template-columns: 50px 26px;
      column-gap: 4px;
    }
    .strip > .num {
      grid-column: 1;
      grid-row: 1;
      font-size: 14px;
      font-weight: 600;
      line-height: 18px;
    }
    .num small {
      margin-left: 1px;
      font-size: 11px;
      font-weight: 400;
      color: var(--fg-dim);
    }
    .strip > .well {
      grid-column: 1;
      grid-row: 2;
      display: grid;
      min-height: 0;
    }
    /* The well stretches to the height of the row, and is never shorter than its length. */
    .strip .upright {
      height: auto;
      min-height: var(--length);
    }
    .strip.muted .well {
      opacity: 0.55;
    }
    .strip > .small {
      grid-column: 2;
      grid-row: 2;
      align-self: start;
      display: grid;
      place-items: center;
      width: 26px;
      height: 26px;
      border-radius: 6px;
      background: var(--well);
      color: var(--fg);
      transition: background-color 0.12s var(--ease-press);
    }
    .strip > .small:not([data-piece]) {
      box-shadow: var(--edge);
    }
    .strip > .small:hover {
      background: color-mix(in srgb, var(--well), var(--fg) 8%);
    }
    .strip > .small.on {
      background: var(--accent);
      color: var(--accent-fg);
    }
    .strip > .foot {
      grid-column: 1 / -1;
      grid-row: 3;
      display: flex;
      align-items: center;
      justify-content: center;
      gap: 4px;
      min-width: 0;
      line-height: 1.2;
    }
    /* A name that is longer than its fader is centred on it and reaches into the gap on both sides. */
    .strip > span.foot {
      justify-self: center;
      width: max-content;
    }
    .foot .name {
      font-size: 12.5px;
      font-weight: 600;
      overflow: visible;
    }
    .foot svg {
      color: var(--fg-dim);
    }
    /* The foot of the sound fader leads to the page of sound, and says where the sound comes out. */
    button.foot {
      flex-direction: column;
      gap: 1px;
      width: 100%;
      padding: 2px 0 3px;
      border-radius: 6px;
      transition: background-color 0.12s var(--ease-press);
    }
    button.foot:hover {
      background: var(--hover);
    }
    button.foot:active {
      background: var(--press);
    }
    .foot .top {
      display: flex;
      align-items: center;
      gap: 4px;
    }
    .foot .detail {
      max-width: 100%;
      font-size: 11.5px;
    }

    /* The track that is playing, and the battery. */
    .base {
      display: grid;
      grid-template-columns: minmax(0, 1fr);
      gap: 8px;
    }
    .base.two {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .base.two.last {
      grid-template-columns: auto minmax(0, 1fr);
    }
    .part {
      border-radius: 8px;
      background: var(--tile);
      color: var(--fg);
      text-align: left;
    }
    .part:not([data-piece]) {
      box-shadow: var(--light), inset 0 0 0 0.5px var(--separator);
    }
    button.part {
      transition: background-color 0.12s var(--ease-press);
    }
    button.part:hover {
      background: color-mix(in srgb, var(--tile), var(--fg) 6%);
    }
    button.part:active {
      background: color-mix(in srgb, var(--tile), var(--fg) 12%);
    }
    .playing {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      min-width: 0;
      min-height: 52px;
      padding: 6px 6px 6px 12px;
    }
    .playing .words {
      gap: 2px;
    }
    .playing .name,
    .battery .name {
      font-size: 12.5px;
      font-weight: 600;
      line-height: 1.2;
    }
    .playing .detail,
    .battery .detail {
      line-height: 1.2;
    }
    .playing .transport {
      flex: none;
      display: flex;
      align-items: center;
      gap: 2px;
    }
    .playing .transport button {
      display: grid;
      place-items: center;
      width: 32px;
      height: 32px;
      border-radius: 4px;
    }
    .playing .transport .main {
      width: 38px;
      height: 38px;
      margin: 0 2px;
      border-radius: 6px;
      background: var(--well);
      box-shadow: var(--edge);
    }
    .playing .transport button:hover:not(:disabled) {
      background: var(--hover);
    }
    .playing .transport .main:hover {
      background: color-mix(in srgb, var(--well), var(--fg) 8%);
    }
    .playing .transport button:active:not(:disabled) {
      background: var(--press);
    }
    .playing .transport button:disabled {
      color: var(--fg-faint);
    }
    .battery {
      display: flex;
      align-items: center;
      gap: 9px;
      padding: 6px 14px 6px 12px;
    }
    .battery .words {
      gap: 2px;
    }
    .battery .name {
      grid-row: 1;
    }
    .battery .detail {
      grid-row: 2;
    }
    /* A battery that has a row to itself says what it is doing and its charge at the two ends. */
    .base:not(.two) .battery .words {
      display: flex;
      flex: 1;
      justify-content: space-between;
      align-items: center;
    }

    /* Processor and memory: one plain upright bar each, like the lamps of a level meter. */
    .readings {
      display: grid;
      grid-template-columns: 1fr 1fr;
      padding: 8px 0;
    }
    .reading {
      display: flex;
      align-items: center;
      gap: 10px;
      min-width: 0;
      padding: 0 14px 0 12px;
    }
    .reading + .reading {
      box-shadow: inset 1px 0 0 var(--separator);
    }
    .reading .meter {
      position: relative;
      flex: none;
      width: 6px;
      height: 30px;
      border-radius: 3px;
      background: var(--well);
      box-shadow: 0 0 0 0.5px var(--separator);
      overflow: hidden;
    }
    .reading .meter i {
      position: absolute;
      left: 0;
      right: 0;
      bottom: 0;
      background: var(--fg);
    }
    .reading .text {
      display: flex;
      align-items: center;
      justify-content: space-between;
      flex: 1;
      gap: 8px;
      min-width: 0;
    }
    .reading .figure {
      font-size: 14px;
      font-weight: 600;
    }
  }
  @keyframes -global-board-breathe {
    to {
      opacity: 0.55;
    }
  }

  /* Windows contrast themes: the keys and parts had their edge as a shadow, a lit key its fill. The frame keeps the ring and the "on" colours for the
     round caps; what is only here needs its edge, its lit state and its keyboard ring said again. */
  @media (forced-colors: active) {
    :global([data-look='board']) :global {
      .key,
      .part,
      .strip > .small {
        box-shadow: none;
        outline: var(--ring-button);
        outline-offset: -1px;
      }
      .key:has(.badge.on),
      .strip > .small.on {
        forced-color-adjust: none;
        background: Highlight;
        color: HighlightText;
        outline-color: HighlightText;
      }
      .key.radio .badge,
      .key.radio .badge.on {
        forced-color-adjust: auto;
        outline: var(--ring-button);
        outline-offset: -1px;
      }
      .key.radio .badge.on {
        forced-color-adjust: none;
        background: Highlight;
        color: HighlightText;
        outline-color: HighlightText;
      }
      .key.lamp .badge,
      .key.lamp .badge.on {
        outline: none;
        background: none;
        color: inherit;
      }
      .key::before {
        forced-color-adjust: none;
        background: GrayText;
      }
      .key:has(.badge.on)::before {
        background: HighlightText;
        box-shadow: none;
      }
      button.key:hover,
      button.part:hover,
      button.foot:hover,
      .key.radio .words:hover,
      .playing .transport button:hover:not(:disabled),
      .strip > .small:hover {
        outline: var(--ring-hot);
        outline-offset: -2px;
      }
      .key:focus-visible,
      .part:focus-visible,
      .foot:focus-visible,
      .small:focus-visible,
      .key.radio .badge:focus-visible,
      .key.radio .words:focus-visible,
      .playing .transport button:focus-visible {
        outline: 3px solid Highlight;
        outline-offset: 2px;
      }
      .playing .transport .main {
        box-shadow: none;
        outline: var(--ring-button);
        outline-offset: -1px;
      }
      .playing .transport button:disabled {
        forced-color-adjust: none;
        color: GrayText;
      }
      .reading .meter {
        box-shadow: none;
        outline: 1px solid ButtonText;
      }
      .reading .meter i {
        forced-color-adjust: none;
        background: Highlight;
      }
    }
  }
</style>
