<script lang="ts">
  import type { Snippet } from 'svelte';

  // A card that holds the rows of one kind of thing. Rows stand one under the other with a line between.
  //
  //   <Group><Toggle at="dock.magnify" /><Slide at="dock.magnifyScale" /></Group>

  let { children }: { children: Snippet } = $props();
</script>

<section>
  {@render children()}
</section>

<style>
  section {
    margin-bottom: 14px;
    border-radius: 10px;
    background: var(--card);
    box-shadow: 0 0 0 0.5px var(--card-edge);
  }
  /* The line between two rows is the card's to draw: a row cannot tell what stands beside it. */
  section > :global(.row + .row) {
    box-shadow: inset 0 0.5px 0 var(--separator);
  }

  @media (forced-colors: active) {
    section {
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
    section > :global(.row + .row) {
      box-shadow: none;
      border-top: 1px solid CanvasText;
    }
  }
</style>
