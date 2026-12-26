<script lang="ts">
  import type { Snippet } from 'svelte';
  import { set } from '../../../lib/settings/change.svelte';
  import { entryOf } from '../../../lib/settings/table';
  import { tabStop } from '../../../lib/roving';
  import { t, type StringKey } from '../../../lib/strings';
  import { aboutOf, arrows, choicesOf, describe, titleOf, valueNow, type Choice } from './at';
  import Row from './Row.svelte';

  // Round samples of colour, the chosen one ringed and ticked, each with its name below. A radio group like `Cards`: Tab stops on the chosen
  // sample only, the arrow keys move and choose, and samples that have no room go to the next line.
  //
  //   <Swatches at="appearance.accent" colours={{ windows: s.accent }} />
  //   <Swatches at="wallpaper.palette" words={['blue', 'green']} />
  //
  // The colours come from the table (`colours` of the setting); `colours` here adds to them or replaces them, for a colour that only the
  // page knows (the Windows accent, which is the person's own). A word with no colour is drawn by `sample`, if given, in a plain disc (a
  // symbol or a picture of its own, such as "the colour of the wallpaper"); with neither it is drawn as an empty ring. A choice that stands
  // for several settings passes `title`, `choices`, `on` and `onpick` as `Cards` does, and a row by its name can be told which word is `on`, as
  // there. The sample is hidden from screen readers, which read
  // the name; a colour is never the only thing that tells the samples apart. In a contrast theme the samples keep their colours.

  type Drawn = { colours?: Readonly<Record<string, string>>; sample?: Snippet<[string]> };
  type ByName = Drawn & { at: string; words?: readonly string[]; on?: string | null; onpick?: (word: string) => void; title?: never; choices?: never };
  type ByHand = Drawn & { title: StringKey; choices: readonly Choice[]; on: string | null; onpick: (word: string) => void; at?: never; words?: never };

  let { at, words, title, choices, on, onpick, colours, sample }: ByName | ByHand = $props();

  const swatches = $derived<readonly Choice[]>(at === undefined ? (choices ?? []) : choicesOf(at, words));
  const chosen = $derived(at === undefined || on !== undefined ? on : valueNow(at));
  const stop = $derived(tabStop(swatches.map((swatch) => swatch.value === chosen)));
  const label = $derived(at === undefined ? (title ? t(title) : '') : titleOf(at));
  const own = $derived({ ...(at === undefined ? {} : (entryOf(at)?.colours ?? {})), ...colours });

  function pick(word: string): void {
    if (onpick) onpick(word);
    else if (at !== undefined) void set(at, word);
  }
</script>

<Row {at} {title} wide>
  <div class="swatches" role="radiogroup" aria-label={label} aria-describedby={at === undefined ? undefined : describe(aboutOf(at))}>
    {#each swatches as swatch, i (swatch.value)}
      <button
        role="radio"
        aria-checked={swatch.value === chosen}
        tabindex={stop === i ? 0 : -1}
        class={{ swatch: true, on: swatch.value === chosen }}
        onclick={() => pick(swatch.value)}
        onkeydown={arrows}
      >
        <span class={['disc', { plain: own[swatch.value] === undefined }]} style:background-color={own[swatch.value]} aria-hidden="true">
          {#if own[swatch.value] === undefined && sample}{@render sample(swatch.value)}{/if}
          {#if swatch.value === chosen}
            <svg class="tick" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
              <path d="M4 8.4 6.8 11 12 5.2" />
            </svg>
          {/if}
        </span>
        <span class="name">{swatch.text}</span>
      </button>
    {/each}
  </div>
</Row>

<style>
  .swatches {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(64px, 1fr));
    gap: 12px 8px;
    padding: 4px 0 2px;
  }
  .swatch {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 0;
    text-align: center;
    border-radius: 10px;
    outline-offset: 4px;
  }
  .disc {
    position: relative;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    overflow: hidden;
    border-radius: 50%;
    box-shadow:
      0 0 0 0.5px var(--card-edge),
      0 0 0 1px var(--control-edge);
  }
  /* A word that has no colour of its own: an empty ring, unless the page draws something in it. */
  .disc.plain {
    background: var(--well);
  }
  /* The ring of the chosen sample is the card's colour and then the accent, so that it stands out from a disc of any colour and from the card. */
  .swatch.on .disc {
    box-shadow:
      0 0 0 2px var(--card),
      0 0 0 4px var(--accent);
  }
  /* The mark that says which is chosen, as on the cards: a small disc of the accent under a tick in the accent's own text colour, so that it can be
     read on a pale sample and on one of several colours. On the sample of the accent itself the ground cannot be seen, and need not be. It has a
     place of its own (`position`), or a sample that the page draws would lie over it. */
  .tick {
    position: relative;
    padding: 1px;
    border-radius: 50%;
    background: var(--accent);
    fill: none;
    stroke: var(--accent-fg);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .disc.plain .tick {
    box-shadow: 0 0 0 1.5px var(--card);
  }
  .name {
    font-size: 12px;
    line-height: 1.3;
    color: var(--fg-dim);
    overflow-wrap: anywhere;
  }
  .swatch.on .name {
    color: var(--fg);
    font-weight: 600;
  }

  @media (forced-colors: active) {
    .disc {
      forced-color-adjust: none;
      box-shadow: none;
      outline: 1px solid CanvasText;
    }
    .swatch.on .disc {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
    .disc.plain {
      background: Canvas;
    }
    .tick {
      background: Highlight;
      stroke: HighlightText;
      box-shadow: 0 0 0 1.5px Canvas;
    }
    .name,
    .swatch.on .name {
      color: CanvasText;
    }
  }
</style>
