<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import type { Hub } from '../../../lib/hub-state.svelte';
  import { outputName } from '../../../lib/hub';
  import { t } from '../../../lib/strings';
  import Glyph from '../../../lib/ui/Glyph.svelte';

  // What leads to the page of sound, with the outputs and the apps. The usual inside is the name of the sound, where it comes out of and a chevron.
  // The keyboard goes back to this control when the page is left.

  let {
    hub,
    class: cls,
    children,
    ...rest
  }: HTMLButtonAttributes & {
    hub: Hub;
    children?: Snippet;
  } = $props();
</script>

<button {...rest} class={cls} aria-describedby="hub-sound-more" onclick={() => hub.openSound()} {@attach hub.opens}>
  {#if children}
    {@render children()}
  {:else}
    <span>{t('hub.sound')}</span>
    <!-- The name of an output comes from its driver. -->
    <span class="detail" dir="auto">{outputName(hub.status.output)}</span>
    <Glyph name="chevron" size={11} />
  {/if}
</button>
