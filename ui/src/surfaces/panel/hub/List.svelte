<script lang="ts">
  import { piece } from '../../../lib/glass/piece';
  import { batteryDetail, outputName } from '../../../lib/hub';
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

  // List: the Control Hub as one slim, flat column. Every control with a state is a row with a real switch at its right end, the two levels are thin
  // lines with their figure beside them, the figures are text, and what only does something once stands in two columns of small keys. Everything
  // stands on one grid: the symbols on one axis, the words on one line, the second words (Home, Off, Speakers) on a second, and every switch, figure
  // and level ends on the same right edge. The frame (`Hub.svelte`) is the page; this draws its contents as that page's groups, with a hairline
  // between them that starts where the words start.

  let { hub, blocks, liquid }: LookProps = $props();

  const quick = $derived(hub.quick);
  /** The quick switches that have a state are rows with a switch, and the others are keys. */
  const switches = $derived(quick.filter((one) => one.kind === 'switch'));
  const buttons = $derived(quick.filter((one) => one.kind !== 'switch'));

  /** What each slider shows, for the figure beside it: the level just asked for, which is ahead of the core's while a knob is held. */
  let display = $state(0);
  let sound = $state(0);
  const percent = (level: number) => Math.round(level * 100);
</script>

<!-- The part of a switch that moves: a track, a lit film on it for liquid glass, and a round knob. -->
{#snippet track(on: boolean)}
  <b data-on={on || undefined}></b><i></i>
{/snippet}

{#each blocks as block (block.parts[0])}
  {#if block.kind === 'toggles'}
    {const wants = $derived(block.parts.includes('switches'))}
    {#if block.parts.includes('connections') || (wants && switches.length > 0)}
      <div class="group">
        {#each block.parts as part (part)}
          {#if part === 'connections'}
            {#each hub.connections as connection (connection)}
              {#if connection === 'network'}
                <Network {hub} class="row" />
              {:else}
                {const on = $derived(hub.radioOn(connection))}
                <RadioPair {hub} radio={connection} class="row radio">
                  <!-- The same press as the round symbol's, for a pointer that goes for the switch. A screen reader and the keyboard have the symbol. -->
                  <button class={['switch', { on, busy: hub.asked(connection) !== null }]} tabindex="-1" aria-hidden="true" onclick={() => hub.flip(connection)}>
                    {@render track(on)}
                  </button>
                </RadioPair>
              {/if}
            {/each}
          {:else}
            {#each switches as one (one.id)}
              <QuickSwitch {hub} quick={one} class="row">
                {#snippet children()}
                  <span class={['sym', { dim: !one.on }]}><Glyph name={one.glyph} /></span>
                  <span class="words">
                    <span class="name">{one.name}</span>
                    <!-- The pressed state says it; the words would make it "Dark Mode On, pressed". -->
                    <span class="detail" aria-hidden="true">{one.detail}</span>
                  </span>
                  <span class={['switch', { on: one.on }]} aria-hidden="true">{@render track(one.on)}</span>
                {/snippet}
              </QuickSwitch>
            {/each}
          {/if}
        {/each}
        <Note {hub} class="card" />
      </div>
    {/if}
    {#if wants && buttons.length > 0}
      <div class="group keys">
        {#each buttons as one (one.id)}
          <QuickSwitch {hub} quick={one} class="key" {@attach liquid ? piece() : undefined}>
            {#snippet children()}
              <span class="sym"><Glyph name={one.glyph} /></span>
              <span class="name">{one.name}</span>
              {#if one.kind === 'page'}<span class="out"><Glyph name="out" size={11} /></span>{/if}
            {/snippet}
          </QuickSwitch>
        {/each}
      </div>
    {/if}
  {:else if block.kind === 'levels'}
    <div class="group">
      {#each block.parts as part (part)}
        {#if part === 'display'}
          <div class="gauge">
            <div class="head"><span class="name">{t('hub.display')}</span></div>
            <div class="rail"><Level {hub} which="display" shape="line" size={14} thick={4} {liquid} bind:level={display} /></div>
            <span class="figure tabular" aria-hidden="true">{percent(display)}<small>%</small></span>
            <span class="sym dim"><Glyph name="sun" /></span>
          </div>
        {:else}
          <div class={['gauge', { muted: hub.status.volume.muted }]}>
            <SoundLink {hub} class="head link">
              <span class="name">{t('hub.sound')}</span>
              <!-- The name of an output comes from its driver. -->
              <span class="detail" dir="auto">{outputName(hub.status.output)}</span>
              <Glyph name="chevron" size={14} />
            </SoundLink>
            <div class="rail"><Level {hub} which="sound" shape="line" size={14} thick={4} {liquid} bind:level={sound} /></div>
            <span class="figure tabular" aria-hidden="true">{percent(sound)}<small>%</small></span>
            <Mute {hub} class="sym">
              <StatusGlyphs kind="volume" volume={hub.status.volume} />
            </Mute>
          </div>
        {/if}
      {/each}
    </div>
  {:else if block.kind === 'playing'}
    <div class="group">
      <div class="row now">
        <span class="sym dim"><Glyph name="note" /></span>
        <Playing {hub} class="playing" />
      </div>
    </div>
  {:else if block.kind === 'figures'}
    {#each block.parts as part (part)}
      <div class="group">
        {#if part === 'readings'}
          <Readings {hub} class="readings">
            {#snippet children()}
              {#each hub.readings as reading (reading.id)}
                <span class="reading">
                  <span class="sym dim"><Glyph name={reading.id === 'processor' ? 'chip' : 'memory'} /></span>
                  <span class="words">
                    <span class="name">{reading.name}</span>
                    {#if reading.detail}<span class="detail">{reading.detail}</span>{/if}
                  </span>
                  <span class="figure tabular">
                    {#if reading.percent === null}{reading.text}{:else}{reading.percent}<small>%</small>{/if}
                  </span>
                  <span class="hair"><i style:width="{reading.percent ?? 0}%"></i></span>
                </span>
              {/each}
            {/snippet}
          </Readings>
        {:else}
          <Battery {hub} class="row battery">
            {#snippet children()}
              <span class="sym wide"><StatusGlyphs kind="battery" battery={hub.status.battery} /></span>
              <span class="words">
                <span class="name">{t('hub.battery')}</span>
                <span class="detail">{batteryDetail(hub.status.battery)}</span>
              </span>
              <span class="figure tabular">{hub.status.battery.percent}<small>%</small></span>
            {/snippet}
          </Battery>
        {/if}
      </div>
    {/each}
  {/if}
{/each}

<style>
  /* What the controls draw has no style of its own (it is the look's), so these rules are global; they are held to this look by the frame's attribute.
     The grid: --sym is the column of the symbols, --end the column where a switch, a figure or a level ends. Sizes that belong to the words are in em of
     the 13 px they are set in, so that a larger text takes the room it needs and the columns stay in line. */
  :global([data-look='list']) :global {
    .group {
      --sym: 30px;
      --gap: 6px;
      --end: 38px;
      --row: 34px;
      display: grid;
      padding: 4px 0;
      font-size: 13px;
    }
    .group:first-child {
      padding-top: 0;
    }
    .group:last-child {
      padding-bottom: 0;
    }
    .group + .group {
      position: relative;
    }
    /* The hairline between groups starts where the words start: the symbols stand in a margin of their own. */
    .group + .group::before {
      content: '';
      position: absolute;
      top: 0;
      left: calc(6px + var(--sym) + var(--gap));
      right: 6px;
      height: 0.5px;
      background: var(--separator);
    }

    /* A row: the symbol, the words, and whatever ends it (a switch, a figure). */
    .row {
      display: grid;
      grid-template-columns: var(--sym) minmax(0, 1fr) auto;
      column-gap: var(--gap);
      align-items: center;
      min-height: var(--row);
      padding: 0 6px;
      border-radius: 8px;
      text-align: left;
    }
    button.row {
      width: 100%;
      transition: background-color 0.12s var(--ease-press);
    }
    button.row:hover {
      background: var(--hover);
    }
    button.row:active {
      background: var(--press);
    }
    .group .sym,
    .row .badge {
      display: grid;
      place-items: center;
      width: var(--sym);
      height: 30px;
      border-radius: 8px;
      background: none;
      box-shadow: none;
      color: var(--fg);
    }
    .group .sym.dim,
    .row .badge[data-off] {
      color: var(--fg-dim);
    }
    .row .badge {
      transition: background-color 0.12s var(--ease-press);
    }
    .row .badge:hover {
      background: var(--hover);
    }
    .row .badge:active {
      background: var(--press);
    }
    .row .badge.busy {
      animation: list-breathe 0.7s ease-in-out infinite alternate;
    }

    /* The name, and its second words on a column of their own, in line from row to row. */
    .words {
      display: grid;
      grid-template-columns: 7.1em minmax(0, 1fr);
      align-items: baseline;
      min-width: 0;
      gap: 0;
      line-height: 1.25;
      white-space: nowrap;
    }
    button.words {
      height: 30px;
      align-content: center;
      /* The box of a press reaches 8 px to the left of the words and 4 px to the right, so that it stops short of the switch. */
      margin: 0 -4px 0 -8px;
      padding: 0 4px 0 8px;
      border-radius: 8px;
      transition: background-color 0.12s var(--ease-press);
    }
    button.words:hover {
      background: var(--hover);
    }
    button.words:active {
      background: var(--press);
    }
    .group .name {
      font-size: 13px;
      font-weight: 600;
    }
    .group .detail {
      font-size: 12px;
    }

    /* The switch of the app (Switch.svelte): 38 by 22, a track in --well or the accent, a white knob. */
    .switch {
      position: relative;
      display: block;
      flex: none;
      width: 38px;
      height: 22px;
      padding: 2px;
      border-radius: 11px;
      background: var(--well);
      box-shadow:
        inset 0 0 0 0.5px var(--separator),
        0 0 0 1px var(--control-edge);
      transition: background-color 0.16s var(--ease-press);
    }
    .switch.on {
      background: var(--accent);
      box-shadow: 0 0 0 1px var(--control-edge);
    }
    .switch.busy {
      animation: list-breathe 0.7s ease-in-out infinite alternate;
    }
    /* The film that carries the light of a lit control on liquid glass (`data-on`); it has no colour of its own. */
    .switch b {
      position: absolute;
      inset: 0;
      border-radius: inherit;
      pointer-events: none;
    }
    .switch i {
      position: relative;
      display: block;
      width: 18px;
      height: 18px;
      border-radius: 50%;
      background: #fff;
      box-shadow:
        0 1px 2px rgb(0 0 0 / 0.3),
        0 0 0 0.5px rgb(0 0 0 / 0.08);
      transition: transform 0.18s var(--ease-out);
    }
    .switch:not(.on) i {
      box-shadow:
        0 1px 2px rgb(0 0 0 / 0.3),
        0 0 0 0.5px rgb(0 0 0 / 0.08),
        0 0 0 1px var(--control-edge);
    }
    .switch.on i {
      transform: translateX(16px);
      background: var(--accent-fg);
    }

    /* What does something once, or only opens a page, is a key and not a row: a faint surface says that it is pressed. The arrow says that it leads away.
       The keys stand 6 px in, so that the symbol of a key is on the axis of the symbols above it. */
    .keys {
      grid-template-columns: repeat(auto-fit, minmax(11em, 1fr));
      gap: 4px;
      padding: 4px 6px;
      font-size: 12px;
    }
    .key {
      display: grid;
      grid-template-columns: 22px minmax(0, 1fr) auto;
      column-gap: 2px;
      align-items: center;
      min-height: 34px;
      padding: 0 6px 0 3px;
      border-radius: 8px;
      background: var(--tile);
      box-shadow: inset 0 0 0 0.5px var(--separator);
      text-align: left;
      transition: background-color 0.12s var(--ease-press);
    }
    .key:hover {
      background: color-mix(in srgb, var(--tile), var(--fg) 8%);
    }
    .key:active {
      background: color-mix(in srgb, var(--tile), var(--fg) 14%);
    }
    .group .key .sym {
      width: 22px;
      height: 30px;
    }
    .group .key .name {
      font-size: 12px;
      min-width: 0;
      overflow-x: clip;
      white-space: nowrap;
      text-overflow: ellipsis;
    }
    .key .out {
      display: grid;
      place-items: center;
      margin-left: 2px;
      color: var(--fg-dim);
    }

    /* Display and Sound: the name above, then the symbol, a line with a knob, and the level. */
    .gauge {
      display: grid;
      grid-template-columns: var(--sym) minmax(0, 1fr) var(--end);
      column-gap: var(--gap);
      padding: 0 6px;
    }
    .gauge .head {
      grid-column: 2 / 4;
      grid-row: 1;
      display: grid;
      grid-template-columns: 7.1em minmax(0, 1fr) auto;
      align-items: center;
      min-height: 24px;
      padding-top: 4px;
      text-align: left;
    }
    /* What leads to the page of sound reaches 12 px past the row, so that the arrow ends where the figures end. */
    .gauge .link {
      margin-right: -12px;
      padding-right: 6px;
      padding-left: 0;
      border-radius: 8px;
      transition: background-color 0.12s var(--ease-press);
    }
    .gauge .link svg {
      color: var(--fg-dim);
    }
    .gauge .link:hover {
      background: var(--hover);
    }
    .gauge .link:active {
      background: var(--press);
    }
    .gauge .rail {
      grid-column: 2;
      grid-row: 2;
      align-self: center;
      min-width: 0;
    }
    .gauge .figure {
      grid-column: 3;
      grid-row: 2;
      align-self: center;
    }
    .gauge > .sym {
      grid-column: 1;
      grid-row: 2;
    }
    .gauge.muted .rail {
      opacity: 0.5;
    }
    .figure {
      min-width: var(--end);
      text-align: right;
      font-size: 13px;
      font-weight: 600;
      line-height: 1.25;
    }
    .figure small {
      margin-left: 1px;
      font-size: 11px;
      font-weight: 400;
      color: var(--fg-dim);
    }

    /* Now playing. */
    .row.now {
      min-height: 44px;
    }
    .playing {
      display: grid;
      grid-template-columns: minmax(0, 1fr) auto;
      align-items: center;
      column-gap: 6px;
      min-width: 0;
    }
    .playing .words {
      grid-template-columns: minmax(0, 1fr);
      gap: 1px;
    }
    .playing .transport {
      display: flex;
      margin-right: -7px;
    }
    .playing .transport button {
      display: grid;
      place-items: center;
      width: 28px;
      height: 30px;
      border-radius: 8px;
    }
    .playing .transport button:hover:not(:disabled) {
      background: var(--hover);
    }
    .playing .transport button:active:not(:disabled) {
      background: var(--press);
    }
    .playing .transport button:disabled {
      color: var(--fg-faint);
    }

    /* Processor and memory: one button, two rows with a hair under the name and the figure. */
    .readings {
      display: grid;
      width: 100%;
      padding: 0;
      border-radius: 8px;
      text-align: left;
      transition: background-color 0.12s var(--ease-press);
    }
    .readings:hover {
      background: var(--hover);
    }
    .readings:active {
      background: var(--press);
    }
    .reading {
      display: grid;
      grid-template-columns: var(--sym) minmax(0, 1fr) var(--end);
      column-gap: var(--gap);
      align-items: center;
      padding: 3px 6px 0;
    }
    .group .reading .sym {
      height: 24px;
    }
    .reading .words {
      height: 24px;
      align-content: center;
    }
    .hair {
      grid-column: 2 / 4;
      height: 2px;
      margin: 0 0 7px;
      border-radius: 1px;
      background: var(--well);
    }
    .hair i {
      display: block;
      height: 100%;
      border-radius: inherit;
      background: var(--fg);
    }

    /* What the hub has to say about a radio that would not switch. */
    div.card {
      margin: 4px 0 2px;
      padding: 8px 10px;
      border-radius: 8px;
      background: var(--tile);
      box-shadow: inset 0 0 0 0.5px var(--separator);
    }
    .battery .words {
      grid-template-columns: 7.1em minmax(0, 1fr);
    }
  }
  @keyframes -global-list-breathe {
    to {
      opacity: 0.55;
    }
  }

  /* Windows contrast themes: the rows are flat, so what has a state or is pressed gets its edge and its colours from the theme. The frame keeps the
     ring and the "on" colours for what is shared (the symbols that switch a radio); the symbols here are plain, so they take theirs back. */
  @media (forced-colors: active) {
    :global([data-look='list']) :global {
      .row .badge,
      .row .badge.on {
        forced-color-adjust: auto;
        background: none;
        color: ButtonText;
        outline: none;
      }
      button.row:hover,
      button.words:hover,
      .row .badge:hover,
      .gauge .link:hover,
      .readings:hover,
      .playing .transport button:hover:not(:disabled) {
        outline: var(--ring-hot);
        outline-offset: -2px;
      }
      .row:focus-visible,
      .row .badge:focus-visible,
      .words:focus-visible,
      .key:focus-visible,
      .link:focus-visible,
      .readings:focus-visible,
      .playing .transport button:focus-visible,
      .sym:focus-visible {
        outline: 3px solid Highlight;
        outline-offset: 2px;
      }
      .switch,
      .switch.on {
        forced-color-adjust: none;
        background: Canvas;
        box-shadow: none;
        outline: 1px solid ButtonText;
        outline-offset: -1px;
      }
      .switch i,
      .switch:not(.on) i {
        background: ButtonText;
        box-shadow: none;
      }
      .switch.on {
        background: Highlight;
      }
      .switch.on i {
        background: HighlightText;
      }
      .key {
        box-shadow: none;
        outline: var(--ring-button);
        outline-offset: -1px;
      }
      .playing .transport button:disabled {
        forced-color-adjust: none;
        color: GrayText;
      }
      .hair {
        outline: 1px solid ButtonText;
      }
      .hair i {
        forced-color-adjust: none;
        background: Highlight;
      }
      div.card {
        box-shadow: none;
        outline: var(--ring);
        outline-offset: -1px;
      }
    }
  }
</style>
