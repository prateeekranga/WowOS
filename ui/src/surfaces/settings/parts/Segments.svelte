<script lang="ts">
  import { set } from '../../../lib/settings/change.svelte';
  import { tabStop } from '../../../lib/roving';
  import { aboutOf, arrows, choicesOf, describe, titleOf, valueNow, type Choice } from './at';
  import Row from './Row.svelte';

  // A row with a segmented control: a few words side by side, one of them chosen. A radio group, so Tab stops on the chosen segment only
  // (the first when none is chosen) and the arrow keys move and choose.
  //
  //   <Segments at="dock.autoHide" />
  //   <Segments at="dock.position" words={['left', 'bottom', 'right']} />
  //   <Segments at="search.shortcut" options={chordOptions('search.shortcut')} describedby="shortcut-status" />
  //   <Segments at="windows.theme" options={themes} value={s.appearance.theme} onpick={(theme) => act('toggle-theme')} />
  //
  // The words and their names come from the table and the place of the row. `words` says which of them and in what order, when a page offers
  // fewer or puts them in the order of the screen. `options` takes the place of both for what is no word of the table (keys to press, the
  // names of web engines). `describedby` is the id of more text that explains the choice. `value` and `onpick` are for a row that is no
  // setting (the theme of Windows): what is chosen, and what to do on a choice, which is otherwise to write the setting. `wide` puts the segments
  // below the words, for a row of many.

  let {
    at,
    words,
    options,
    describedby,
    value,
    onpick,
    wide = false,
  }: {
    at: string;
    words?: readonly string[];
    options?: readonly Choice[];
    describedby?: string;
    value?: string;
    onpick?: (value: string) => void;
    wide?: boolean;
  } = $props();

  const choices = $derived(options ?? choicesOf(at, words));
  const chosen = $derived(value ?? valueNow(at));
  const stop = $derived(tabStop(choices.map((choice) => choice.value === chosen)));
</script>

<Row {at} {wide}>
  <div class="segments" role="radiogroup" aria-label={titleOf(at)} aria-describedby={describe(aboutOf(at), describedby)}>
    {#each choices as choice, i (choice.value)}
      <button
        role="radio"
        aria-checked={choice.value === chosen}
        tabindex={stop === i ? 0 : -1}
        class={{ on: choice.value === chosen }}
        onclick={() => (onpick ? onpick(choice.value) : void set(at, choice.value))}
        onkeydown={arrows}
      >
        {choice.text}
      </button>
    {/each}
  </div>
</Row>

<style>
  /* --control-edge: a 1px ring just outside the control and inside the selected segment, invisible in the dark scheme (see Switch). */
  /* A word is never broken over two lines inside its 24 px segment (a page zoomed to 125% did that to "Same as everything"): when the
     segments do not fit in one line, they go on to the next. */
  .segments {
    display: flex;
    flex-wrap: wrap;
    max-width: 100%;
    padding: 2px;
    border-radius: 8px;
    background: var(--well);
    box-shadow: 0 0 0 1px var(--control-edge);
  }
  .segments button {
    flex: none;
    height: 24px;
    padding: 0 12px;
    border-radius: 6px;
    color: var(--fg-dim);
    white-space: nowrap;
  }
  .segments button.on {
    color: var(--fg);
    background: var(--page);
    box-shadow:
      0 1px 2px rgb(0 0 0 / 0.2),
      0 0 0 0.5px var(--card-edge),
      inset 0 0 0 1px var(--control-edge);
  }

  @media (forced-colors: active) {
    .segments {
      box-shadow: none;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .segments button.on {
      forced-color-adjust: none;
      background: Highlight;
      color: HighlightText;
      box-shadow: none;
    }
  }
</style>
