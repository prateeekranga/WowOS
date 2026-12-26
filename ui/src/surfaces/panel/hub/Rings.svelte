<script lang="ts">
  import { piece } from '../../../lib/glass/piece';
  import { OUTPUT_GLYPHS, batteryDetail, outputName } from '../../../lib/hub';
  import type { LookProps } from '../../../lib/hub-state.svelte';
  import { t } from '../../../lib/strings';
  import Glyph, { type GlyphName } from '../../../lib/ui/Glyph.svelte';
  import { isLow } from '../../../lib/ui/statusText';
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

  // Rings: one language for everything round. An OPEN ring (270 degrees, round ends, open at the bottom) is a level, or a control that is off; a
  // CLOSED ring is on. Two large rings for the display and the sound with the level in large figures inside, and in the gap at the bottom the sun
  // (only a picture) or the button that mutes. The switches are round buttons with a ring round them, four to a row, their names below. What
  // plays is a pill with the same round button at its end; processor, memory and battery are small open rings with their figures beside them.
  // The frame (`Hub.svelte`) is the page, and this draws its contents as that page's grid cells.

  let { hub, blocks, liquid }: LookProps = $props();

  const quick = $derived(hub.quick);
  /** The quick switches with a state stand among the connections as round buttons with a ring; the others stand in a row without one. */
  const switches = $derived(quick.filter((one) => one.kind === 'switch'));
  const buttons = $derived(quick.filter((one) => one.kind !== 'switch'));

  /** What the sliders show while a pointer or a key holds them, which is ahead of what the core has said (`bind:level`). */
  let displayLevel = $state<number>();
  let soundLevel = $state<number>();
  const percent = (level: number): number => Math.round(level * 100);

  /**
   * The round buttons in a row, four at most: five stand three and two, and a row that is not full is in the middle. Only buttons that do one thing,
   * with nothing under their names, stand five in a row: with a second row of them the hub with everything on would be higher than a hub may be.
   */
  const columns = (count: number, most = 4): number => (count <= most ? count : Math.ceil(count / 2));

  const battery = $derived(hub.status.battery);
  const low = $derived(isLow(battery));
  const outputGlyph = $derived<GlyphName>(hub.status.output ? OUTPUT_GLYPHS[hub.status.output.kind] : 'sound');
</script>

{#snippet figure(level: number, dim = false)}
  <!-- The slider says its value itself. -->
  <span class={['figure', 'tabular', { dim }]} aria-hidden="true">{percent(level)}<small>%</small></span>
{/snippet}

<!-- A small open ring: `ratio` of it is filled, from the lower left round to the right. A dash of no length would still draw a dot. -->
{#snippet mini(ratio: number | null, glyph: GlyphName, size: number)}
  <span class="mini">
    <svg class="loop" viewBox="0 0 40 40" aria-hidden="true">
      <circle class="arc" cx="20" cy="20" r="17" pathLength="100" />
      {#if ratio}<circle class="level" cx="20" cy="20" r="17" pathLength="100" style:--at={ratio} />{/if}
    </svg>
    <Glyph name={glyph} {size} />
  </span>
{/snippet}

<!-- What goes inside the two buttons of the figures, handed to the controls as `children`. They read the figures from the hub, since a snippet
     that takes a parameter cannot be `children` (the type of that prop is also the one of the implicit `children` of a component). -->
{#snippet readingRings()}
  {#each hub.readings as reading (reading.id)}
    <span class="gauge">
      {@render mini(reading.ratio, reading.id === 'processor' ? 'chip' : 'memory', 15)}
      <span class="words">
        <span class="name">{reading.name}</span>
        <span class="num tabular">{#if reading.percent === null}{reading.text}{:else}{reading.percent}<small>%</small>{/if}</span>
      </span>
    </span>
  {/each}
{/snippet}

{#snippet batteryRing()}
  {@render mini(battery.percent / 100, battery.charging ? 'bolt' : 'battery', 13)}
  <span class="words">
    <span class="name">{t('hub.battery')}</span>
    <span class="detail">{batteryDetail(battery)}</span>
  </span>
  <span class="num tabular">{battery.percent}<small>%</small></span>
{/snippet}

{#each blocks as block (block.parts[0])}
  {#if block.kind === 'toggles'}
    {const wants = $derived(block.parts.includes('switches'))}
    {const orbs = $derived((block.parts.includes('connections') ? hub.connections.length : 0) + (wants ? switches.length : 0))}
    {const keys = $derived(wants ? buttons : [])}
    {#if orbs > 0 || keys.length > 0}
      <div class="toggles">
        {#if orbs > 0}
          <div class="orbs" style:--cols={columns(orbs)}>
            {#each block.parts as part (part)}
              {#if part === 'connections'}
                {#each hub.connections as connection (connection)}
                  {#if connection === 'network'}
                    <Network {hub} class="sw" />
                  {:else}
                    <RadioPair {hub} radio={connection} class="sw" />
                  {/if}
                {/each}
              {:else}
                {#each switches as one (one.id)}
                  <QuickSwitch {hub} quick={one} class="sw" />
                {/each}
              {/if}
            {/each}
          </div>
          <Note {hub} class="tile" />
        {/if}
        {#if keys.length > 0}
          <div class={['orbs', { under: orbs > 0, five: keys.length === 5 }]} style:--cols={columns(keys.length, 5)}>
            {#each keys as one (one.id)}
              <QuickSwitch {hub} quick={one} class="sw plain">
                {#snippet children()}
                  <span class="badge" data-off>
                    <Glyph name={one.glyph} size={19} />
                    {#if one.kind === 'page'}<span class="out"><Glyph name="out" size={10} /></span>{/if}
                  </span>
                  <span class="words"><span class="name">{one.name}</span></span>
                {/snippet}
              </QuickSwitch>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  {:else if block.kind === 'levels'}
    <div class="dials" style:--n={block.parts.length}>
      {#each block.parts as part (part)}
        {#if part === 'display'}
          <div class="dial">
            <!-- The ring, what is in it, and then the names below: Tab goes in the order that is seen. -->
            <div class="face">
              <Level {hub} which="display" shape="ring" size={17} thick={124} {liquid} bind:level={displayLevel}>
                {@render figure(displayLevel ?? hub.status.brightness ?? 0)}
              </Level>
              <!-- Where nothing is a slider: a press on the figure or in the gap at the bottom does not move the level. -->
              <span class="core"></span>
              <span class="gap"><span class="sun"><Glyph name="sun" size={20} /></span></span>
            </div>
            <div class="names">
              <span class="name">{t('hub.display')}</span>
              <span class="detail" aria-hidden="true">{t('hub.brightness')}</span>
            </div>
          </div>
        {:else}
          <div class="dial">
            <div class="face">
              <Level {hub} which="sound" shape="ring" size={17} thick={124} {liquid} bind:level={soundLevel}>
                {@render figure(soundLevel ?? (hub.status.volume.muted ? 0 : hub.status.volume.level), hub.status.volume.muted)}
              </Level>
              <span class="core"></span>
              <span class="gap"><Mute {hub} class="mute" /></span>
            </div>
            <SoundLink {hub} class="names link">
              <span class="name">{t('hub.sound')}</span>
              <span class="detail via">
                <Glyph name={outputGlyph} size={14} />
                <!-- The name of an output comes from its driver. -->
                <span class="output" dir="auto">{outputName(hub.status.output)}</span>
                <Glyph name="chevron" size={10} />
              </span>
            </SoundLink>
          </div>
        {/if}
      {/each}
    </div>
  {:else if block.kind === 'playing'}
    <Playing {hub} lit class="tile playing" {@attach liquid ? piece() : undefined} />
  {:else if block.kind === 'figures'}
    <div class="tile gauges" {@attach liquid ? piece() : undefined}>
      {#each block.parts as part (part)}
        {#if part === 'readings'}
          <Readings {hub} class="readings" children={readingRings} />
        {:else}
          <Battery {hub} class={['battery', { low }]} children={batteryRing} />
        {/if}
      {/each}
    </div>
  {/if}
{/each}

<style>
  /* An angle that can be given a transition, and the colour of a ring, so that an open ring closes and takes the colour of "on" in one movement. */
  @property --rings-sweep {
    syntax: '<angle>';
    inherits: false;
    initial-value: 270deg;
  }
  /* Inherited: a ring is drawn by the pseudo-element of the control that says whether it is on. */
  @property --rings-stroke {
    syntax: '<color>';
    inherits: true;
    initial-value: transparent;
  }

  /* What the controls draw has no style of its own (it is the look's), so these rules are global; the frame's attribute holds them to this look.
     Every part inside the panel has the corner of the panel less its padding (30 - 16 = 14), as the drawing has. */
  :global([data-look='rings']) :global {
    .tile {
      border-radius: 14px;
    }

    /* The two large rings -------------------------------------------------------------------------------------------------------------- */
    .dials {
      display: grid;
      grid-template-columns: repeat(var(--n), minmax(0, 1fr));
    }
    .dial {
      display: grid;
      justify-items: center;
      align-content: start;
      min-width: 0;
    }
    /* The slider is a box of 124, whose lowest 12 px are the gap's (below): the face is 112 high, and the names start 12 px lower. */
    .face {
      position: relative;
      width: 124px;
      height: 112px;
      container-type: inline-size;
    }
    /* The figure is a part of the ring's drawing and is in units of the ring (34 px in 124), so that larger text does not push it onto the band. */
    .figure {
      display: flex;
      align-items: baseline;
      justify-content: center;
      gap: 1px;
      translate: 0 -4px;
      font:
        600 27.4cqw/29cqw var(--font-display),
        sans-serif;
      letter-spacing: -0.02em;
    }
    .figure small {
      font:
        600 11.3cqw/1 var(--font-text),
        sans-serif;
      color: var(--fg-dim);
      letter-spacing: 0;
    }
    .figure.dim {
      color: var(--fg-dim);
    }
    /* The keyboard ring of a dial is an open ring of its own, 2 px wide and just outside the knob (the knob's outer edge is 61.5 from the middle,
       and this is 63.5 to 65.5), which ends where the dial does. An outline would be the square of the box, and its lower edge would run through
       the name. It does not take a press. */
    .face [role='slider']:focus-visible {
      outline: none;
    }
    .face [role='slider']:focus-visible::after {
      content: '';
      position: absolute;
      inset: -4px;
      border-radius: 50%;
      pointer-events: none;
      background:
        radial-gradient(circle at 15.2% 84.8%, var(--focus) 0.95px, transparent 1.25px),
        radial-gradient(circle at 84.8% 84.8%, var(--focus) 0.95px, transparent 1.25px),
        conic-gradient(from 225deg, var(--focus) 270deg, transparent 0);
      mask: radial-gradient(farthest-side, transparent calc(100% - 2.5px), #000 calc(100% - 2px));
    }
    /* A disc in the middle that takes a press and does nothing with it: the figure is a figure, and a press on it would set the level by chance of
       the direction. A press on the ring itself, and a drag that began there and passes through here, work. It leaves 8 px of the ring's inside. */
    .core {
      position: absolute;
      left: 50%;
      top: 62px;
      width: 80px;
      height: 80px;
      translate: -50% -50%;
      border-radius: 50%;
    }
    /* The same for the gap at the bottom, which has the sun or the mute button in it: it takes a press and does nothing, so that a press that misses
       the button by a little does not turn the level to its end. It reaches down to the bottom of the slider's box and stops short of both ends. */
    .gap {
      position: absolute;
      left: 50%;
      top: 73px;
      bottom: -12px;
      width: 52px;
      translate: -50% 0;
      display: grid;
      justify-items: center;
      align-content: start;
    }
    .sun {
      display: grid;
      place-items: center;
      width: 30px;
      height: 30px;
      margin-top: 7px;
      color: var(--fg-dim);
    }
    .mute {
      position: relative;
      display: grid;
      place-items: center;
      width: 30px;
      height: 30px;
      margin-top: 7px;
      border-radius: 50%;
      background: var(--well);
      color: var(--fg);
      transition: background-color 0.18s var(--ease-out);
      --on-glow: 6px;
    }
    /* The target is a finger's, 44 px, round the 30 px that are drawn. */
    .mute::before {
      content: '';
      position: absolute;
      inset: -7px;
      border-radius: 50%;
    }
    .mute::after {
      content: '';
      position: absolute;
      inset: 0;
      border-radius: 50%;
      transition: background-color 0.12s var(--ease-press);
    }
    .mute:hover::after {
      background: var(--hover);
    }
    .mute:active::after {
      background: var(--press);
    }
    .mute.on {
      background: var(--accent);
      color: var(--accent-fg);
    }

    .names {
      display: grid;
      justify-items: center;
      min-width: 0;
      max-width: calc(100% + 20px);
      margin: 9px -10px -3px;
      padding: 3px 10px;
      border-radius: 10px;
      text-align: center;
    }
    .names .name {
      font-size: 12.5px;
      line-height: 1.25;
    }
    .names .detail {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      min-height: 18px;
      max-width: 100%;
      font-size: 11.5px;
      line-height: 1.25;
    }
    .link {
      transition: background-color 0.12s var(--ease-press);
    }
    .link:hover {
      background: var(--hover);
    }
    .link:active {
      background: var(--press);
    }
    .via {
      gap: 4px;
    }
    .via .output {
      min-width: 0;
      overflow-x: clip;
      white-space: nowrap;
      text-overflow: ellipsis;
    }

    /* The round buttons ------------------------------------------------------------------------------------------------------------------ */
    .toggles {
      display: flex;
      flex-direction: column;
      min-width: 0;
    }
    /* Four to a row at most, in 70 px columns, or five of 56; a row that is not full, and a number that does not fill one, stand in the middle. */
    .orbs {
      display: flex;
      flex-wrap: wrap;
      justify-content: center;
      row-gap: 10px;
      padding-inline: max(0px, calc((100% - var(--cols) * 70px) / 2));
    }
    .orbs.under {
      margin-top: 12px;
      padding-top: 12px;
      border-top: 0.5px solid var(--separator);
    }
    /* 70 px wide (56 of five in a row), or as wide as the longest word of its name if that is more (larger text): fewer then fit in a row, and the
       rest go to the next. */
    .sw {
      display: grid;
      grid-auto-rows: min-content;
      justify-items: center;
      align-content: start;
      gap: 4px;
      flex: 0 0 auto;
      width: min(70px, 100% / var(--cols));
      min-width: min-content;
      max-width: 100%;
      text-align: center;
    }
    button.sw {
      border-radius: 12px;
    }
    /* The frame gives `.words` and `.name` a `min-width` of 0 so that a long text is cut short, and makes `.words` a grid; here the least width of a
       column must come from the longest word of the name, which both would hide. So these are blocks, as wide as the column. */
    .sw .words {
      display: block;
      min-width: auto;
      justify-self: stretch;
      min-height: 30px;
      text-align: center;
      font-size: 12.5px;
      line-height: 1.2;
    }
    .sw button.words {
      padding: 2px 0 0;
      border-radius: 8px;
      transition: background-color 0.12s var(--ease-press);
    }
    .sw button.words:hover {
      background: var(--hover);
    }
    .sw button.words:active {
      background: var(--press);
    }
    /* A name stands on two lines at most, and a word that is longer than the column is broken. */
    .sw .name {
      min-width: auto;
      display: -webkit-box;
      -webkit-box-orient: vertical;
      -webkit-line-clamp: 2;
      line-clamp: 2;
      overflow: hidden;
      white-space: normal;
      overflow-wrap: break-word;
      text-wrap: balance;
      padding: 0 4px;
      line-height: 1.2;
    }
    .orbs.five .name {
      padding: 0 1px;
    }
    /* What is under the name (a network, "Turning off…", "Not connected") has two lines at most, balanced so that the arrow never stands alone. */
    .sw .detail {
      display: -webkit-box;
      -webkit-box-orient: vertical;
      -webkit-line-clamp: 2;
      line-clamp: 2;
      overflow: hidden;
      overflow-wrap: anywhere;
      text-wrap: balance;
      /* As wide as the column and no wider: what a network is called must not make the column wider. */
      width: 0;
      min-width: 100%;
      margin-top: 1px;
      /* A little smaller than the drawing's 11.5 px: the columns have no gap, and two columns that both say "Unavailable" with their arrows
         would have stood 3 px apart. */
      font-size: 11px;
      line-height: 1.25;
    }
    /* The state of a switch is told by its ring and its disc: the word under the name is only for a screen reader's sake in the others. */
    .sw[data-quick] .detail {
      display: none;
    }
    /* The words of Wi-Fi, of Bluetooth and of a network open a page of Windows Settings. The mark is a small arrow head. */
    .sw[data-radio] .words .detail::after,
    .sw[data-network] .words .detail::after {
      content: '';
      display: inline-block;
      width: 5px;
      height: 5px;
      margin-left: 2px;
      border: solid currentColor;
      border-width: 1.5px 1.5px 0 0;
      rotate: 45deg;
    }

    /* The disc is the badge, 44 px; the ring round it is 54, three pixels off the disc. */
    .sw .badge {
      width: 44px;
      height: 44px;
      margin: 5px;
      --on-glow: 7px;
      --rings-stroke: var(--fg-dim);
    }
    .sw .badge[data-on] {
      --rings-stroke: var(--fg);
    }
    /* The ring: a band of 2 px round the disc (5 px out from it, so 54 round a disc of 44), drawn as a cone that starts at the lower left and
       sweeps `--rings-sweep` round, with a round end at each end of an open one. A mask cuts the band out of the cone. */
    .sw .badge::before,
    .playing .transport .main::before {
      content: '';
      position: absolute;
      inset: -5px;
      border-radius: 50%;
      background:
        radial-gradient(circle at 16% 84%, var(--rings-stroke) 0.95px, transparent 1.25px),
        radial-gradient(circle at 84% 84%, var(--rings-stroke) 0.95px, transparent 1.25px),
        conic-gradient(from 225deg, var(--rings-stroke) var(--rings-sweep), transparent 0);
      mask: radial-gradient(farthest-side, transparent calc(100% - 2.3px), #000 calc(100% - 1.8px));
      filter: drop-shadow(0 0 0.5px var(--mark-ring));
      --rings-sweep: 270deg;
      transition:
        --rings-sweep 0.24s var(--ease-out),
        --rings-stroke 0.24s;
    }
    .sw .badge[data-on]::before,
    .playing .transport .main[data-playing]::before {
      --rings-sweep: 360deg;
    }
    .sw.plain .badge::before {
      display: none;
    }
    .sw .badge::after {
      content: '';
      position: absolute;
      inset: 0;
      border-radius: 50%;
      transition: background-color 0.12s var(--ease-press);
    }
    .sw .badge:hover::after,
    button.sw:hover .badge::after {
      background: var(--hover);
    }
    .sw .badge:active::after,
    button.sw:active .badge::after {
      background: var(--press);
    }
    /* A switch that has been pressed and is waiting for Windows. */
    .sw .badge.busy {
      animation: ring-breathe 0.7s ease-in-out infinite alternate;
    }
    /* The ring is a part of the control that a keyboard ring has to stand outside of. */
    .sw .badge:focus-visible {
      outline-offset: 7px;
    }
    .sw.plain .badge:focus-visible {
      outline-offset: 2px;
    }
    /* A button that only opens a page of Windows Settings carries its arrow on the disc. */
    .out {
      position: absolute;
      right: -4px;
      top: -4px;
      display: grid;
      place-items: center;
      width: 17px;
      height: 17px;
      border-radius: 50%;
      background: var(--fg);
      color: var(--panel-solid);
    }

    /* What plays: a pill, and the button that plays and pauses is a round one with a ring, closed while it plays ----------------------------- */
    .playing {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 6px;
      min-height: 56px;
      padding: 0 8px 0 20px;
      border-radius: 28px;
    }
    /* The words fill the room that the buttons leave, and a long title is cut short with an ellipsis (items that are not stretched are as wide as
       their text). */
    .playing .words {
      flex: 1;
      grid-template-columns: minmax(0, 1fr);
    }
    .playing .name {
      font-size: 13px;
    }
    .playing .transport {
      flex: none;
      display: flex;
      align-items: center;
    }
    .playing .transport button {
      position: relative;
      display: grid;
      place-items: center;
      width: 32px;
      height: 40px;
      border-radius: 10px;
      transition: background-color 0.12s var(--ease-press);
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
    .playing .transport .main {
      width: 30px;
      height: 30px;
      margin: 5px;
      border-radius: 50%;
      background: var(--well);
      --on-glow: 6px;
      --rings-stroke: var(--fg-dim);
    }
    .playing .transport .main[data-playing] {
      background: var(--accent);
      color: var(--accent-fg);
      --rings-stroke: var(--fg);
    }
    .playing .transport .main:hover:not(:disabled) {
      background: color-mix(in srgb, var(--well), var(--fg) 8%);
    }
    .playing .transport .main[data-playing]:hover:not(:disabled) {
      background: color-mix(in srgb, var(--accent), var(--fg) 12%);
    }
    .playing .transport .main:focus-visible {
      outline-offset: 7px;
    }

    /* Processor, memory and the battery: small open rings with the words beside them, in one card --------------------------------------------- */
    .gauges {
      display: grid;
      padding: 4px 8px;
    }
    .gauges > button {
      position: relative;
      padding: 10px 8px;
      border-radius: 10px;
      text-align: left;
      transition: background-color 0.12s var(--ease-press);
    }
    .gauges > button:hover {
      background: var(--hover);
    }
    .gauges > button:active {
      background: var(--press);
    }
    .gauges > button + button::before {
      content: '';
      position: absolute;
      left: 8px;
      right: 8px;
      top: -0.5px;
      height: 0.5px;
      background: var(--separator);
    }
    .gauges > .readings {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 16px;
    }
    .gauge {
      display: flex;
      align-items: center;
      gap: 10px;
      min-width: 0;
    }
    .gauge .words,
    .battery .words {
      grid-template-columns: minmax(0, 1fr);
      gap: 1px;
    }
    .battery {
      display: flex;
      align-items: center;
      gap: 10px;
    }
    .battery .words {
      flex: 1;
    }
    .mini {
      position: relative;
      display: grid;
      place-items: center;
      flex: none;
      width: 40px;
      height: 40px;
      color: var(--fg-dim);
    }
    .mini .loop {
      position: absolute;
      inset: 0;
      width: 40px;
      height: 40px;
      overflow: visible;
      pointer-events: none;
      filter: drop-shadow(0 0 0.5px var(--mark-ring));
    }
    .mini circle {
      fill: none;
      stroke-width: 4.5;
      stroke-linecap: round;
      transform: rotate(135deg);
      transform-origin: 50% 50%;
    }
    .mini .arc {
      stroke: var(--well);
      stroke-dasharray: 75 100;
    }
    .mini .level {
      stroke: var(--fg);
      stroke-dasharray: calc(75 * var(--at)) 100;
    }
    .battery.low .mini .level {
      stroke: var(--danger);
    }
    .battery.low .num {
      color: var(--danger-text);
    }
    .num {
      font:
        600 17px/1.1 var(--font-display),
        sans-serif;
      letter-spacing: -0.01em;
    }
    .num small {
      margin-left: 1px;
      font:
        600 12px/1 var(--font-text),
        sans-serif;
      color: var(--fg-dim);
      letter-spacing: 0;
    }
  }
  @keyframes -global-ring-breathe {
    to {
      opacity: 0.55;
    }
  }

  /* Windows contrast themes draw no fills of their own: the disc and the pill need their edges, the rings are drawn in the colours of the theme, and
     the keyboard ring is written again, since an edge of a part's own would take it away. */
  @media (forced-colors: active) {
    :global([data-look='rings']) :global {
      .mute,
      .playing .transport .main {
        outline: var(--ring-button);
        outline-offset: -1px;
      }
      .mute.on,
      .playing .transport .main[data-playing] {
        forced-color-adjust: none;
        background: Highlight;
        color: HighlightText;
        outline-color: HighlightText;
      }
      .sw .badge::before,
      .playing .transport .main::before {
        forced-color-adjust: none;
        --rings-stroke: ButtonText;
      }
      .mini .arc {
        stroke: ButtonText;
        stroke-opacity: 0.4;
      }
      .mini .level {
        stroke: Highlight;
      }
      .out {
        forced-color-adjust: none;
        background: ButtonText;
        color: ButtonFace;
      }
      .link:hover,
      .sw button.words:hover,
      .gauges > button:hover {
        outline: var(--ring-hot);
        outline-offset: -2px;
      }
      .playing .transport button:hover:not(:disabled) {
        forced-color-adjust: none;
        background: Highlight;
        color: HighlightText;
      }
      .playing .transport button:disabled {
        forced-color-adjust: none;
        color: GrayText;
      }
      .link:focus-visible,
      .sw:focus-visible,
      .sw button.words:focus-visible,
      .mute:focus-visible,
      .gauges > button:focus-visible,
      .playing .transport button:focus-visible {
        outline: 3px solid Highlight;
        outline-offset: 2px;
      }
      .sw .badge:focus-visible,
      .playing .transport .main:focus-visible {
        outline: 3px solid Highlight;
        outline-offset: 7px;
      }
      /* The dial's keyboard ring is the open ring of its own, in Highlight and 3 px wide. */
      .face [role='slider']:focus-visible::after {
        forced-color-adjust: none;
        mask: radial-gradient(farthest-side, transparent calc(100% - 3.5px), #000 calc(100% - 3px));
      }
    }
  }
</style>
