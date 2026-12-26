<script lang="ts">
  import type { Tile } from '../../lib/grid/arrange';
  import { cellAt, paginate, type GridShape } from '../../lib/grid/layout';
  import { t } from '../../lib/strings';
  import Picture from './Picture.svelte';

  // The places of the App Grid, or of an open folder, in pages with a dot for each. What happens to them is the business of `Grid.svelte`.
  // Without names under the icons (`shape.names`) the name of the icon that is pointed at or picked shows, and stays in the tree for a screen reader.

  interface Props {
    /** The beginning of the ids: `<id>-list`, and `<id>-<i>` for the option `i`. (`app` alone is the page's own.) */
    id: string;
    label: string;
    tiles: readonly Tile[];
    shape: GridShape;
    page: number;
    /** The one that the keyboard has picked, or -1. */
    selected: number;
    /** The key of the one that the pointer holds: its place is kept free. */
    held: string | null;
    /** The key of the one that would take it. */
    into: string | null;
    /** The person is moving something, so the others glide to where they go. */
    arranging: boolean;
    pixels: number;
    broken: ReadonlySet<string>;
    onbroken: (id: string) => void;
    onpick: (tile: Tile, e: MouseEvent) => void;
    onturn: (page: number) => void;
  }
  let { id, label, tiles, shape, page, selected, held, into, arranging, pixels, broken, onbroken, onpick, onturn }: Props = $props();

  const pages = $derived(paginate(tiles, shape.perPage));

  /** The position of the tile `i` of page `p` in the whole list. */
  const indexOf = (p: number, i: number) => p * shape.perPage + i;
  const placeOf = (i: number) => {
    const { x, y } = cellAt(i, shape);
    return `translate(${x}px, ${y}px)`;
  };
  /** A folder says what it is, and how much is in it. */
  const labelOf = (tile: Tile) =>
    tile.kind === 'app' ? undefined : t(tile.apps.length === 1 ? 'grid.folder.label.one' : 'grid.folder.label', { name: tile.name, count: tile.apps.length });
</script>

<div class={['board', { bare: !shape.names }]} style:--columns={shape.columns} style:--rows={shape.rows}>
  <div class="viewport">
    <!-- The listbox is the strip of pages. Only the page in view is exposed (the others are hidden and inert), so each option says where
         it stands in the whole list. With nothing to list there is no listbox at all: an empty one would still be offered to a screen
         reader, while the field says the list is closed. -->
    {#if tiles.length > 0}
      <div class="pages" id="{id}-list" role="listbox" aria-label={label} style:transform="translateX({page * -100}%)">
        {#each pages as items, p (p)}
          <div class="page" aria-hidden={p !== page} inert={p !== page}>
            <!-- Icons are asked for only near the page in view. -->
            {#if Math.abs(p - page) <= 1}
              <div class={['cells', { arranging }]}>
                {#each items as tile, i (tile.key)}
                  <button
                    class={['place', { selected: indexOf(p, i) === selected, held: tile.key === held, into: tile.key === into }]}
                    role="option"
                    id="{id}-{indexOf(p, i)}"
                    data-key={tile.key}
                    aria-label={labelOf(tile)}
                    aria-selected={indexOf(p, i) === selected}
                    aria-posinset={indexOf(p, i) + 1}
                    aria-setsize={tiles.length}
                    tabindex="-1"
                    style:transform={placeOf(i)}
                    onclick={(e) => onpick(tile, e)}
                  >
                    <span class="picture"><Picture {tile} {pixels} {broken} {onbroken} /></span>
                    <!-- The tooltip is on the name, which is cut short when it is long: on the button it would also become the button's
                         description, the same words read twice. -->
                    <span class="name" dir="auto" title={tile.name}>{tile.name}</span>
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>

  {#if pages.length > 1}
    <div class="dots" role="tablist" aria-label={t('grid.pages')}>
      {#each pages as _, p (p)}
        <button
          class={['dot', { current: p === page }]}
          role="tab"
          tabindex="-1"
          aria-selected={p === page}
          aria-label={t('grid.page', { page: p + 1, pages: pages.length })}
          onclick={() => onturn(p)}
        ></button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .board,
  .viewport {
    position: absolute;
    inset: 0;
  }
  .viewport {
    overflow: hidden;
  }
  .pages {
    display: flex;
    height: 100%;
    transition: transform 0.46s var(--ease-out);
  }
  .page {
    flex: 0 0 100%;
    display: grid;
    place-items: center;
  }
  .cells {
    position: relative;
    width: calc(var(--columns) * var(--cell-w));
    height: calc(var(--rows) * var(--cell-h));
  }

  .place {
    position: absolute;
    left: 0;
    top: 0;
    width: var(--cell-w);
    height: var(--cell-h);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-start;
    gap: 9px;
    /* `CELL_TOP` in lib/grid/layout.ts. */
    padding-top: 12px;
    border-radius: 16px;
  }
  .arranging .place {
    transition: transform 0.24s var(--ease-out);
  }
  /* It is under the pointer (`.ghost` in Grid.svelte), and its place stays free. */
  .place.held {
    visibility: hidden;
  }

  .picture {
    position: relative;
    flex: none;
    width: var(--icon);
    height: var(--icon);
    transition: transform 0.14s var(--ease-press);
  }
  .place:active .picture {
    transform: scale(0.93);
    filter: brightness(0.82);
  }
  /* What is held would go in here: a plate grows behind the icon, or the folder grows. */
  .picture::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 26%;
    background: rgb(255 255 255 / 0.3);
    opacity: 0;
    transform: scale(0.7);
    transition:
      transform 0.18s var(--ease-out),
      opacity 0.12s linear;
  }
  .into .picture {
    transform: scale(0.86);
  }
  .into .picture::before {
    opacity: 1;
    transform: scale(1.34);
  }
  .picture > :global(*) {
    position: relative;
  }

  /* The only cue for what Enter opens, so it has to be seen: a white ring is 3.2:1 or better against the
     blurred wallpaper under the overlay, where the old 0.5px hairline was 1.2:1. Pointer users never see it. */
  .place.selected {
    background: rgb(255 255 255 / 0.16);
    box-shadow: inset 0 0 0 2px #fff;
  }
  /* Names that are off are still there, for a screen reader and for the tooltip; they show under the icon that is pointed at or picked. */
  .bare .name {
    opacity: 0;
    transition: opacity 0.12s linear;
  }
  .bare .place:hover .name,
  .bare .place.selected .name {
    opacity: 1;
  }
  .name {
    max-width: calc(var(--cell-w) - 14px);
    min-width: 0;
    overflow-x: clip;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12.5px;
    text-shadow:
      0 0 1px rgb(0 0 0 / 0.5),
      0 1px 3px rgb(0 0 0 / 0.45);
  }

  .dots {
    position: absolute;
    left: 50%;
    bottom: var(--dots, -34px);
    transform: translateX(-50%);
    display: flex;
    padding: 4px 8px;
    border-radius: 12px;
  }
  /* 24px wide and no gap between: the target is as wide as the pitch, so a pointer cannot miss between two. */
  .dot {
    width: 24px;
    height: 18px;
    display: grid;
    place-items: center;
  }
  .dot::before {
    content: '';
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: rgb(255 255 255 / 0.34);
    transition: background-color 0.2s linear;
  }
  .dot:hover::before {
    background: rgb(255 255 255 / 0.6);
  }
  .dot.current::before {
    background: #fff;
  }

  /* Windows contrast themes: the picked app is a thick ring, and the dots are one colour in three strengths. */
  @media (forced-colors: active) {
    .place.selected {
      background: none;
      box-shadow: none;
      outline: 3px solid Highlight;
      outline-offset: -3px;
    }
    .picture::before {
      background: none;
      outline: 3px solid Highlight;
    }
    /* All three by name: above, the dot of the page that shows and the one under the pointer have a white of their own, which cannot be seen in a light
       theme. */
    .dot::before,
    .dot:hover::before,
    .dot.current::before {
      forced-color-adjust: none;
      background: CanvasText;
    }
    .dot::before {
      opacity: 0.5;
    }
    .dot:hover::before {
      opacity: 0.75;
    }
    .dot.current::before {
      opacity: 1;
    }
  }
</style>
