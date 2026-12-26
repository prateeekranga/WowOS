<script lang="ts">
  import { paneStyleText, type Surface } from '../../../lib/glass/steps';
  import type { Accents } from '../../../lib/settings/accent';
  import { filterOf, paneOfPiece, wallOf, type MiniFilter, type Piece } from '../../../lib/settings/mini-glass';
  import { ACCENT_TOKENS } from '../../../lib/taste.svelte';
  import type { BarLook, DockShelf, GlassStep, Material, Scheme } from '../../../lib/types';

  // One small desktop: a wallpaper of our own kind, the menu bar, a menu with two lines of text and a chosen row, and the dock. It is the one
  // drawing behind every card of the page Appearance, and it shows the choice that card stands for inside the page that has the others: the kind
  // of glass, its strength and the scheme of the text are the card's, and the accent is the one in force (the chosen row takes it from the
  // tokens, which `app.css` makes of it for the scheme of each piece).
  //
  //   <Mini material="liquid" step="standard" schemes={{ bar: 'dark', menu: 'dark', shelf: 'dark' }} theme="dark" />
  //
  // A card for a whole ready-made style says more of it: `steps` (the bar and the dock may have a strength of their own), `bar` (its shape and height),
  // `dock` (size, shelf, roundness, space between the icons) and `accents` (the accent colour, made safe for each scheme of glass). What they leave out
  // is as it comes, so a card that gives none of them is the desktop as it is out of the box.
  //
  // It is a still drawing and not the glass library at card size, which would be ten sheets with lenses of their own for a picture that never
  // moves. It is made of the same numbers: the tint of each surface at each step, from the table that the core reads (`glass/steps.ts`), the
  // limit that keeps the picture under the glass from going past what text can read (`glass/limit.ts`), the tokens of each scheme and of
  // liquid glass, and, for liquid, the edge of the lens: the wallpaper a little larger along the rim, where a lens shows it most, and light on
  // the rim. Frosted glass is the wallpaper blurred and tinted, as it is. Solid glass is flat.
  //
  // The filter that holds the picture under a piece (blur, richer colour, the limit) is the same for every piece of the same glass over the same wallpaper
  // (`lib/settings/mini-glass.ts`). A page of many cards draws each one once (`MiniFilters.svelte`) and says `shared`; a drawing on its own draws its own.
  //
  // `schemes` says whether each piece is dark glass (light text) or light glass: one scheme for all, or two when the choice is `Automatic`,
  // which lets the wallpaper decide for the bar and the dock and Windows for menus. `theme` is the scheme of the page, which says which
  // wallpaper there is behind: a dark one at night, a light one by day.

  type Shelf = { size: number; shelf: DockShelf; edgeGap: number; roundness: number; spacing: number };

  let {
    material,
    step,
    schemes,
    theme,
    steps,
    bar,
    dock,
    accents,
    shared = false,
  }: {
    material: Material;
    step: GlassStep;
    schemes: Record<Piece, Scheme>;
    theme: Scheme;
    steps?: Partial<Record<Piece, GlassStep>>;
    bar?: { look: BarLook; height: number };
    dock?: Shelf;
    accents?: Accents;
    /** The page draws the filters of its cards once, with `MiniFilters`: this drawing refers to them and draws none of its own. */
    shared?: boolean;
  } = $props();

  const uid = $props.id();

  /** One piece of glass: where it lies in the 100 by 70 of the drawing, which of the three it is, and which of the three tints it takes. */
  interface Spot {
    id: string;
    piece: Piece;
    surface: Surface;
    x: number;
    y: number;
    w: number;
    h: number;
    r: number;
    /** `top`: only the two upper corners are round (a dock that stands on the edge of the screen). */
    round: 'all' | 'top';
    /** Which end of the menu bar it holds: the whole strip, or one of the two pieces of the rounded look. */
    side: 'both' | 'left' | 'right';
    /** Whether the glass has a rim that bends the picture: everything but the strip of the bar that runs the width of the screen. */
    lens: boolean;
  }

  // What a pixel of the real thing is here: the menu bar of 28 px is 6.6 units high and an icon of 48 px is 6.4.
  const BAR_BASE = 6.6;
  const UNIT = 6.4 / 48;
  const barH = $derived(bar ? (BAR_BASE * bar.height) / 28 : BAR_BASE);
  const rounded = $derived(bar?.look === 'rounded');
  /** How much lower than usual what hangs below the bar lies. */
  const down = $derived(barH - BAR_BASE);

  const usual: Shelf = { size: 48, shelf: 'free', edgeGap: 6, roundness: 32, spacing: 1 };
  const shelf = $derived(dock ?? usual);
  /** Five icons in a row, so wide that they never reach past the picture whatever the size and the spacing. */
  const fit = $derived(Math.min(1, 90 / (5 * shelf.size * UNIT + 4 * 3.8 * shelf.spacing + 6.8)));
  const tile = $derived(shelf.size * UNIT * fit);
  const gap = $derived(3.8 * shelf.spacing * fit);
  const shelfW = $derived(5 * tile + 4 * gap + 6.8);
  const shelfH = $derived(tile + 2.4);
  const edge = $derived(shelf.shelf === 'edge');
  const bare = $derived(shelf.shelf === 'none');
  /** Where the lower edge of the shelf is: the dock's distance from the edge of the screen, none for the one that stands on it. */
  const shelfY = $derived(70 - (edge ? 0 : 1.8 + shelf.edgeGap * UNIT) - shelfH);
  const iconsX = $derived((100 - 5 * tile - 4 * gap) / 2);
  const iconsY = $derived(shelfY + 1.2);

  const spots = $derived.by((): Spot[] => {
    const list: Spot[] = [];
    if (rounded) {
      // Two pieces, each 3 px inside the strip at the top, the bottom and the side of the screen, as long as the menus and as long as the symbols.
      const inset = 0.7;
      const h = barH - 2 * inset;
      const piece = { piece: 'bar', surface: 'bar', y: inset, h, r: h / 2, round: 'all', lens: true } as const;
      list.push({ ...piece, id: 'bar-left', x: inset, w: 37.3, side: 'left' }, { ...piece, id: 'bar-right', x: 62.4, w: 36.9, side: 'right' });
    } else {
      list.push({ id: 'bar', piece: 'bar', surface: 'bar', x: -2, y: -2, w: 104, h: barH + 2, r: 0, round: 'all', side: 'both', lens: false });
    }
    list.push({ id: 'menu', piece: 'menu', surface: 'panel', x: 5.5, y: barH + 3.4, w: 44, h: 27, r: 3.4, round: 'all', side: 'both', lens: true });
    if (!bare) {
      // A dock that stands on the edge goes a little below it, so that no line of its own is drawn along the bottom of the picture.
      const h = shelfH + (edge ? 1.5 : 0);
      const r = (shelfH * shelf.roundness) / 100;
      const at = { id: 'shelf', piece: 'shelf', surface: 'shelf', x: (100 - shelfW) / 2, y: shelfY, w: shelfW, h, r } as const;
      list.push({ ...at, round: edge ? 'top' : 'all', side: 'both', lens: true });
    }
    return list;
  });

  /** The outline of a piece, drawn in by `inset` (the rim light and the hairline lie a little inside it). */
  function outline(at: Spot, inset = 0): string {
    const x = at.x + inset;
    const y = at.y + inset;
    const w = at.w - 2 * inset;
    const h = at.h - 2 * inset;
    const top = Math.max(0, Math.min(at.r - inset, w / 2, h / 2));
    const foot = at.round === 'top' ? 0 : top;
    const arc = (r: number, toX: number, toY: number) => (r > 0 ? `A${r} ${r} 0 0 1 ${toX} ${toY}` : `L${toX} ${toY}`);
    return [
      `M${x + top} ${y}`,
      `H${x + w - top}`,
      arc(top, x + w, y + top),
      `V${y + h - foot}`,
      arc(foot, x + w - foot, y + h),
      `H${x + foot}`,
      arc(foot, x, y + h - foot),
      `V${y + top}`,
      arc(top, x + top, y),
      'Z',
    ].join('');
  }

  const wall = $derived(wallOf(theme));
  const liquid = $derived(material === 'liquid');

  /** The wallpaper along the rim of liquid glass is this much larger, and the rim is this wide. */
  const BEND = 1.12;
  const RIM = 2.4;

  /** What a piece refers to for its filter: the page's own when it draws them once for every card, else this drawing's. */
  const refOf = (one: MiniFilter) => (shared ? one.id : `${uid}-${one.id}`);

  /** The light on the rim: bright where the glass faces the light, faint along the sides, a little again below. Light glass needs more of it to be seen. */
  const lights: Record<Scheme, [number, number, number]> = { dark: [0.8, 0.1, 0.38], light: [1, 0.55, 0.9] };

  /** Everything one piece needs, worked out once: where it lies, the glass it is, and the filter that holds its picture under the limit. */
  const parts = $derived(
    spots.map((at) => {
      const scheme = schemes[at.piece];
      const pane = paneOfPiece({ material, step, schemes, steps }, at.piece);
      return {
        at,
        scheme,
        pane,
        solid: pane.step === 'solid',
        filter: filterOf(pane, at.piece, wall),
        light: lights[scheme],
        flat: at.surface === 'panel' ? 'panel-solid' : 'glass-solid',
        cx: at.x + at.w / 2,
        cy: at.y + at.h / 2,
        outer: outline(at),
        rim: outline(at, 0.28),
        hair: outline(at, 0.2),
        band: outline(at, RIM),
      };
    }),
  );

  /** The accent as a style on the drawing, for a card that shows a colour of its own: the four tokens that `app.css` maps to `--accent` by scheme. */
  const accentStyle = $derived(
    accents
      ? (['dark', 'light'] as const)
          .flatMap((scheme) => {
            const [fill, text] = ACCENT_TOKENS[scheme];
            return [`${fill}: ${accents[scheme].colour}`, `${text}: ${accents[scheme].text}`];
          })
          .join('; ')
      : undefined,
  );

  /** The filters of this drawing, each once, for when the page does not draw them. */
  const own = $derived([...new Map(parts.flatMap((part) => (part.filter ? [[part.filter.id, part.filter] as const] : []))).values()]);

  const icons = ['#e8484c', '#3b86f7', '#2fa86a', '#f4a623', '#8e4ec6'];
  /** Where the writing of the menu bar stands: in the middle of its height. */
  const inkY = $derived((barH - 1.8) / 2 - 0.4);
</script>

<svg viewBox="0 0 100 70" width="100%" height="100%" preserveAspectRatio="xMidYMid meet" aria-hidden="true" focusable="false" style={accentStyle}>
  <defs>
    <linearGradient id="{uid}-night" x1="0" y1="0" x2="0" y2="1" gradientUnits="objectBoundingBox">
      <stop offset="0" stop-color="#1b1236" />
      <stop offset="0.42" stop-color="#4a2458" />
      <stop offset="0.66" stop-color="#b8605f" />
      <stop offset="1" stop-color="#ea9869" />
    </linearGradient>
    <radialGradient id="{uid}-glow" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#ffc79a" stop-opacity="0.85" />
      <stop offset="1" stop-color="#ffc79a" stop-opacity="0" />
    </radialGradient>
    <linearGradient id="{uid}-day" x1="0" y1="0" x2="0" y2="1" gradientUnits="objectBoundingBox">
      <stop offset="0" stop-color="#f7f9fd" />
      <stop offset="1" stop-color="#d4e1f3" />
    </linearGradient>

    <!-- The wallpaper, once: every piece of glass shows its own copy of it, so it reaches past the edges that a blur would otherwise eat. -->
    <g id="{uid}-wall">
      {#if wall === 'night'}
        <rect x="-20" y="-20" width="140" height="110" fill="url(#{uid}-night)" />
        <!-- Light behind the menu bar, the menu and the dock, so that what each glass lets through can be seen. -->
        <ellipse cx="74" cy="0" rx="34" ry="7" fill="#ff9a86" opacity="0.55" />
        <circle cx="37" cy="27" r="27" fill="url(#{uid}-glow)" />
        <circle cx="37" cy="27" r="14" fill="#fff0d4" />
        <path d="M-20 34 C0 27 12 24 24 30 S42 33 54 29 S76 24 88 32 S112 31 120 28 L120 90 L-20 90 Z" fill="#6c3a74" />
        <path d="M-20 46 C8 37 28 50 54 42 S96 36 120 46 L120 90 L-20 90 Z" fill="#3f2457" />
        <path d="M-20 55 C14 52 40 58 70 54 S106 52 120 55 L120 90 L-20 90 Z" fill="#1c1034" />
        <path d="M-20 62 C20 59 50 64 120 60.5 L120 90 L-20 90 Z" fill="#e9a075" />
      {:else}
        <rect x="-20" y="-20" width="140" height="110" fill="url(#{uid}-day)" />
        <ellipse cx="70" cy="0" rx="34" ry="6.5" fill="#6f8fc9" opacity="0.85" />
        <path d="M-20 29 C8 21 34 35 60 27 S100 23 120 29 L120 90 L-20 90 Z" fill="#bcd0ea" />
        <path d="M-20 37 C14 29 40 45 70 35 S106 33 120 39 L120 90 L-20 90 Z" fill="#86a4d6" />
        <path d="M-20 45 C10 39 40 53 76 44 S108 43 120 47 L120 90 L-20 90 Z" fill="#4d70b8" />
        <path d="M-20 54 C16 50 44 58 80 53 S110 52 120 55 L120 90 L-20 90 Z" fill="#2f4b92" />
        <path d="M-20 64 C20 59 52 68 120 61 L120 90 L-20 90 Z" fill="#d7e4f6" />
      {/if}
    </g>

    {#if !shared}
      {#each own as one (one.id)}
        <filter id="{uid}-{one.id}" filterUnits="userSpaceOnUse" x="-20" y="-20" width="140" height="110" color-interpolation-filters="sRGB">
          <feGaussianBlur stdDeviation={one.blur} />
          {#if one.liquid}<feColorMatrix type="saturate" values="1.18" />{/if}
          {#if one.matrix}<feColorMatrix type="matrix" values={one.matrix} />{/if}
        </filter>
      {/each}
    {/if}

    {#each parts as { at, solid, outer, band } (at.id)}
      <clipPath id="{uid}-clip-{at.id}"><path d={outer} /></clipPath>
      {#if liquid && !solid && at.lens}
        <!-- Where the lens bends: a band along the rim, soft on the inside. -->
        <mask id="{uid}-rim-{at.id}" maskUnits="userSpaceOnUse" x="-20" y="-20" width="140" height="110">
          <path d={outer} fill="#fff" />
          <path d={band} fill="#000" style:filter="blur(0.7px)" />
        </mask>
      {/if}
    {/each}
  </defs>

  <use href="#{uid}-wall" />

  {#each parts as { at, scheme, pane, solid, filter, light, flat, cx, cy, outer, rim, hair } (at.id)}
    <g data-scheme={scheme} data-material={material} data-glass={pane.step} style={paneStyleText(pane)}>
      {#if at.lens}
        <!-- The glass lifts off what is behind it. -->
        <path class="lift" d={outer} transform="translate(0 1)" />
      {/if}

      <g clip-path="url(#{uid}-clip-{at.id})">
        {#if solid}
          <rect class={flat} x={at.x} y={at.y} width={at.w} height={at.h} />
        {:else}
          <g filter="url(#{refOf(filter!)})"><use href="#{uid}-wall" /></g>
          {#if liquid && at.lens}
            <g mask="url(#{uid}-rim-{at.id})">
              <g filter="url(#{refOf(filter!)})">
                <use href="#{uid}-wall" transform="translate({cx} {cy}) scale({BEND}) translate({-cx} {-cy})" />
              </g>
            </g>
          {/if}
          <rect class="tint-{at.surface}" x={at.x} y={at.y} width={at.w} height={at.h} />
        {/if}
      </g>

      <defs>
        <linearGradient id="{uid}-light-{at.id}" gradientUnits="userSpaceOnUse" x1={at.x} y1={at.y} x2={at.x + at.w * 0.3} y2={at.y + at.h}>
          <stop offset="0" stop-color="#fff" stop-opacity={light[0]} />
          <stop offset="0.5" stop-color="#fff" stop-opacity={light[1]} />
          <stop offset="1" stop-color="#fff" stop-opacity={light[2]} />
        </linearGradient>
        <linearGradient id="{uid}-chosen-{at.id}" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" class="chosen-top" />
          <stop offset="1" class="chosen-bottom" />
        </linearGradient>
      </defs>
      {#if !at.lens}
        <rect class="edge" x="0" y={at.y + at.h - 0.2} width="100" height="0.4" />
      {:else if liquid && !solid}
        <path class="rim" d={rim} stroke="url(#{uid}-light-{at.id})" />
      {:else}
        <path class="hair" d={hair} />
      {/if}

      {#if at.piece === 'bar'}
        {#if at.side !== 'right'}
          <circle class="ink" cx="3.4" cy={inkY + 0.9} r="1.05" />
          <rect class="ink" x="6.6" y={inkY} width="7" height="1.8" rx="0.9" />
          <rect class="dim" x="16" y={inkY} width="5" height="1.8" rx="0.9" />
          <rect class="dim" x="23" y={inkY} width="5" height="1.8" rx="0.9" />
          <rect class="dim" x="30" y={inkY} width="5" height="1.8" rx="0.9" />
        {/if}
        {#if at.side !== 'left'}
          <rect class="dim" x="66" y={inkY} width="4" height="1.8" rx="0.9" />
          <rect class="dim" x="72" y={inkY} width="4" height="1.8" rx="0.9" />
          <rect class="ink" x="86" y={inkY} width="9" height="1.8" rx="0.9" />
        {/if}
      {:else if at.piece === 'menu'}
        <g transform={down === 0 ? undefined : `translate(0 ${down})`}>
          <rect class="ink" x="9.8" y="14" width="18" height="1.9" rx="0.95" />
          <rect class="chosen" x="7.6" y="18.4" width="39.8" height="5.4" rx="1.7" style:fill={liquid ? `url(#${uid}-chosen-${at.id})` : undefined} />
          <rect class="on-accent" x="10" y="20.2" width="15" height="1.9" rx="0.95" />
          <rect class="on-accent soft" x="38" y="20.2" width="6.4" height="1.9" rx="0.95" />
          <rect class="ink" x="9.8" y="27.2" width="22" height="1.9" rx="0.95" />
          <rect class="dim" x="9.8" y="31.4" width="14" height="1.9" rx="0.95" />
        </g>
      {:else}
        {#each icons as colour, i (colour)}
          <rect x={iconsX + i * (tile + gap)} y={iconsY} width={tile} height={tile} rx={tile * 0.28} fill={colour} />
        {/each}
      {/if}
    </g>
  {/each}

  {#if bare}
    <!-- No shelf: the icons stand on the wallpaper, each with the thin dark ring that keeps it readable over any ground. -->
    {#each icons as colour, i (colour)}
      <rect class="ring" x={iconsX + i * (tile + gap)} y={iconsY} width={tile} height={tile} rx={tile * 0.28} fill={colour} />
    {/each}
  {/if}
</svg>

<style>
  svg {
    display: block;
  }

  /* The tints are the real ones for the step, scheme and surface (`paneStyle` sets them on each piece). */
  .tint-bar {
    fill: var(--bar-tint);
  }
  .tint-shelf {
    fill: var(--glass-tint);
  }
  .tint-panel {
    fill: var(--panel-tint);
  }
  .panel-solid {
    fill: var(--panel-solid);
  }
  .glass-solid {
    fill: var(--glass-solid);
  }

  .lift {
    fill: rgb(0 0 0 / 0.28);
    filter: blur(1.1px);
  }
  .ring {
    stroke: rgb(0 0 0 / 0.5);
    stroke-width: 0.3;
  }
  .rim,
  .hair {
    fill: none;
  }
  .rim {
    stroke-width: 0.55;
  }
  .hair {
    stroke: var(--glass-edge);
    stroke-width: 0.4;
  }
  .edge {
    fill: var(--glass-edge);
  }

  .ink {
    fill: var(--fg);
  }
  .dim {
    fill: var(--fg-dim);
  }

  /* The chosen row of a menu is the accent, with light on its top as liquid glass has it. The text on it is the accent's own. */
  .chosen {
    fill: var(--accent);
  }
  .chosen-top {
    stop-color: color-mix(in srgb, var(--accent), white 12%);
  }
  .chosen-bottom {
    stop-color: var(--accent);
  }
  .on-accent {
    fill: var(--accent-fg);
  }
  .soft {
    opacity: 0.7;
  }

  @media (forced-colors: active) {
    /* A picture of the choice, which keeps its colours: the card around it has its own frame in a contrast theme. */
    svg {
      forced-color-adjust: none;
    }
  }
</style>
