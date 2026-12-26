<script lang="ts">
  import { stacks } from '../../../lib/bar/clock';
  import type { BarLook, ShellState } from '../../../lib/types';

  // The menu bar in small, in one of its two looks, with what is set: how high it is, whether the standard menus are there, how many symbols stand at the
  // right end and how far apart, and whether the time has its date beside it or under it. One card of the choice of the shape, as the display's top edge.
  //
  //   <BarPicture {s} look="rounded" />
  //
  // It is a drawing and not a measure: the bar is much wider than a card, so the parts are drawn in blocks whose number and gaps are the real ones, and whose
  // height follows the bar's from 22 to 40. The glass is a tint and a hairline: the real glass is a lens, which a picture that never moves does not pay for.

  let { s, look }: { s: ShellState; look: BarLook } = $props();

  const uid = $props.id();
  const cfg = $derived(s.settings.bar);
  const night = $derived(s.appearance.theme === 'dark');
  const rounded = $derived(look === 'rounded');

  /** The viewBox is 200 by 36. The bar is 8 high at the lowest and 13 at the highest, and a piece of the rounded look lies 1 inside it. */
  const WIDE = 200;
  const high = $derived(8 + ((cfg.height - 22) / 18) * 5);
  const INSET = 1;
  const pieceHigh = $derived(high - 2 * INSET);
  const radius = $derived(Math.min(4, pieceHigh / 2));
  /** The part of the bar that is a piece: a block's own padding is 2 on each side. */
  const PAD = 2;
  /** The room between two blocks of the right end: the real spacing of 8 to 24 pixels, drawn at a fifth. */
  const gap = $derived(cfg.spacing / 5);

  /** Blocks of the left end: the mark, the name of the app, and the menus when they are there. Each is `[width, strong]`. */
  const left = $derived<[number, boolean][]>([[4, true], [15, true], ...(cfg.standardMenus ? ([[7, false], [9, false], [9, false], [11, false]] as [number, boolean][]) : [])]);
  /** Blocks of the right end, in the person's order: a symbol is 4 wide, the battery and the language 7. The clock is last. */
  const two = $derived(stacks(cfg.clockStacked, cfg.clockDate, cfg.height));
  const clockWide = $derived(!cfg.clockDate ? 12 : two ? 13 : 26);
  const right = $derived<[number, boolean][]>([
    ...cfg.items.map((id): [number, boolean] => [id === 'battery' || id === 'language' ? 7 : id === 'playing' ? 12 : 4, false]),
    [clockWide, true],
  ]);

  const widthOf = (blocks: [number, boolean][], between: number) => blocks.reduce((sum, [width]) => sum + width, 0) + between * (blocks.length - 1);
  const leftWide = $derived(widthOf(left, 2.4) + 2 * PAD);
  const rightWide = $derived(widthOf(right, gap) + 2 * PAD);
  /** Rounded: where the right piece starts, with the wallpaper between it and the left one. */
  const rightAt = $derived(WIDE - INSET - rightWide);

  /** The blocks of one end, laid from `from` to the right, in the middle of the bar's height. */
  function laid(blocks: [number, boolean][], from: number, between: number) {
    let x = from;
    return blocks.map(([width, strong]) => {
      const block = { x, width, strong };
      x += width + between;
      return block;
    });
  }
  const leftBlocks = $derived(laid(left, INSET + PAD + (rounded ? 0 : 1), 2.4));
  const rightBlocks = $derived(laid(right, (rounded ? rightAt : WIDE - rightWide) + PAD, gap));
  const mid = $derived(high / 2);
</script>

<svg class={{ day: !night }} viewBox="0 0 {WIDE} 36" width="100%" height="100%" preserveAspectRatio="xMidYMin slice" aria-hidden="true" focusable="false">
  <defs>
    <linearGradient id="{uid}-night" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#1b1236" />
      <stop offset="0.5" stop-color="#4a2458" />
      <stop offset="0.8" stop-color="#b8605f" />
      <stop offset="1" stop-color="#ea9869" />
    </linearGradient>
    <linearGradient id="{uid}-day" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#e4ebf7" />
      <stop offset="1" stop-color="#c2d1ea" />
    </linearGradient>
  </defs>

  <!-- The wallpaper, a night or a day by the scheme of the page, so that the gap of the rounded look is seen to let it through. -->
  <rect width={WIDE} height="36" fill="url(#{uid}-{night ? 'night' : 'day'})" />
  <g transform="translate(0 -12)">
    {#if night}
      <circle cx="140" cy="29" r="7" fill="#fff0d4" opacity="0.8" />
      <path d="M0 30 C25 24 55 28 88 25 S160 22 200 28 L200 48 L0 48 Z" fill="#6c3a74" />
      <path d="M0 38 C38 33 75 41 125 36 S175 34 200 37 L200 48 L0 48 Z" fill="#3f2457" />
    {:else}
      <path d="M0 28 C38 22 75 32 125 26 S175 24 200 27 L200 48 L0 48 Z" fill="#a9c0e4" />
      <path d="M0 38 C38 32 88 42 138 36 S181 34 200 37 L200 48 L0 48 Z" fill="#6f90cb" />
    {/if}
  </g>

  {#if rounded}
    <rect class="glass" x={INSET} y={INSET} width={leftWide} height={pieceHigh} rx={radius} />
    <rect class="glass" x={rightAt} y={INSET} width={rightWide} height={pieceHigh} rx={radius} />
    <rect class="edge" x={INSET + 0.2} y={INSET + 0.2} width={leftWide - 0.4} height={pieceHigh - 0.4} rx={radius - 0.2} />
    <rect class="edge" x={rightAt + 0.2} y={INSET + 0.2} width={rightWide - 0.4} height={pieceHigh - 0.4} rx={radius - 0.2} />
  {:else}
    <rect class="glass" width={WIDE} height={high} />
    <rect class="line" x="0" y={high - 0.25} width={WIDE} height="0.25" />
  {/if}

  {#each leftBlocks as block, i (i)}
    <rect class={['ink', { strong: block.strong }]} x={block.x} y={mid - (i === 0 ? 1.6 : 1)} width={block.width} height={i === 0 ? 3.2 : 2} rx="1" />
  {/each}
  {#each rightBlocks as block, i (i)}
    {#if i === rightBlocks.length - 1 && two}
      <rect class="ink strong" x={block.x + block.width - 12} y={mid - 2.2} width="12" height="1.8" rx="0.9" />
      <rect class="ink" x={block.x + block.width - 13} y={mid + 0.5} width="13" height="1.8" rx="0.9" />
    {:else}
      <rect class={['ink', { strong: block.strong }]} x={block.x} y={mid - 1} width={block.width} height="2" rx="1" />
    {/if}
  {/each}
</svg>

<style>
  /* Dark glass over a dark wallpaper, light over a light one: the tint of each scheme, and the ink that reads on it. */
  svg {
    --tint: rgb(22 18 34 / 0.55);
    --ink: rgb(255 255 255 / 0.55);
    --ink-strong: rgb(255 255 255 / 0.95);
    --rim: rgb(255 255 255 / 0.28);
  }
  svg.day {
    --tint: rgb(255 255 255 / 0.62);
    --ink: rgb(20 24 36 / 0.5);
    --ink-strong: rgb(20 24 36 / 0.9);
    --rim: rgb(30 40 70 / 0.24);
  }
  .glass {
    fill: var(--tint);
  }
  .ink {
    fill: var(--ink);
  }
  .ink.strong {
    fill: var(--ink-strong);
  }
  .edge {
    fill: none;
    stroke: var(--rim);
    stroke-width: 0.35;
  }
  .line {
    fill: var(--rim);
  }
</style>
