<script lang="ts">
  import { set } from '../../../lib/settings/change.svelte';
  import { aboutOf, choicesOf, describe, titleOf, valueFrom, valueNow, type Choice } from './at';
  import Row from './Row.svelte';

  // A row with a list to choose from, for words or numbers that are too many for segments (the web engine, the columns of the App Grid). It is
  // the list of the engine itself, which has the arrow keys, typing the first letters of a name to get to it, and the name of the row for a
  // screen reader; only its look is ours.
  //
  //   <Select at="search.webEngine" options={engines} />
  //   <Select at="appGrid.columns" options={countChoices('appGrid.columns', 'settings.gridAutomatic')} />
  //
  // The words and their names come from the table and the place of the row, as for `Segments`; `words` says which and in what order, and
  // `options` takes the place of both for what is no word of the table. For a setting that is a number the list gives the number back as one
  // (`countChoices` makes the choices of it). `describedby`, `value` and `onpick` are as for `Segments`.

  let {
    at,
    words,
    options,
    describedby,
    value,
    onpick,
  }: {
    at: string;
    words?: readonly string[];
    options?: readonly Choice[];
    describedby?: string;
    value?: string;
    onpick?: (value: string) => void;
  } = $props();

  const choices = $derived(options ?? choicesOf(at, words));
  const chosen = $derived(String(value ?? valueNow(at) ?? ''));

  async function pick(list: HTMLSelectElement): Promise<void> {
    const next = list.value;
    if (onpick) return onpick(next);
    const made = await set(at, valueFrom(at, next));
    // A refusal leaves the setting as it was, and the list must say so too.
    if (!made) list.value = chosen;
  }
</script>

<Row {at}>
  <select aria-label={titleOf(at)} aria-describedby={describe(aboutOf(at), describedby)} value={chosen} onchange={(e) => void pick(e.currentTarget)}>
    {#each choices as choice (choice.value)}
      <option value={choice.value}>{choice.text}</option>
    {/each}
  </select>
</Row>

<style>
  /* The same list as the corners of the screen have (`art/CornerMap.svelte`): a list an engine does not know how to restyle draws its own,
     which reads as well. The row is lit by `Row`. */
  select {
    min-width: 160px;
    max-width: 100%;
    height: 28px;
    padding: 0 10px;
    border: 0;
    border-radius: 7px;
    font: inherit;
    color: var(--fg);
    background: var(--well);
    box-shadow: 0 0 0 1px var(--control-edge);
    cursor: default;
  }
  select:hover {
    background: var(--press);
  }
  select:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
  option {
    color: var(--fg);
    background: var(--page);
  }
  @supports (appearance: base-select) {
    select,
    select::picker(select) {
      appearance: base-select;
    }
    select {
      display: flex;
      align-items: center;
    }
    select::picker-icon {
      margin-left: auto;
      color: var(--fg-dim);
      scale: 0.8;
    }
    select::picker(select) {
      margin: 4px 0;
      padding: 4px;
      border: 0;
      border-radius: 10px;
      background: var(--page);
      box-shadow: var(--shadow-panel);
    }
    option {
      min-height: 26px;
      padding: 0 10px 0 6px;
      border-radius: 6px;
      gap: 6px;
      background: none;
    }
    option:hover,
    option:focus-visible {
      outline: 0;
      color: var(--accent-fg);
      background: var(--accent);
    }
  }

  @media (forced-colors: active) {
    select {
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    select:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
    select::picker(select) {
      border: 1px solid CanvasText;
    }
    option:hover,
    option:focus-visible {
      forced-color-adjust: none;
      color: HighlightText;
      background: Highlight;
    }
  }
</style>
