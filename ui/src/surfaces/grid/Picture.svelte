<script lang="ts">
  import { bridge } from '../../lib/bridge';
  import type { Tile } from '../../lib/grid/arrange';

  // The picture at a place of the App Grid: the icon of an app, or for a folder a plate with small icons of what is in it.

  interface Props {
    tile: Tile;
    /** The size of an icon on the screen, in the display's own pixels. */
    pixels: number;
    /** Apps whose icon could not be loaded. */
    broken: ReadonlySet<string>;
    onbroken: (id: string) => void;
  }
  let { tile, pixels, broken, onbroken }: Props = $props();

  /** Up to four apps in a folder are drawn larger, so that they can be told apart. */
  const few = $derived(tile.kind === 'folder' && tile.apps.length <= 4);
  const appear = (e: Event) => (e.currentTarget as HTMLImageElement).classList.add('loaded');
</script>

{#if tile.kind === 'folder'}
  <span class={['folder', { few }]}>
    {#each tile.apps.slice(0, few ? 4 : 9) as app (app.key)}
      {#if broken.has(app.key)}
        <span class="gap"></span>
      {:else}
        <img src={bridge().iconUrl(app.key, Math.round(pixels * (few ? 0.36 : 0.23)))} alt="" draggable="false" onload={appear} onerror={() => onbroken(app.key)} />
      {/if}
    {/each}
  </span>
{:else if broken.has(tile.key)}
  <!-- The name is already the button's name; the letter is only a picture. -->
  <span class="blank" aria-hidden="true">{Array.from(tile.name)[0]?.toLocaleUpperCase()}</span>
{:else}
  <img class="icon" src={bridge().iconUrl(tile.key, pixels)} alt="" draggable="false" onload={appear} onerror={() => onbroken(tile.key)} />
{/if}

<style>
  img {
    opacity: 0;
    transition: opacity 0.14s linear;
  }
  img:global(.loaded) {
    opacity: 1;
  }
  .icon {
    display: block;
    width: var(--icon);
    height: var(--icon);
    filter: drop-shadow(0 4px 9px rgb(0 0 0 / 0.28));
  }

  /* The drawn icons leave a margin of about an eighth around their shape, so a tile is that much smaller than its box: the box (and so
     the layout) stays the size of an icon, and the tile looks the size of its neighbours. */
  .blank,
  .folder {
    --tile: calc(var(--icon) * 0.875);
    width: var(--tile);
    height: var(--tile);
    margin: calc((var(--icon) - var(--tile)) / 2);
    border-radius: 24%;
  }
  /* A tile with the app's first letter, for an icon that cannot be loaded. The grey is Search's symbol tile. */
  .blank {
    display: grid;
    place-items: center;
    color: #fff;
    background: linear-gradient(#8e98ab, #646d80);
    font: 600 calc(var(--tile) * 0.42) / 1 var(--font-display);
  }

  /* The small icons begin at the top left and keep their size and place as more come in. */
  .folder {
    display: grid;
    grid-template: repeat(3, 1fr) / repeat(3, 1fr);
    gap: 5%;
    padding: 12%;
    place-items: center;
    background: rgb(255 255 255 / 0.2);
    box-shadow:
      inset 0 0 0 0.5px rgb(255 255 255 / 0.3),
      0 4px 9px rgb(0 0 0 / 0.2);
  }
  .folder.few {
    grid-template: repeat(2, 1fr) / repeat(2, 1fr);
  }
  .folder img,
  .gap {
    display: block;
    width: 100%;
    aspect-ratio: 1;
  }
  .gap {
    border-radius: 24%;
    background: rgb(255 255 255 / 0.28);
  }

  @media (forced-colors: active) {
    .blank {
      background-image: none;
      background-color: ButtonFace;
      color: ButtonText;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .folder {
      background: Canvas;
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
  }
</style>
