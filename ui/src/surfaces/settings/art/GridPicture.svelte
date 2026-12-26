<script lang="ts">
  import { pictureOf } from '../../../lib/grid/picture';
  import { t } from '../../../lib/strings';
  import type { GridFrame, ShellState } from '../../../lib/types';

  // The App Grid in small: the main display with the grid as the person has set it, drawn from the sums that the grid itself uses (`lib/grid/picture.ts`),
  // so that the number of icons, their size, the names, the dock and the frame are what the grid will do, and the caption says it in words.
  //
  //   <GridPicture {s} />                    the whole display, with its caption, of what is set now
  //   <GridPicture {s} frame="window" />     one card of the choice of the frame: the same grid in the other frame, without a caption
  //
  // It is a still drawing in the pixels of the display (the `viewBox` is the display), so that every distance in it is the distance on the display.
  // The wallpaper is one of our own, a night or a day by the scheme of the page, and is dimmed as much as the grid dims it (`appGrid.darkness`), or is
  // a plain colour. The glass of the window in the middle is a tint and an edge: the real glass is a lens, which a picture that never moves does not
  // pay for.

  let { s, frame }: { s: ShellState; frame?: GridFrame } = $props();

  const uid = $props.id();
  const card = $derived(frame !== undefined);
  const picture = $derived(pictureOf(s.displays.find((one) => one.primary) ?? s.displays[0], s.settings, frame));
  const shape = $derived(picture.plan.lay.shape);
  const sheet = $derived(picture.plan.lay.sheet);
  const shelf = $derived(picture.shelf);
  const night = $derived(s.appearance.theme === 'dark');
  const caption = $derived(t('settings.gridCaption', { columns: shape.columns, rows: shape.rows, count: shape.perPage }));

  /** The colours of the icons, in the order they come: the same ten again and again, as apps are of many kinds. Top and bottom of each. */
  const TINTS = [
    ['#ff7a70', '#e5484d'],
    ['#6cb0ff', '#2f6fe0'],
    ['#5fd48f', '#25a05a'],
    ['#ffc15a', '#ed8f1c'],
    ['#b88af0', '#7c45c9'],
    ['#6fd6d6', '#2597a8'],
    ['#ff8fc0', '#d94a8c'],
    ['#a6b0c4', '#6b7488'],
    ['#9bd75a', '#5fa02a'],
    ['#ffa07a', '#d9603a'],
  ] as const;
</script>

{#snippet drawing()}
  <svg
    viewBox="0 0 {picture.width} {picture.height}"
    width="100%"
    height="100%"
    preserveAspectRatio="xMidYMid meet"
    aria-hidden="true"
    focusable="false"
  >
    <defs>
      <linearGradient id="{uid}-night" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#1b1236" />
        <stop offset="0.42" stop-color="#4a2458" />
        <stop offset="0.66" stop-color="#b8605f" />
        <stop offset="1" stop-color="#ea9869" />
      </linearGradient>
      <linearGradient id="{uid}-day" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="#f7f9fd" />
        <stop offset="1" stop-color="#d4e1f3" />
      </linearGradient>
      <radialGradient id="{uid}-glow" cx="0.5" cy="0.5" r="0.5">
        <stop offset="0" stop-color="#ffc79a" stop-opacity="0.85" />
        <stop offset="1" stop-color="#ffc79a" stop-opacity="0" />
      </radialGradient>
      <linearGradient id="{uid}-dim" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stop-color="rgb(12 14 20)" stop-opacity={picture.dim?.top ?? 0} />
        <stop offset="1" stop-color="rgb(12 14 20)" stop-opacity={picture.dim?.bottom ?? 0} />
      </linearGradient>
      {#each TINTS as [top, bottom], i (i)}
        <linearGradient id="{uid}-t{i}" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color={top} />
          <stop offset="1" stop-color={bottom} />
        </linearGradient>
      {/each}
      {#if sheet}
        <clipPath id="{uid}-sheet"><rect x={sheet.x} y={sheet.y} width={sheet.width} height={sheet.height} rx="28" /></clipPath>
      {/if}
    </defs>

    {#if picture.dim === null}
      <rect class="plain" width={picture.width} height={picture.height} />
    {:else}
      <!-- A wallpaper drawn in a box of 100 by 70 and stretched to the display: its shapes are soft, which is what the grid makes of any wallpaper. -->
      <g transform="scale({picture.width / 100} {picture.height / 70})">
        {#if night}
          <rect width="100" height="70" fill="url(#{uid}-night)" />
          <circle cx="37" cy="27" r="27" fill="url(#{uid}-glow)" />
          <path d="M0 34 C10 27 22 24 34 30 S52 33 64 29 S86 24 100 32 L100 70 L0 70 Z" fill="#6c3a74" />
          <path d="M0 46 C18 37 38 50 64 42 S90 38 100 44 L100 70 L0 70 Z" fill="#3f2457" />
          <path d="M0 55 C24 52 50 58 80 54 S96 53 100 55 L100 70 L0 70 Z" fill="#1c1034" />
        {:else}
          <rect width="100" height="70" fill="url(#{uid}-day)" />
          <path d="M0 29 C18 21 44 35 70 27 S92 25 100 29 L100 70 L0 70 Z" fill="#bcd0ea" />
          <path d="M0 37 C24 29 50 45 80 35 S96 34 100 38 L100 70 L0 70 Z" fill="#86a4d6" />
          <path d="M0 45 C20 39 50 53 86 44 S98 44 100 46 L100 70 L0 70 Z" fill="#4d70b8" />
          <path d="M0 54 C26 50 54 58 90 53 S98 53 100 54 L100 70 L0 70 Z" fill="#2f4b92" />
        {/if}
      </g>
      <rect width={picture.width} height={picture.height} fill="url(#{uid}-dim)" />
    {/if}

    {#if sheet}
      <!-- The window in the middle: dark glass with a light edge, and a shadow that lifts it off the wallpaper (three layers, each wider, no blur). -->
      {#each [0, 1, 2] as layer (layer)}
        <rect
          class="lift"
          x={sheet.x - layer * 7}
          y={sheet.y + 14 - layer * 7}
          width={sheet.width + layer * 14}
          height={sheet.height + layer * 14}
          rx={28 + layer * 7}
        />
      {/each}
      <rect class="glass" x={sheet.x} y={sheet.y} width={sheet.width} height={sheet.height} rx="28" />
      <rect class="edge" x={sheet.x + 0.75} y={sheet.y + 0.75} width={sheet.width - 1.5} height={sheet.height - 1.5} rx="27.5" />
    {/if}

    <rect class="find" x={picture.find.x} y={picture.find.y} width={picture.find.width} height={picture.find.height} rx="9" />
    <circle class="ink" cx={picture.find.x + 18} cy={picture.find.y + 15} r="5" />
    <rect class="ink" x={picture.find.x + 32} y={picture.find.y + 13} width="62" height="6" rx="3" />

    {#each picture.cells as cell (cell.tint)}
      <rect
        x={cell.x}
        y={cell.y}
        width={cell.size}
        height={cell.size}
        rx={cell.size * 0.23}
        fill={cell.folder ? 'rgb(255 255 255 / 0.28)' : `url(#${uid}-t${cell.tint % TINTS.length})`}
      />
      {#if cell.folder}
        {#each [0, 1, 2, 3] as part (part)}
          <rect
            x={cell.x + cell.size * (0.16 + (part % 2) * 0.36)}
            y={cell.y + cell.size * (0.16 + Math.floor(part / 2) * 0.36)}
            width={cell.size * 0.32}
            height={cell.size * 0.32}
            rx={cell.size * 0.08}
            fill="url(#{uid}-t{(cell.tint + part + 1) % TINTS.length})"
          />
        {/each}
      {/if}
      {#if cell.name}
        <rect class="name" x={cell.name.x} y={cell.name.y} width={cell.name.width} height={cell.name.height} rx={cell.name.height / 2} />
      {/if}
    {/each}

    {#each picture.dots as dot, i (i)}
      <circle class={['dot', { first: i === 0 }]} cx={dot.x} cy={dot.y} r="4" />
    {/each}

    {#if shelf}
      {#if !shelf.bare}
        <rect class="shelf" x={shelf.rect.x} y={shelf.rect.y} width={shelf.rect.width} height={shelf.rect.height} rx={shelf.radius} />
      {/if}
      {#each shelf.icons as icon, i (i)}
        <rect x={icon.x} y={icon.y} width={icon.width} height={icon.height} rx={icon.width * 0.23} fill="url(#{uid}-t{(i * 3 + 1) % TINTS.length})" />
      {/each}
    {/if}
  </svg>
{/snippet}

{#if card}
  {@render drawing()}
{:else}
  <figure class="mini" style:--shape="{picture.width} / {picture.height}">
    <div class="picture">{@render drawing()}</div>
    <figcaption aria-live="polite" aria-atomic="true">{caption}</figcaption>
  </figure>
{/if}

<style>
  .mini {
    margin: 0 auto;
    width: min(100%, 360px);
    display: flex;
    flex-direction: column;
    gap: 7px;
    align-items: stretch;
  }
  .picture {
    aspect-ratio: var(--shape);
    overflow: hidden;
    border-radius: 9px;
    background: var(--well);
    box-shadow:
      0 0 0 0.5px var(--card-edge),
      0 0 0 1px var(--control-edge);
  }
  figcaption {
    text-align: center;
    font-size: 12px;
    line-height: 1.3;
    color: var(--fg-dim);
  }
  svg {
    display: block;
  }

  .plain {
    fill: rgb(22 24 30);
  }
  .lift {
    fill: rgb(0 0 0 / 0.1);
  }
  .glass {
    fill: rgb(26 28 36 / 0.62);
  }
  .edge {
    fill: none;
    stroke: rgb(255 255 255 / 0.26);
    stroke-width: 1.5;
  }
  .find {
    fill: rgb(255 255 255 / 0.14);
    stroke: rgb(255 255 255 / 0.2);
    stroke-width: 1;
  }
  .ink {
    fill: rgb(255 255 255 / 0.5);
  }
  .name {
    fill: rgb(255 255 255 / 0.74);
  }
  .dot {
    fill: rgb(255 255 255 / 0.4);
  }
  .dot.first {
    fill: rgb(255 255 255 / 0.92);
  }
  .shelf {
    fill: rgb(255 255 255 / 0.16);
    stroke: rgb(255 255 255 / 0.26);
    stroke-width: 1;
  }

  /* A picture is the thing that is looked at, so its colours are kept in a contrast theme; the frame around it is the page's. */
  @media (forced-colors: active) {
    svg {
      forced-color-adjust: none;
    }
    .picture {
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
  }
</style>
