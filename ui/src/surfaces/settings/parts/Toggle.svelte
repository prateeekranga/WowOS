<script lang="ts">
  import { set } from '../../../lib/settings/change.svelte';
  import Switch from '../../../lib/ui/Switch.svelte';
  import { aboutOf, describe, titleOf, valueNow } from './at';
  import Row from './Row.svelte';

  // A row with an on/off switch for a setting that is a yes or a no, or for one of two words of a setting.
  //
  //   <Toggle at="dock.magnify" />
  //   <Toggle at="bar.clock24h" checked={hour24Of(settings.bar.clock24h, region)} />
  //   <Toggle at="bar.displays" on="all" off="main" />
  //
  // `checked` is what the switch shows when that is not what the setting holds (a clock that follows Windows until the person chooses).
  // `describedby` is the id of more text that explains the switch (a warning that is put under the card).
  // `on` and `off` (both, or neither) are for a setting that holds words: the switch shows on while the setting holds `on`, and turned on or off
  // it writes `on` or `off`. Without them it writes true or false, which the core only takes for a setting that is a yes or a no.

  let { at, checked, describedby, on, off }: { at: string; checked?: boolean; describedby?: string; on?: string; off?: string } = $props();

  const wording = $derived(on !== undefined && off !== undefined);
  const shown = $derived(checked ?? (wording ? valueNow(at) === on : Boolean(valueNow(at))));
</script>

<Row {at}>
  <Switch
    checked={shown}
    label={titleOf(at)}
    describedby={describe(aboutOf(at), describedby)}
    onchange={(next) => void set(at, wording ? (next ? on : off) : next)}
  />
</Row>
