<script lang="ts">
  import { set } from '../../../lib/settings/change.svelte';
  import { entryOf } from '../../../lib/settings/table';
  import Range from '../../../lib/ui/Range.svelte';
  import { rangeOf, titleOf, valueNow } from './at';
  import Row from './Row.svelte';

  // A row with a slider for a setting that is a number. The range is the table's.
  //
  //   <Slide at="dock.size" live={false} readout={(v) => String(v)} />
  //   <Slide at="dock.magnifyScale" min={1.1} step={0.1} readout={(v) => `${v.toFixed(1)}×`} />
  //
  // `live={false}` reports only when the thumb is let go, for a setting that moves things about on the desktop (the size of the bar or the dock).
  // `min` and `max` offer less than the core accepts, which a page may; they must lie inside the table's range (a test sees to it). `step` is
  // the table's own (`dock.spacing` goes by quarters) and else 1 for a whole number and 0.1 for any other. `readout` is the value as text, drawn
  // before the slider. `onmove` hears the value as the thumb moves, and `null` when the slider shows what is set again: for a sample that follows
  // the thumb and goes back to the setting (`art/DockSample.svelte`).

  let {
    at,
    min,
    max,
    step,
    live = true,
    readout,
    onmove,
  }: {
    at: string;
    min?: number;
    max?: number;
    step?: number;
    live?: boolean;
    readout?: (value: number) => string;
    onmove?: (value: number | null) => void;
  } = $props();

  const range = $derived(rangeOf(at));
  const stored = $derived(valueNow(at));
</script>

<Row {at}>
  <Range
    value={typeof stored === 'number' ? stored : (min ?? range.min)}
    min={min ?? range.min}
    max={max ?? range.max}
    step={step ?? entryOf(at)?.step ?? (entryOf(at)?.type === 'number' ? 0.1 : 1)}
    label={titleOf(at)}
    {live}
    {readout}
    {onmove}
    onchange={(value) => void set(at, value)}
  />
</Row>
