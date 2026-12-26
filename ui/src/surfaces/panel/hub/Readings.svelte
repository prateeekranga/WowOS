<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import type { Hub } from '../../../lib/hub-state.svelte';
  import { steadyName, type Reading } from '../../../lib/hub';

  // Processor and memory as ONE button, which says both figures by name to a screen reader and opens Task Manager. The figures come from the core
  // while this is on the page (the hub asks for them only then); a figure that is not there yet is a dash. The usual inside is a name and a figure
  // above a thin bar for each. A look that draws them as rings, or as upright bars, gives `children`, which is handed the two readings.

  let {
    hub,
    class: cls,
    children,
    ...rest
  }: HTMLButtonAttributes & {
    hub: Hub;
    children?: Snippet<[Reading[]]>;
  } = $props();

  const readings = $derived(hub.readings);
  /** The button has the keyboard: its name stands still for as long. */
  let focused = $state(false);
  const nameOf = steadyName();
  const name = $derived(nameOf(readings, focused));
</script>

<button
  {...rest}
  class={cls}
  aria-label={name}
  aria-describedby="hub-opens-manager"
  onfocus={() => (focused = true)}
  onblur={() => (focused = false)}
  onclick={() => hub.openPage('readings')}
>
  {#if children}
    {@render children(readings)}
  {:else}
    {#each readings as reading (reading.id)}
      <span class="figure">
        <span class="reading"><span class="name">{reading.name}</span><span class="tabular">{reading.text}</span></span>
        <span class="meter"><i style:width="{reading.percent ?? 0}%"></i></span>
      </span>
    {/each}
  {/if}
</button>
