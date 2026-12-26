<script lang="ts">
  import { pictureOf } from '../../../lib/search/picture';
  import { t } from '../../../lib/strings';
  import type { SearchLook, ShellState } from '../../../lib/types';

  // Search in small: the main display with the box as the person has set it, drawn from the sums that Search itself uses (`lib/search/picture.ts`, which
  // asks `searchBox` where the box lies), so that its size, its place, its rows and the preview beside its list are what Search will do, and the caption
  // says it in words.
  //
  //   <SearchPicture {s} />                    the whole display, with its caption, of what is set now
  //   <SearchPicture {s} look="preview" />     one card of the choice of the look: the box close up, in the other look, without a caption
  //
  // It is a still drawing in the pixels of the display (the `viewBox` is the display, or the box with room round it for a card), so that every distance in
  // it is the distance on the display. The wallpaper is one of our own, a night or a day by the scheme of the page. The glass of the box is a tint and an
  // edge: the real glass is a lens, which a picture that never moves does not pay for.

  let { s, look }: { s: ShellState; look?: SearchLook } = $props();

  const uid = $props.id();
  const card = $derived(look !== undefined);
  const picture = $derived(pictureOf(s.displays.find((one) => one.primary) ?? s.displays[0], s.settings, look));
  const { box, field, pane } = $derived(picture);
  const night = $derived(s.appearance.theme === 'dark');
  const view = $derived(card ? picture.close : { x: 0, y: 0, width: picture.width, height: picture.height });
  const caption = $derived(t(picture.pane ? 'settings.searchCaption.preview' : 'settings.searchCaption', { count: picture.lines.length }));

  /** The colours of the pictures of the rows, in the order they come. Top and bottom of each. */
  const TINTS = [
    ['#6cb0ff', '#2f6fe0'],
    ['#5fd48f', '#25a05a'],
    ['#ffc15a', '#ed8f1c'],
    ['#b88af0', '#7c45c9'],
    ['#a6b0c4', '#6b7488'],
    ['#ff8fc0', '#d94a8c'],
  ] as const;
</script>

{#snippet drawing()}
  <svg
    class={{ day: !night }}
    viewBox="{view.x} {view.y} {view.width} {view.height}"
    width="100%"
    height="100%"
    preserveAspectRatio="xMidYMid slice"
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
      {#each TINTS as [top, bottom], i (i)}
        <linearGradient id="{uid}-t{i}" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color={top} />
          <stop offset="1" stop-color={bottom} />
        </linearGradient>
      {/each}
    </defs>

    <!-- A wallpaper drawn in a box of 100 by 70 and stretched to what is seen. -->
    <g transform="translate({view.x} {view.y}) scale({view.width / 100} {view.height / 70})">
      {#if night}
        <rect width="100" height="70" fill="url(#{uid}-night)" />
        <circle cx="37" cy="27" r="14" fill="#fff0d4" opacity="0.8" />
        <path d="M0 34 C10 27 22 24 34 30 S52 33 64 29 S94 32 100 32 L100 70 L0 70 Z" fill="#6c3a74" />
        <path d="M0 46 C18 37 38 50 64 42 S94 44 100 44 L100 70 L0 70 Z" fill="#3f2457" />
        <path d="M0 55 C24 52 50 58 80 54 S94 55 100 55 L100 70 L0 70 Z" fill="#1c1034" />
      {:else}
        <rect width="100" height="70" fill="url(#{uid}-day)" />
        <path d="M0 29 C18 21 44 35 70 27 S94 29 100 29 L100 70 L0 70 Z" fill="#bcd0ea" />
        <path d="M0 37 C24 29 50 45 80 35 S94 38 100 38 L100 70 L0 70 Z" fill="#86a4d6" />
        <path d="M0 45 C20 39 50 53 86 44 S94 46 100 46 L100 70 L0 70 Z" fill="#4d70b8" />
        <path d="M0 54 C26 50 54 58 90 53 S94 54 100 54 L100 70 L0 70 Z" fill="#2f4b92" />
      {/if}
    </g>

    <!-- The menu bar, which the box sits under when it is asked to. A card has the bar across its width and none of what stands on it. -->
    <rect class="bar" x={view.x} y={picture.bar.y} width={view.width} height={picture.bar.height} />
    {#if !card}
      <circle class="ink" cx="22" cy={picture.bar.height / 2} r={picture.bar.height * 0.2} />
      {#each [46, 96, 134, 176] as x, i (i)}
        <rect class="ink" {x} y={picture.bar.height / 2 - 2.5} width={i === 0 ? 34 : 28} height="5" rx="2.5" />
      {/each}
      {#each [0, 1, 2] as i (i)}
        <rect class="ink" x={picture.width - 24 - i * 30} y={picture.bar.height / 2 - 3} width="18" height="6" rx="3" />
      {/each}
    {/if}

    <!-- The box: a shadow that lifts it off the wallpaper (three layers, each wider, in place of a blur), the glass and its edge. -->
    {#each [0, 1, 2] as layer (layer)}
      <rect class="lift" x={box.x - layer * 7} y={box.y + 12 - layer * 7} width={box.width + layer * 14} height={box.height + layer * 14} rx={18 + layer * 7} />
    {/each}
    <rect class="glass" x={box.x} y={box.y} width={box.width} height={box.height} rx="18" />
    <rect class="edge" x={box.x + 0.5} y={box.y + 0.5} width={box.width - 1} height={box.height - 1} rx="17.5" />

    <!-- The field: the symbol of the search and the line that stands for what is typed. -->
    <circle class="mark" cx={field.x + 29} cy={field.y + field.height / 2 - 1.5} r={field.height * 0.17} />
    <line class="mark" x1={field.x + 29 + field.height * 0.12} y1={field.y + field.height / 2 + field.height * 0.1} x2={field.x + 29 + field.height * 0.22} y2={field.y + field.height / 2 + field.height * 0.2} />
    <rect class="ink typed" x={field.x + 58} y={field.y + field.height / 2 - 4} width={Math.min(150, box.width * 0.25)} height="8" rx="4" />
    {#if picture.lines.length > 0}
      <rect class="rule" x={box.x} y={field.y + field.height} width={box.width} height="1" />
    {/if}

    {#each picture.lines as line, i (i)}
      {#if line.chosen}
        <rect class="chosen" x={line.rect.x} y={line.rect.y} width={line.rect.width} height={line.rect.height} rx="10" />
      {/if}
      <rect x={line.picture.x} y={line.picture.y} width={line.picture.width} height={line.picture.height} rx="7" fill="url(#{uid}-t{i % TINTS.length})" />
      <rect class={['name', { on: line.chosen }]} x={line.name.x} y={line.name.y} width={line.name.width} height={line.name.height} rx="3.5" />
      <rect class={['kind', { on: line.chosen }]} x={line.kind.x} y={line.kind.y} width={line.kind.width} height={line.kind.height} rx="3" />
    {/each}

    {#if pane}
      <!-- What is chosen, larger: its picture, its name and what is known of it. -->
      <rect class="rule" x={pane.x} y={pane.y} width="1" height={pane.height} />
      <rect x={pane.x + pane.width / 2 - 36} y={pane.y + 22} width="72" height="72" rx="16" fill="url(#{uid}-t0)" />
      <rect class="name" x={pane.x + pane.width / 2 - 62} y={pane.y + 112} width="124" height="9" rx="4.5" />
      <rect class="kind" x={pane.x + pane.width / 2 - 46} y={pane.y + 132} width="92" height="7" rx="3.5" />
      <rect class="kind" x={pane.x + pane.width / 2 - 38} y={pane.y + 150} width="76" height="7" rx="3.5" />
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
    width: min(100%, 400px);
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

  /* The colours are those of a night; `.day` has the ones of a day. A picture does not follow the page's tokens: it shows glass over a wallpaper. */
  .bar {
    fill: rgb(10 10 18 / 0.34);
  }
  .lift {
    fill: rgb(0 0 0 / 0.1);
  }
  .glass {
    fill: rgb(26 28 36 / 0.66);
  }
  .edge {
    fill: none;
    stroke: rgb(255 255 255 / 0.26);
    stroke-width: 1.5;
  }
  .ink {
    fill: rgb(255 255 255 / 0.55);
  }
  .typed {
    fill: rgb(255 255 255 / 0.8);
  }
  .mark {
    fill: none;
    stroke: rgb(255 255 255 / 0.62);
    stroke-width: 3;
    stroke-linecap: round;
  }
  .rule {
    fill: rgb(255 255 255 / 0.14);
  }
  .chosen {
    fill: var(--accent);
  }
  .name {
    fill: rgb(255 255 255 / 0.74);
  }
  .kind {
    fill: rgb(255 255 255 / 0.3);
  }
  .name.on,
  .kind.on {
    fill: rgb(255 255 255 / 0.92);
  }
  .kind.on {
    fill: rgb(255 255 255 / 0.62);
  }

  .day .bar {
    fill: rgb(255 255 255 / 0.5);
  }
  .day .lift {
    fill: rgb(20 30 60 / 0.1);
  }
  .day .glass {
    fill: rgb(248 249 252 / 0.76);
  }
  .day .edge {
    stroke: rgb(255 255 255 / 0.85);
  }
  .day .ink {
    fill: rgb(20 24 36 / 0.5);
  }
  .day .typed {
    fill: rgb(20 24 36 / 0.7);
  }
  .day .mark {
    stroke: rgb(20 24 36 / 0.55);
  }
  .day .rule {
    fill: rgb(20 24 36 / 0.12);
  }
  .day .name {
    fill: rgb(20 24 36 / 0.7);
  }
  .day .kind {
    fill: rgb(20 24 36 / 0.28);
  }
  .day .name.on {
    fill: rgb(255 255 255 / 0.95);
  }
  .day .kind.on {
    fill: rgb(255 255 255 / 0.66);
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
