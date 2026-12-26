<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import type { Hub } from '../../../lib/hub-state.svelte';
  import { t } from '../../../lib/strings';
  import StatusGlyphs from '../../../lib/ui/StatusGlyphs.svelte';

  // The button that mutes the sound of the computer. It is pressed while the sound is muted, and says so with `aria-pressed` and the class `on`.
  // The usual inside is the crossed-out speaker.

  let {
    hub,
    class: cls,
    children,
    ...rest
  }: HTMLButtonAttributes & {
    hub: Hub;
    children?: Snippet;
  } = $props();

  const muted = $derived(hub.status.volume.muted);
</script>

<button
  {...rest}
  class={[cls, { on: muted }]}
  data-on={muted || undefined}
  data-off={!muted || undefined}
  aria-label={t('hub.mute')}
  aria-pressed={muted}
  onclick={() => hub.toggleMute()}
>
  {#if children}
    {@render children()}
  {:else}
    <StatusGlyphs kind="volume" volume={{ level: 0, muted: true }} />
  {/if}
</button>
