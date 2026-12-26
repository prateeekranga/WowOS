<script lang="ts">
  import type { MiniFilter } from '../../../lib/settings/mini-glass';

  // The filters of the small desktops of a page, each drawn once. Every small desktop that says `shared` refers to them by id: a card of the page
  // Appearance has three pieces of glass and the page has some thirty cards, and most of them are the same glass over the same wallpaper, which
  // needs the same filter (`lib/settings/mini-glass.ts`). A filter is made for the picture of the glass behind a piece, so each is a cost of its own.
  //
  //   <MiniFilters filters={sharedFilters(cards)} />

  let { filters }: { filters: readonly MiniFilter[] } = $props();
</script>

<svg class="defs" width="0" height="0" aria-hidden="true" focusable="false">
  <defs>
    {#each filters as one (one.id)}
      <filter id={one.id} filterUnits="userSpaceOnUse" x="-20" y="-20" width="140" height="110" color-interpolation-filters="sRGB">
        <feGaussianBlur stdDeviation={one.blur} />
        {#if one.liquid}<feColorMatrix type="saturate" values="1.18" />{/if}
        {#if one.matrix}<feColorMatrix type="matrix" values={one.matrix} />{/if}
      </filter>
    {/each}
  </defs>
</svg>

<style>
  /* Not a box of the page: it only holds definitions that other drawings use. */
  .defs {
    position: absolute;
    width: 0;
    height: 0;
    overflow: hidden;
  }
</style>
