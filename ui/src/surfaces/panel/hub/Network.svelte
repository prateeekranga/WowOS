<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import type { Hub } from '../../../lib/hub-state.svelte';
  import { networkWords } from '../../../lib/hub';
  import Glyph from '../../../lib/ui/Glyph.svelte';

  // The network when it is not Wi-Fi's to show: a cable, or a computer without the radio. One button that opens the page of Windows' Settings.
  // The usual inside is a round symbol, lit while there is internet, and the name with what the network is called.

  let {
    hub,
    class: cls,
    children,
    ...rest
  }: HTMLButtonAttributes & {
    hub: Hub;
    children?: Snippet;
  } = $props();

  const network = $derived(hub.status.network);
  const words = $derived(networkWords(network));
  const on = $derived(network.kind !== 'none' && network.internet);
</script>

<button {...rest} class={cls} data-network="" aria-describedby="hub-opens-settings" onclick={() => hub.openPage('network')}>
  {#if children}
    {@render children()}
  {:else}
    <span class={['badge', { on }]} data-on={on || undefined} data-off={!on || undefined}>
      <Glyph name={network.kind === 'wifi' ? 'wifi' : network.kind === 'none' ? 'offline' : 'ethernet'} />
    </span>
    <span class="words">
      <span class="name">{words.title}</span>
      <span class="detail" dir="auto">{words.detail}</span>
    </span>
  {/if}
</button>
