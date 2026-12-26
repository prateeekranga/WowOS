<script lang="ts">
  import { gradientOf } from '../../../lib/wallpaper';

  // A small picture of a wallpaper that never leaves a hole and never jumps. It fills the box it stands in, which has its shape: until the picture
  // is there the box shows the colours of its set blended softly, and when a new address is given the picture that is there stays until the new one
  // has come (an `img` keeps what it shows while the next picture is on its way), so a change of colours or Another One is a swap and not a flash.
  // A picture that cannot be had (a set that the stand-in has no picture for, a core that is busy) leaves the colours, which are right anyway.
  //
  //   <WallPicture src={url} colours={set.dark} />
  //
  // `src` is empty while there is nothing to ask for yet. The picture is decoration: the name of what it shows is read from the card around it.
  // `turn` is how many degrees the colours are turned round the wheel here, for a picture that was not made turned: the stand-in's small pictures are
  // of the painter at hue 0, and its page turns them with this; the real core draws the hue into the picture, and the page leaves `turn` at 0.

  let { src, colours, turn = 0 }: { src: string; colours: readonly string[]; turn?: number } = $props();

  const fill = $derived(gradientOf(colours));

  let img = $state<HTMLImageElement>();
  /** The `img` holds a picture. True from the first `load`, and kept while another address is on its way; false after one that failed. */
  let have = $state(false);

  // A picture that was in the engine's memory is complete before any `load` is heard.
  $effect(() => {
    if (img && src !== '' && img.complete && img.naturalWidth > 0) have = true;
  });
</script>

<span class="art" style:background={fill || undefined} style:filter={turn === 0 ? undefined : `hue-rotate(${turn}deg)`}>
  {#if src !== ''}
    <img bind:this={img} class={{ ready: have }} {src} alt="" draggable="false" onload={() => (have = true)} onerror={() => (have = false)} />
  {/if}
</span>

<style>
  .art {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: var(--well);
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 0.22s var(--ease-out);
  }
  /* Faded in from the colours the first time, and then left as it is: a picture that replaces another is not faded. */
  img.ready {
    opacity: 1;
  }

  @media (forced-colors: active) {
    /* A picture of the wallpaper is the thing that is shown, and a contrast theme must not repaint it. */
    .art,
    img {
      forced-color-adjust: none;
    }
  }
</style>
