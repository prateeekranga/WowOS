<script lang="ts">
  import { holdFor, limitOf } from '../../../lib/glass/limit';
  import { heldMatrix } from '../../../lib/settings/mini-glass';
  import { paneStyleText } from '../../../lib/glass/steps';
  import { PICTURE, type Drawing } from '../../../lib/hub-picture';
  import type { GlassStep, Material, Pane, Scheme } from '../../../lib/types';

  // One card of the page Control Hub: a small desktop with the menu bar along the top and the hub open under it.
  // What is in the panel is the drawing that `lib/hub-picture.ts` made for this look from what is switched on (little bars for text, dots for symbols),
  // and it is drawn at `scale`, which is the same for all four cards, so that Board stays wide and Rings stays tall.
  //
  //   <HubPicture {drawing} {scale} {...miniOf('glass', chosen.glass, chosen, theme)} />
  //
  // The glass is the one that is chosen on the page Appearance, made of the same numbers as the small desktop there (`Mini.svelte`): the tint of each
  // surface at its strength, the limit that keeps the picture under dark glass from being brighter than text can bear, the tokens of each scheme and of
  // liquid glass, the edge of the lens and the light on the rim of liquid glass. It is a still drawing and not the glass library at card size. Everything
  // in the panel takes its colour from a token, so the card follows light and dark, the kind of glass and the accent without being told.

  type Piece = 'bar' | 'menu';

  let {
    drawing,
    scale,
    material,
    step,
    schemes,
    theme,
  }: { drawing: Drawing; scale: number; material: Material; step: GlassStep; schemes: Record<Piece, Scheme>; theme: Scheme } = $props();

  const uid = $props.id();

  /** Where each piece lies in the 100 by 70 of the box. The bar reaches past the edges that are not its own; the panel hangs under it in the middle. */
  const shapes = $derived({
    bar: { x: -2, y: -2, w: 104, h: PICTURE.bar + 2, r: 0, surface: 'bar' },
    menu: {
      x: (PICTURE.width - drawing.width * scale) / 2,
      y: PICTURE.bar + PICTURE.gap,
      w: drawing.width * scale,
      h: drawing.height * scale,
      r: drawing.radius * scale,
      surface: 'panel',
    },
  } as const);

  const pieces = ['bar', 'menu'] as const;
  const wall = $derived(theme === 'dark' ? 'night' : 'day');
  const liquid = $derived(material === 'liquid');
  const solid = $derived(step === 'solid');
  const paneOf = (piece: Piece): Pane => ({ scheme: schemes[piece], material, step });

  /** How far the picture under a piece is blurred, in the units of the box: the core blurs frosted glass hard and liquid glass hardly at all. */
  const BLUR = $derived(liquid ? 0.2 : 2.4);
  /** The wallpaper along the rim of liquid glass is this much larger, and the rim is this wide. */
  const BEND = 1.12;
  const RIM = 2;

  /** The brightest part of the wallpaper behind each piece (dark glass) or its darkest (light glass), as `Mini.svelte` takes them: what the limit has to hold. */
  const extreme = {
    night: { dark: { bar: 0.74, menu: 0.92 }, light: { bar: 0.08, menu: 0.13 } },
    day: { dark: { bar: 0.93, menu: 0.95 }, light: { bar: 0.55, menu: 0.45 } },
  } as const;

  /** The matrix of colours that holds the picture under a piece to the limit of its step, or null where the step has none. */
  function limitMatrix(piece: Piece): string | null {
    const hold = holdFor(paneOf(piece), shapes[piece].surface);
    const limit = hold ? limitOf(hold) : null;
    if (limit === null) return null;
    return heldMatrix(schemes[piece], limit, extreme[wall][schemes[piece]][piece]);
  }

  /** The light on the rim: bright where the glass faces the light, faint along the sides, a little again below. Light glass needs more of it to be seen. */
  const lights: Record<Scheme, [number, number, number]> = { dark: [0.8, 0.1, 0.38], light: [1, 0.55, 0.9] };

  const parts = $derived(
    pieces.map((piece) => {
      const at = shapes[piece];
      const scheme = schemes[piece];
      return { piece, at, scheme, pane: paneOf(piece), matrix: limitMatrix(piece), light: lights[scheme], cx: at.x + at.w / 2, cy: at.y + at.h / 2 };
    }),
  );
</script>

<svg viewBox="0 0 {PICTURE.width} {PICTURE.height}" width="100%" height="100%" preserveAspectRatio="xMidYMid meet" aria-hidden="true" focusable="false">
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

    <!-- The wallpaper, once: each piece of glass shows its own copy of it, so it reaches past the edges that a blur would otherwise eat. -->
    <g id="{uid}-wall">
      {#if wall === 'night'}
        <rect x="-20" y="-20" width="140" height="110" fill="url(#{uid}-night)" />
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

    {#each parts as { piece, at, matrix } (piece)}
      <clipPath id="{uid}-clip-{piece}"><rect x={at.x} y={at.y} width={at.w} height={at.h} rx={at.r} /></clipPath>
      {#if !solid}
        <filter id="{uid}-pic-{piece}" filterUnits="userSpaceOnUse" x="-20" y="-20" width="140" height="110" color-interpolation-filters="sRGB">
          <feGaussianBlur stdDeviation={BLUR} />
          {#if liquid}<feColorMatrix type="saturate" values="1.18" />{/if}
          {#if matrix}<feColorMatrix type="matrix" values={matrix} />{/if}
        </filter>
      {/if}
      {#if liquid && !solid && piece !== 'bar'}
        <!-- Where the lens bends: a band along the rim, soft on the inside. -->
        <mask id="{uid}-rim-{piece}" maskUnits="userSpaceOnUse" x="-20" y="-20" width="140" height="110">
          <rect x={at.x} y={at.y} width={at.w} height={at.h} rx={at.r} fill="#fff" />
          <rect
            x={at.x + RIM}
            y={at.y + RIM}
            width={Math.max(at.w - 2 * RIM, 0)}
            height={Math.max(at.h - 2 * RIM, 0)}
            rx={Math.max(at.r - RIM, 0)}
            fill="#000"
            style:filter="blur(0.7px)"
          />
        </mask>
      {/if}
    {/each}
  </defs>

  <use href="#{uid}-wall" />

  {#each parts as { piece, at, scheme, pane, light, cx, cy } (piece)}
    <g data-scheme={scheme} data-material={material} data-glass={step} style={paneStyleText(pane)}>
      {#if piece !== 'bar'}
        <!-- The glass lifts off what is behind it. -->
        <rect class="lift" x={at.x} y={at.y + 1} width={at.w} height={at.h} rx={at.r} />
      {/if}

      <g clip-path="url(#{uid}-clip-{piece})">
        {#if solid}
          <rect class={piece === 'bar' ? 'glass-solid' : 'panel-solid'} x={at.x} y={at.y} width={at.w} height={at.h} />
        {:else}
          <g filter="url(#{uid}-pic-{piece})"><use href="#{uid}-wall" /></g>
          {#if liquid && piece !== 'bar'}
            <g mask="url(#{uid}-rim-{piece})">
              <g filter="url(#{uid}-pic-{piece})">
                <use href="#{uid}-wall" transform="translate({cx} {cy}) scale({BEND}) translate({-cx} {-cy})" />
              </g>
            </g>
          {/if}
          <rect class={piece === 'bar' ? 'tint-bar' : 'tint-panel'} x={at.x} y={at.y} width={at.w} height={at.h} />
        {/if}
      </g>

      <defs>
        <linearGradient id="{uid}-light-{piece}" gradientUnits="userSpaceOnUse" x1={at.x} y1={at.y} x2={at.x + at.w * 0.3} y2={at.y + at.h}>
          <stop offset="0" stop-color="#fff" stop-opacity={light[0]} />
          <stop offset="0.5" stop-color="#fff" stop-opacity={light[1]} />
          <stop offset="1" stop-color="#fff" stop-opacity={light[2]} />
        </linearGradient>
      </defs>
      {#if piece === 'bar'}
        <rect class="edge-line" x="0" y={at.y + at.h - 0.2} width="100" height="0.4" />
      {:else if liquid && !solid}
        <rect
          class="rim"
          x={at.x + 0.28}
          y={at.y + 0.28}
          width={at.w - 0.56}
          height={at.h - 0.56}
          rx={Math.max(at.r - 0.28, 0)}
          stroke="url(#{uid}-light-{piece})"
        />
      {:else}
        <rect class="hair" x={at.x + 0.2} y={at.y + 0.2} width={at.w - 0.4} height={at.h - 0.4} rx={Math.max(at.r - 0.2, 0)} />
      {/if}

      {#if piece === 'bar'}
        <circle class="fg" cx="3.4" cy="3.2" r="1.05" />
        <rect class="fg" x="6.6" y="2.3" width="7" height="1.8" rx="0.9" />
        <rect class="dim" x="16" y="2.3" width="5" height="1.8" rx="0.9" />
        <rect class="dim" x="23" y="2.3" width="5" height="1.8" rx="0.9" />
        <rect class="dim" x="30" y="2.3" width="5" height="1.8" rx="0.9" />
        <rect class="dim" x="56" y="2.3" width="4" height="1.8" rx="0.9" />
        <rect class="dim" x="62" y="2.3" width="5" height="1.8" rx="0.9" />
        <!-- The symbol of the Control Hub: the three faders of `Glyph.svelte`. -->
        <rect class="fg" x="74.85" y="1.2" width="0.5" height="4" rx="0.25" />
        <circle class="fg" cx="75.1" cy="4" r="0.8" />
        <rect class="fg" x="76.65" y="1.2" width="0.5" height="4" rx="0.25" />
        <circle class="fg" cx="76.9" cy="2.24" r="0.8" />
        <rect class="fg" x="78.45" y="1.2" width="0.5" height="4" rx="0.25" />
        <circle class="fg" cx="78.7" cy="3.36" r="0.8" />
        <rect class="fg" x="84" y="2.3" width="11" height="1.8" rx="0.9" />
      {:else}
        <g transform="translate({at.x} {at.y}) scale({scale})">
          {#each drawing.shapes as one, i (i)}
            {#if one.shape === 'rect'}
              <rect class={one.tone} x={one.x} y={one.y} width={one.w} height={one.h} rx={one.r} />
            {:else if one.shape === 'disc'}
              <circle class={one.tone} cx={one.x} cy={one.y} r={one.r} />
            {:else}
              <circle
                class="arc {one.tone}"
                cx={one.x}
                cy={one.y}
                r={one.r}
                stroke-width={one.width}
                pathLength="100"
                stroke-dasharray="{one.sweep * 100} 100"
                transform="rotate(135 {one.x} {one.y})"
              />
            {/if}
          {/each}
        </g>
      {/if}
    </g>
  {/each}
</svg>

<style>
  svg {
    display: block;
  }

  /* The tints are the real ones for the step, scheme and surface (`paneStyle` sets them on each piece). */
  .tint-bar {
    fill: var(--bar-tint);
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
  .edge-line {
    fill: var(--glass-edge);
  }

  /* What is in the panel: a tone is a token, so that the picture is the scheme, the glass and the accent that are in force. */
  .tile {
    fill: var(--tile);
  }
  .well {
    fill: var(--well);
  }
  .fg {
    fill: var(--fg);
  }
  .dim {
    fill: var(--fg-dim);
  }
  .faint {
    fill: var(--fg-faint);
  }
  .accent {
    fill: var(--accent);
  }
  .on {
    fill: var(--accent-fg);
  }
  .onDim {
    fill: color-mix(in srgb, var(--accent-fg) 82%, transparent);
  }
  .soft {
    fill: color-mix(in srgb, var(--accent-fg) 24%, transparent);
  }
  .panel {
    fill: var(--panel-solid);
  }
  .rule {
    fill: var(--separator);
  }
  .knob {
    fill: #fff;
  }
  /* A button with no fill: its edge only, a hair that stays a hair at any size of the card. */
  rect.edge {
    fill: none;
    stroke: var(--separator);
    stroke-width: 0.7;
    vector-effect: non-scaling-stroke;
  }
  /* A ring: a line that begins at the lower left, with round ends. */
  circle.arc {
    fill: none;
    stroke-linecap: round;
  }
  .arc.well {
    stroke: var(--well);
  }
  .arc.fg {
    stroke: var(--fg);
  }
  .arc.faint {
    stroke: var(--fg-faint);
  }

  @media (forced-colors: active) {
    /* A picture of the choice, which keeps its colours: the card around it has its own frame in a contrast theme. */
    svg {
      forced-color-adjust: none;
    }
  }
</style>
