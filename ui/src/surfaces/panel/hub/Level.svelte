<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Hub } from '../../../lib/hub-state.svelte';
  import { BRIGHTNESS_FLOOR } from '../../../lib/hub';
  import { t } from '../../../lib/strings';
  import type { Shape } from '../../../lib/slider';
  import Slider from '../../../lib/ui/Slider.svelte';

  // The level of the display or of the sound: a slider that asks the core for what it is moved to, named for a screen reader, and, for the display,
  // held above the floor that the core keeps (at nothing many panels go black). The shape and the sizes are the look's (see `Slider.svelte`);
  // `children` is what the slider draws inside itself.

  let {
    which,
    hub,
    shape = 'bar',
    size,
    thick,
    length,
    liquid = false,
    level = $bindable(),
    children,
  }: {
    which: 'display' | 'sound';
    hub: Hub;
    shape?: Shape;
    size?: number;
    thick?: number;
    length?: number;
    liquid?: boolean;
    /** What the slider shows, 0 to 1 (`bind:level`): the level just asked for, for a figure that stands beside it. */
    level?: number;
    children?: Snippet;
  } = $props();

  const status = $derived(hub.status);
</script>

{#if which === 'display'}
  <Slider
    {shape}
    {size}
    {thick}
    {length}
    {liquid}
    bind:level
    min={BRIGHTNESS_FLOOR}
    value={status.brightness ?? BRIGHTNESS_FLOOR}
    label={t('hub.display')}
    onchange={(to) => hub.setBrightness(to)}
    {children}
  />
{:else}
  <Slider
    {shape}
    {size}
    {thick}
    {length}
    {liquid}
    bind:level
    value={status.volume.muted ? 0 : status.volume.level}
    label={t('hub.sound')}
    onchange={(to) => hub.setVolume(to)}
    {children}
  />
{/if}
