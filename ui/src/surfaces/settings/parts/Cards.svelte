<script lang="ts">
  import type { Snippet } from 'svelte';
  import { set } from '../../../lib/settings/change.svelte';
  import { tabStop } from '../../../lib/roving';
  import { t, type StringKey } from '../../../lib/strings';
  import { aboutOf, arrows, arrowsFocus, choicesOf, describe, titleOf, valueNow, type Choice } from './at';
  import Row from './Row.svelte';

  // A picture for each choice, the chosen one ringed and ticked, its name below. A radio group: Tab stops on the chosen card only (on the
  // first when none is chosen), the arrow keys move and choose, and a card that has no room goes to the next line.
  //
  //   {#snippet drawing(word)}<MaterialPicture {word} />{/snippet}
  //   <Cards at="appearance.material" picture={drawing} />
  //
  // For a choice that stands for several settings (a ready-made style), there is no one name to give: pass the row's `title`, the `choices`,
  // which is `on` now (null when none is, as when the person has changed something since) and what `onpick` does.
  //
  //   <Cards title="settings.style" choices={styles} on={current} onpick={apply} picture={drawing} />
  //
  // Such a row can still have a place in the index (it is found, and a link into Settings lights it) if it is given the `row` it is there by: its title and
  // note are then those of that place, and `title` is left out.
  //
  //   <Cards row="dock.look" choices={looks} on={current} onpick={apply} picture={drawing} />
  //
  // `picture` draws one card from its word and is hidden from screen readers, which read the name. Draw it for a box of 10 to 7 that fills
  // the whole width (svg with a viewBox of 100 by 70 and `width: 100%; height: 100%`): the card is at least 112 px wide, so four stand beside
  // each other in the window of 880 by 620. `words` offers some of the table's words, in the order given. Colours of the picture are kept in a
  // contrast theme, because a picture is the thing chosen; the card gets a plain frame there.
  //
  // Few choices can be large, and a picture can have a shape of its own: `across` says how many stand beside each other while there is room,
  // `shape` how wide and high the picture is. `say` gives a card its whole name for a screen reader when the words below it leave something
  // out ("Ridges, rose, dark"). A row by its name can also be told which card is `on` (null for none) and what `onpick` does, where a click
  // changes more than the one setting:
  //
  //   <Cards at="wallpaper.design" across={2} shape="16 / 10" say={nameOf} on={ours} onpick={putUp} picture={drawing} />
  //
  // `focusOnly` is for cards whose choice is a big step (a ready-made style moves twenty settings): the arrow keys then only move the focus (Tab
  // stops on the card that has it), and Space or Enter, as for any button, makes the choice.

  type Drawn = { picture: Snippet<[string]>; across?: number; shape?: string; say?: (word: string) => string; focusOnly?: boolean };
  type ByName = Drawn & { at: string; words?: readonly string[]; on?: string | null; onpick?: (word: string) => void; title?: never; row?: never; choices?: never };
  type ByHand = Drawn & {
    title?: StringKey;
    row?: string;
    choices: readonly Choice[];
    on: string | null;
    onpick: (word: string) => void;
    at?: never;
    words?: never;
  };

  let { at, words, title, row, choices, on, onpick, picture, across, shape, say, focusOnly = false }: ByName | ByHand = $props();

  const cards = $derived<readonly Choice[]>(at === undefined ? (choices ?? []) : choicesOf(at, words));
  const chosen = $derived(at === undefined || on !== undefined ? on : valueNow(at));
  /** With `focusOnly` the card that was focused last, which is where Tab comes back to; else the one that is chosen. */
  let held = $state<string | null>(null);
  const stop = $derived.by(() => {
    const at = focusOnly ? cards.findIndex((card) => card.value === held) : -1;
    return at >= 0 ? at : tabStop(cards.map((card) => card.value === chosen));
  });
  /** The name the row has in the index, for the one that stands for several settings and has a place of its own. */
  const named = $derived(at ?? row);
  const label = $derived(named !== undefined ? titleOf(named) : title ? t(title) : '');

  function pick(word: string): void {
    if (onpick) onpick(word);
    else if (at !== undefined) void set(at, word);
  }
</script>

<Row at={named} {title} wide>
  <div
    class={{ cards: true, counted: across !== undefined }}
    role="radiogroup"
    aria-label={label}
    aria-describedby={named === undefined ? undefined : describe(aboutOf(named))}
    style:--across={across}
    style:--shape={shape}
  >
    {#each cards as card, i (card.value)}
      <button
        role="radio"
        aria-checked={card.value === chosen}
        aria-label={say?.(card.value)}
        tabindex={stop === i ? 0 : -1}
        class={{ card: true, on: card.value === chosen }}
        onclick={() => pick(card.value)}
        onfocus={() => (held = card.value)}
        onkeydown={focusOnly ? arrowsFocus : arrows}
      >
        <span class="picture" aria-hidden="true">
          {@render picture(card.value)}
          {#if card.value === chosen}
            <svg class="tick" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
              <path d="M4 8.4 6.8 11 12 5.2" />
            </svg>
          {/if}
        </span>
        <span class="name">{card.text}</span>
      </button>
    {/each}
  </div>
</Row>

<style>
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(112px, 1fr));
    gap: 14px 12px;
    padding: 4px 0 2px;
  }
  /* So many beside each other as long as each keeps 104 px, and as many as fit below that. The tenth of a pixel is for the rounding: without
     it the last card of a full line could go to the next. */
  .cards.counted {
    grid-template-columns: repeat(auto-fill, minmax(max(104px, (100% - (var(--across) - 1) * 12px) / var(--across) - 0.1px), 1fr));
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
    min-width: 0;
    padding: 0;
    text-align: center;
    border-radius: 10px;
    /* The ring around a picture is outside it and the keyboard ring is outside that, so that neither covers the other. */
    outline-offset: 5px;
  }
  .picture {
    position: relative;
    display: block;
    aspect-ratio: var(--shape, 10 / 7);
    overflow: hidden;
    border-radius: 8px;
    background: var(--well);
    box-shadow:
      0 0 0 0.5px var(--card-edge),
      0 0 0 1px var(--control-edge);
  }
  .picture :global(svg:not(.tick)),
  .picture :global(img) {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .card.on .picture {
    box-shadow: 0 0 0 3px var(--accent);
  }

  /* The mark that says which is chosen: the accent with its own text colour, and a ring of the card's colour, so that it stands out on any
     picture. */
  .tick {
    position: absolute;
    right: 6px;
    bottom: 6px;
    padding: 2px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 1.5px var(--card);
    fill: none;
    stroke: var(--accent-fg);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .name {
    font-size: 12px;
    line-height: 1.3;
    color: var(--fg-dim);
    overflow-wrap: anywhere;
  }
  .card.on .name {
    color: var(--fg);
    font-weight: 600;
  }

  @media (forced-colors: active) {
    .picture {
      forced-color-adjust: none;
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
    .card.on .picture {
      outline: 3px solid Highlight;
      outline-offset: 0;
    }
    .tick {
      forced-color-adjust: none;
      background: Highlight;
      stroke: HighlightText;
      box-shadow: 0 0 0 1.5px Canvas;
    }
    .name,
    .card.on .name {
      color: CanvasText;
    }
  }
</style>
