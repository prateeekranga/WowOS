<script lang="ts">
  // Status symbols whose drawing depends on a value: signal strength, charge level, loudness.
  import type { BatteryStatus, NetworkStatus, VolumeStatus } from '../types';
  import { isLow } from './statusText';

  type Props =
    | { kind: 'wifi'; network: NetworkStatus }
    | { kind: 'battery'; battery: BatteryStatus }
    | { kind: 'volume'; volume: VolumeStatus };

  let props: Props = $props();

  // Three arcs and a dot: the dot is bar 1, the arcs are bars 2 to 4.
  const arcs = [
    { bar: 2, d: 'M5.4 10.3a3.7 3.7 0 0 1 5.2 0' },
    { bar: 3, d: 'M3.3 8a6.7 6.7 0 0 1 9.4 0' },
    { bar: 4, d: 'M1.3 5.7a9.6 9.6 0 0 1 13.4 0' },
  ];
</script>

{#if props.kind === 'wifi'}
  {const bars = $derived(props.network.internet ? props.network.bars : 0)}
  <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
    {#each arcs as arc (arc.bar)}
      <path d={arc.d} fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" opacity={bars >= arc.bar ? 1 : 0.3} />
    {/each}
    <circle cx="8" cy="12.6" r="1.15" fill="currentColor" opacity={bars >= 1 ? 1 : 0.3} />
    {#if !props.network.internet}
      <!-- A connection without internet is a shape and not only faded arcs: an exclamation mark in the free corner. -->
      <path d="M14.4 7.9v3.1" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      <circle cx="14.4" cy="13.1" r="0.85" fill="currentColor" />
    {/if}
  </svg>
{:else if props.kind === 'battery'}
  {const pct = $derived(Math.max(0, Math.min(100, props.battery.percent)))}
  {const low = $derived(isLow(props.battery))}
  {const saving = $derived(props.battery.saver && !props.battery.charging)}
  <svg viewBox="0 0 26 16" width="26" height="16" aria-hidden="true">
    <rect x="1" y="3.2" width="21" height="9.6" rx="3" fill="none" stroke="currentColor" stroke-width="1.1" opacity="0.5" />
    <path d="M23.4 6.3v3.4a1.9 1.9 0 0 0 1.2-1.7 1.9 1.9 0 0 0-1.2-1.7z" fill="currentColor" opacity="0.5" />
    <rect
      x="2.6"
      y="4.8"
      width={Math.max(1.6, (17.8 * pct) / 100)}
      height="6.4"
      rx="1.7"
      fill={low ? 'var(--danger)' : props.battery.saver ? '#f5b82e' : 'currentColor'}
    />
    {#if props.battery.charging}
      <path d="M12.4 2.6 8.3 8.7h2.9l-.9 4.7 4.2-6.2h-2.9z" fill="currentColor" stroke="var(--bolt-ring, rgb(0 0 0 / 0.55))" stroke-width="1" paint-order="stroke" />
    {:else if saving}
      <!-- Energy saver is a plus as well as amber, with a dark edge so it shows on the fill and off it. The bolt owns this spot while charging. -->
      <path d="M11.5 5.9v4.2M9.4 8h4.2" fill="none" stroke="var(--bolt-ring, rgb(0 0 0 / 0.55))" stroke-width="3" stroke-linecap="round" />
      <path d="M11.5 5.9v4.2M9.4 8h4.2" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
    {/if}
  </svg>
{:else}
  {const level = $derived(props.volume.muted ? 0 : props.volume.level)}
  <svg viewBox="0 0 18 16" width="18" height="16" aria-hidden="true">
    <path d="M2 6.1h2.3L7.6 3.2v9.6L4.3 9.9H2z" fill="currentColor" stroke="currentColor" stroke-width="1" stroke-linejoin="round" />
    {#if props.volume.muted}
      <path d="M10.6 5.8l4.4 4.4M15 5.8l-4.4 4.4" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    {:else}
      <path d="M10 6a2.8 2.8 0 0 1 0 4" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" opacity={level > 0.01 ? 1 : 0.3} />
      <path d="M12.2 4a5.6 5.6 0 0 1 0 8" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" opacity={level > 0.34 ? 1 : 0.3} />
      <path d="M14.4 2.2a8.2 8.2 0 0 1 0 11.6" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" opacity={level > 0.67 ? 1 : 0.3} />
    {/if}
  </svg>
{/if}

<style>
  svg {
    display: block;
    flex: none;
  }
</style>
