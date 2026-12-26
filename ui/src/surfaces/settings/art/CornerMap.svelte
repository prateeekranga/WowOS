<script lang="ts">
  import { wordsOf } from '../../../lib/settings/table';
  import type { Corner, CornerAction, DockPosition } from '../../../lib/types';
  import { labelOf, titleOf } from '../parts/at';

  // A small drawing of the screen with a list at each of its corners, to choose what the pointer does when it is pushed there. Each list is the
  // row of its corner (`corners.topLeft` and the others in the index), and carries its name.

  let {
    corners,
    dock,
    onpick,
  }: {
    corners: Record<Corner, CornerAction>;
    dock: DockPosition;
    onpick: (corner: Corner, action: CornerAction) => void;
  } = $props();

  /** In the order they are read and reached with the Tab key. */
  const order: Corner[] = ['topLeft', 'topRight', 'bottomLeft', 'bottomRight'];
</script>

<div class="corners">
  <div class="screen" aria-hidden="true">
    <span class="bar"></span>
    <span class={['shelf', dock]}></span>
    {#each order as corner (corner)}
      <span class={['spot', corner, { on: corners[corner] !== 'none' }]}></span>
    {/each}
  </div>
  {#each order as corner (corner)}
    <select
      class={corner}
      data-at="corners.{corner}"
      aria-label={titleOf(`corners.${corner}`)}
      value={corners[corner]}
      onchange={(e) => onpick(corner, e.currentTarget.value as CornerAction)}
    >
      {#each wordsOf(`corners.${corner}`) as action (action)}
        <option value={action}>{labelOf(`corners.${corner}`, action)}</option>
      {/each}
    </select>
  {/each}
</div>

<style>
  .corners {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 200px minmax(0, 1fr);
    grid-template-rows: 1fr 1fr;
    gap: 0 14px;
    padding: 18px 14px;
  }

  .screen {
    grid-area: 1 / 2 / 3 / 3;
    position: relative;
    aspect-ratio: 16 / 10;
    border-radius: 9px;
    overflow: hidden;
    background: linear-gradient(155deg, #7f8da8, #46516a);
    box-shadow:
      0 0 0 3px #23262d,
      0 0 0 4px rgb(255 255 255 / 0.14),
      0 6px 14px rgb(0 0 0 / 0.2);
  }
  .bar {
    position: absolute;
    inset: 0 0 auto;
    height: 8px;
    background: rgb(255 255 255 / 0.3);
  }
  .shelf {
    position: absolute;
    border-radius: 4px;
    background: rgb(255 255 255 / 0.42);
  }
  .shelf.bottom {
    left: 28%;
    right: 28%;
    bottom: 5px;
    height: 11px;
  }
  .shelf.left,
  .shelf.right {
    top: 30%;
    bottom: 24%;
    width: 11px;
  }
  .shelf.left {
    left: 5px;
  }
  .shelf.right {
    right: 5px;
  }

  /* A quarter of a disc in the corner, there while the corner does something. */
  .spot {
    position: absolute;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 2px rgb(255 255 255 / 0.9);
    opacity: 0;
    scale: 0.4;
    transition:
      opacity 0.18s,
      scale 0.22s var(--ease-out);
  }
  .spot.on {
    opacity: 1;
    scale: 1;
  }
  .spot.topLeft,
  .spot.topRight {
    top: -9px;
  }
  .spot.bottomLeft,
  .spot.bottomRight {
    bottom: -9px;
  }
  .spot.topLeft,
  .spot.bottomLeft {
    left: -9px;
  }
  .spot.topRight,
  .spot.bottomRight {
    right: -9px;
  }

  select.topLeft {
    grid-area: 1 / 1;
  }
  select.topRight {
    grid-area: 1 / 3;
  }
  select.bottomLeft {
    grid-area: 2 / 1;
  }
  select.bottomRight {
    grid-area: 2 / 3;
  }
  select.bottomLeft,
  select.bottomRight {
    align-self: end;
  }

  /* An engine that does not know a list of this kind draws its own, which reads as well. */
  select {
    min-width: 0;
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
  /* A link to this corner lights its list for a moment (see `lib/settings/reveal.ts`); the other rows are lit by `Row`. */
  select {
    transition: box-shadow 0.5s ease;
  }
  select:global([data-lit]) {
    box-shadow:
      0 0 0 1px var(--control-edge),
      0 0 0 5px color-mix(in srgb, var(--accent) 35%, transparent);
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

  @media (max-width: 620px) {
    .corners {
      grid-template-columns: 1fr 1fr;
      grid-template-rows: auto auto auto;
      gap: 12px;
    }
    .screen {
      grid-area: 1 / 1 / 2 / 3;
      width: 200px;
      justify-self: center;
    }
    select.topLeft {
      grid-area: 2 / 1;
    }
    select.topRight {
      grid-area: 2 / 2;
    }
    select.bottomLeft {
      grid-area: 3 / 1;
    }
    select.bottomRight {
      grid-area: 3 / 2;
    }
  }

  @media (forced-colors: active) {
    .screen {
      background: Canvas;
      outline: 1px solid CanvasText;
    }
    .bar,
    .shelf {
      forced-color-adjust: none;
      background: GrayText;
    }
    .spot.on {
      forced-color-adjust: none;
      background: Highlight;
    }
    select {
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    select:global([data-lit]) {
      outline: 3px solid Highlight;
      outline-offset: 2px;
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
