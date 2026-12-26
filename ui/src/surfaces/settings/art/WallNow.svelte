<script lang="ts" module>
  export interface Shown {
    key: string;
    /** The address of what the display shows; empty while the picture is still to be drawn (the colours stand in for it). */
    src: string;
    colours: readonly string[];
    /** Width over height of the display. */
    shape: number;
    /** `Display 2`: only said when there are several, and empty for one. */
    caption: string;
    /** A picture is being drawn: the box breathes a little, which fewer animations stops. */
    busy: boolean;
    /** Degrees to turn the colours of the picture here, for the stand-in's, which are of hue 0 (see `WallPicture`); none for a picture that was drawn so. */
    turn?: number;
  }
</script>

<script lang="ts">
  import WallPicture from './WallPicture.svelte';

  // The inside of the row `On your desktop now`: a small picture of what each display shows, and in words what is going on. The words are in
  // a status area that is always on the page, so that a screen reader hears "Drawing your new picture" and then the name of what came.
  //
  //   <WallNow head="Ridges, rose, dark" more="Drawn by WowOS…" pictures={[{ key: '0', src, colours, shape: 1.6, caption: '', busy: false }]} />

  let { head, more, pictures }: { head: string; more: string; pictures: readonly Shown[] } = $props();
</script>

<div class="now">
  {#if pictures.length > 0}
    <div class="pictures" aria-hidden="true">
      {#each pictures as one (one.key)}
        <figure style:--shape={one.shape}>
          <span class={['screen', { busy: one.busy }]}><WallPicture src={one.src} colours={one.colours} turn={one.turn} /></span>
          {#if one.caption}<figcaption>{one.caption}</figcaption>{/if}
        </figure>
      {/each}
    </div>
  {/if}
  <div class="says" role="status">
    {#if head}<span class="head">{head}</span>{/if}
    {#if more}<span class="more">{more}</span>{/if}
  </div>
</div>

<style>
  .now {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 14px 18px;
    padding: 2px 0;
  }
  .pictures {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
  }
  figure {
    margin: 0;
    width: 176px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    text-align: center;
  }
  .screen {
    display: block;
    aspect-ratio: var(--shape, 1.6);
    overflow: hidden;
    border-radius: 7px;
    box-shadow:
      0 0 0 0.5px var(--card-edge),
      0 0 0 1px var(--control-edge),
      0 3px 10px rgb(0 0 0 / 0.14);
  }
  .screen.busy {
    animation: breathe 1.4s ease-in-out infinite;
  }
  @keyframes breathe {
    50% {
      opacity: 0.72;
    }
  }
  figcaption {
    font-size: 12px;
    color: var(--fg-dim);
  }
  .says {
    flex: 1 1 14em;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .head {
    font-weight: 600;
  }
  .more {
    font-size: 12px;
    line-height: 1.4;
    color: var(--fg-dim);
  }

  @media (forced-colors: active) {
    .screen {
      forced-color-adjust: none;
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
    .more,
    figcaption {
      color: CanvasText;
    }
  }
</style>
