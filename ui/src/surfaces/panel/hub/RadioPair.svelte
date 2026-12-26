<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';
  import type { Hub } from '../../../lib/hub-state.svelte';
  import { RADIO_NAMES, radioDetail, type Radio } from '../../../lib/hub';
  import { t } from '../../../lib/strings';
  import Glyph from '../../../lib/ui/Glyph.svelte';

  // Wi-Fi or Bluetooth, in two parts that every look keeps apart. The round symbol is the switch. The words beside it open the page of Windows'
  // Settings with the networks and the devices, so that a click that only wants to look does not cut the connection. While a press is under way
  // the switch shows what it asked for and `busy`, and the words say `Turning on…`. A look puts its class on the pair, and can add a third part
  // behind the words (`children`: a drawn switch that also presses the radio). Whatever else is put on it (`{@attach piece()}`) goes on to the pair.

  let {
    radio,
    hub,
    class: cls,
    children,
    ...rest
  }: HTMLAttributes<HTMLDivElement> & {
    radio: Radio;
    hub: Hub;
    children?: Snippet;
  } = $props();

  const asked = $derived(hub.asked(radio));
  const on = $derived(hub.radioOn(radio));
</script>

<div {...rest} class={cls} data-radio={radio}>
  <button
    class={['badge', { on, busy: asked !== null }]}
    data-on={on || undefined}
    data-off={!on || undefined}
    role="switch"
    aria-checked={on}
    aria-label={t(RADIO_NAMES[radio])}
    onclick={() => hub.flip(radio)}
  >
    <Glyph name={radio === 'wifi' ? 'wifi' : 'wireless'} />
  </button>
  <button class="words" aria-describedby="hub-opens-settings" onclick={() => hub.openPage(radio)}>
    <span class="name">{t(RADIO_NAMES[radio])}</span>
    <!-- The name of a Wi-Fi network is whatever its owner typed. -->
    <span class="detail" dir="auto">{radioDetail(radio, hub.status, asked)}</span>
  </button>
  {@render children?.()}
</div>
