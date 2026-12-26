<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import type { Hub } from '../../../lib/hub-state.svelte';
  import { batteryDetail } from '../../../lib/hub';
  import { t } from '../../../lib/strings';
  import StatusGlyphs from '../../../lib/ui/StatusGlyphs.svelte';

  // The battery: one button that opens the page of Windows' Settings about power. The usual inside is the symbol that shows the charge, the name, what
  // the battery is doing and the percent. A look that draws it another way gives `children`, which is handed the percent and the words.

  let {
    hub,
    class: cls,
    children,
    ...rest
  }: HTMLButtonAttributes & {
    hub: Hub;
    children?: Snippet<[{ percent: number; detail: string }]>;
  } = $props();

  const battery = $derived(hub.status.battery);
  const detail = $derived(batteryDetail(battery));
</script>

<button {...rest} class={cls} aria-describedby="hub-opens-settings" onclick={() => hub.openPage('battery')}>
  {#if children}
    {@render children({ percent: battery.percent, detail })}
  {:else}
    <StatusGlyphs kind="battery" {battery} />
    <span class="name">{t('hub.battery')}</span>
    <span class="detail grow">{detail}</span>
    <span class="name tabular">{battery.percent}%</span>
  {/if}
</button>
