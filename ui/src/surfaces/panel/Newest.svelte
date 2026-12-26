<script lang="ts">
  import { onMount } from 'svelte';
  import { devicePixelRatio as pixelRatio } from 'svelte/reactivity/window';
  import { bridge } from '../../lib/bridge';
  import { piece } from '../../lib/glass/piece';
  import { step, type Step } from '../../lib/grid/layout';
  import { localeFor } from '../../lib/locale';
  import { Look } from '../../lib/look.svelte';
  import { PICTURE, ROW_GAP, TILE, hintOfNewest, newestShape, spokenNewest } from '../../lib/newest';
  import { OPEN_FOLDER } from '../../lib/panel';
  import { plain } from '../../lib/search/files';
  import { keepSecondClick } from '../../lib/second-click';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  import type { NewestRequest } from '../../lib/types';
  import Glyph from '../../lib/ui/Glyph.svelte';

  // The newest files of a folder in the dock (Downloads, or one the person put there), each with a picture of what is in it. A click opens one; with Ctrl it is shown in its folder. Space
  // shows it large, as in File Explorer.
  // The core knows the files by their number, and a picture by a word: no path ever comes here.

  /** `clear` is how high the panel can be without covering its icon, CSS pixels, when the core says it. `liquid`: the glass is liquid, and its key is a piece of glass. */
  let {
    request,
    clear,
    onpick,
    liquid = false,
  }: { request: NewestRequest; clear?: number | null; onpick: (id: string | null) => void; liquid?: boolean } = $props();

  const shape = $derived(newestShape(request.files.length, clear));
  const files = $derived(request.files.slice(0, shape.shown));
  const ratio = $derived(pixelRatio.current || 1);
  const count = $derived.by(() => {
    if (shape.shown >= request.all) return '';
    const number = new Intl.NumberFormat(localeFor(shell.s?.appearance.region));
    return t('newest.some', { shown: number.format(shape.shown), all: number.format(request.all) });
  });

  /** What has become of the picture of each file. Until it is there, and where there is none, the picture of its kind is shown. */
  let pictures = $state<Record<number, 'here' | 'none'>>({});
  const iconUrl = (key: string) => bridge().iconUrl(key, Math.ceil(PICTURE * ratio));

  const tiles: HTMLElement[] = $state([]);
  /** The file that Tab goes to: the one that had the keyboard last. */
  let stop = $state(0);
  /** One is being opened. The panel goes when the core has it, and until then a second click is the end of a double click. */
  let chosen = $state(-1);

  function open(row: number, reveal: boolean) {
    if (chosen >= 0) return;
    chosen = row;
    bridge()
      .invoke('open_newest_file', { set: request.set, row, reveal })
      .catch((error: unknown) => {
        // The core does not have this list any more. What could not be opened, the dock says.
        console.warn('newest: the file was not opened', error);
        onpick(null);
      });
  }

  /** Quick Preview of one of the files, in a window of its own. */
  const look = new Look();

  /** Shows a file large, or puts that away if it is the one that is shown. */
  function preview(row: number) {
    if (look.open && row === stop) return look.close();
    stop = row;
    // The arrow keys go on from there.
    tiles[row]?.focus();
    look.start(plain(files[row]!.name), request.set, row);
  }

  // The preview goes along with the keyboard.
  $effect(() => {
    if (look.open) look.follow(request.set, stop);
  });

  onMount(() => {
    const listening = look.connect();
    return () => void listening.then((end) => end());
  });

  /** Escape puts away what is in front, which is the preview. The panel's own Escape comes after this (`Panel.svelte`). */
  function onEscape(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !look.open) return;
    e.stopPropagation();
    e.preventDefault();
    look.close();
  }

  const STEPS: Record<string, Step> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Home: 'first', End: 'last' };

  function onKey(e: KeyboardEvent) {
    const at = tiles.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'Enter' && e.ctrlKey && at >= 0) {
      e.preventDefault();
      open(at, true);
      return;
    }
    if (e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return;
    // On a button that is not a file, Space presses that.
    if (e.key === ' ' && files.length > 0 && (at >= 0 || !(document.activeElement instanceof HTMLButtonElement))) {
      e.preventDefault();
      // As long as no file has the keyboard, the one under the pointer is meant, or else the newest.
      const under = tiles.findIndex((tile) => tile.matches(':hover'));
      if (!e.repeat) preview(at >= 0 ? at : under >= 0 ? under : stop);
      return;
    }
    const how = STEPS[e.key];
    if (!how) return;
    e.preventDefault();
    const next = step(at, files.length, shape.columns, Math.max(1, files.length), how);
    if (next < 0) return;
    stop = next;
    tiles[next]?.focus();
  }
</script>

<svelte:window onkeydown={onKey} onkeydowncapture={onEscape} />

<div
  class="newest"
  role="dialog"
  aria-label={plain(request.name)}
  aria-describedby={count ? 'newest-count' : undefined}
  tabindex="-1"
  style:--columns={shape.columns}
  style:--tile-w="{TILE.width}px"
  style:--tile-h="{TILE.height}px"
  style:--gap="{ROW_GAP}px"
  style:--picture="{PICTURE}px"
>
  <header>
    <div class="words">
      <h1><bdi>{plain(request.name)}</bdi></h1>
      {#if count}<p id="newest-count" class="tabular">{count}</p>{/if}
    </div>
    <button
      class="pill"
      {@attach liquid ? piece() : undefined}
      onclick={(e) => {
        keepSecondClick(e);
        onpick(OPEN_FOLDER);
      }}
    >
      {t('dock.openFolder')}
    </button>
  </header>

  {#if files.length === 0}
    <p class="none">{t('newest.none')}</p>
  {:else}
    <div class="sr-only" role="status">{look.said}</div>
    <ul>
      {#each files as file, i (i)}
        <li>
          <button
            class={['tile', { chosen: chosen === i }]}
            tabindex={i === stop ? 0 : -1}
            aria-label={spokenNewest(file)}
            aria-keyshortcuts={file.folder || file.runs ? 'Space' : 'Control+Enter Space'}
            onclick={(e) => {
              keepSecondClick(e);
              open(i, e.ctrlKey);
            }}
            onfocus={() => (stop = i)}
            bind:this={tiles[i]}
          >
            <!-- The tooltip is not on the button, where it would be read out as well as the name. -->
            <span class="inside" title={hintOfNewest(file)}>
              <span class="picture">
                {#if pictures[i] !== 'here'}
                  <!-- It waits a moment for the file's own picture, which is there at once as a rule. -->
                  <img class={{ waits: file.picture !== null && pictures[i] === undefined }} src={iconUrl(file.icon)} alt="" draggable="false" />
                {/if}
                {#if file.picture !== null && pictures[i] !== 'none'}
                  <!-- As large as it was made, which is in device pixels. -->
                  <img
                    class={['own', { here: pictures[i] === 'here' }]}
                    srcset="{iconUrl(file.picture)} {ratio}x"
                    alt=""
                    draggable="false"
                    onload={() => (pictures[i] = 'here')}
                    onerror={() => (pictures[i] = 'none')}
                  />
                {/if}
              </span>
              <span class="name"><bdi>{plain(file.name)}</bdi></span>
            </span>
          </button>
          <!-- For the mouse. For the keyboard and for a screen reader it is a key of the file. -->
          <button
            class="eye"
            tabindex="-1"
            aria-hidden="true"
            title={t('newest.preview')}
            onclick={(e) => {
              // A finger does not see this button before it taps there, and means the file.
              if (e instanceof PointerEvent && e.pointerType === 'touch') open(i, false);
              // The second click of a double click would put it away again.
              else if (e.detail < 2) preview(i);
            }}
          >
            <Glyph name="eye" />
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .newest {
    padding: 14px 14px 12px;
  }
  /* The panel puts the page's focus here so a screen reader names it; the files carry the visible ring. */
  .newest:focus-visible {
    outline: none;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: calc(var(--columns) * var(--tile-w));
    height: 38px;
    margin-bottom: 10px;
    padding: 0 6px;
  }
  .words {
    min-width: 0;
  }
  h1 {
    margin: 0;
    font: 600 16px/1.25 var(--font-display);
    min-width: 0;
    overflow-x: clip;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  p {
    margin: 0;
  }
  #newest-count {
    font-size: 11.5px;
    color: var(--fg-dim);
  }
  .pill {
    flex: none;
    padding: 5px 11px;
    border-radius: 13px;
    font-size: 12px;
    font-weight: 600;
    background: var(--well);
  }
  .pill:hover {
    background: color-mix(in srgb, var(--well), var(--fg) 8%);
  }
  .pill:active {
    background: color-mix(in srgb, var(--well), var(--fg) 16%);
  }
  .none {
    padding: 26px 0 34px;
    text-align: center;
    color: var(--fg-dim);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(var(--columns), var(--tile-w));
    row-gap: var(--gap);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    position: relative;
  }
  .eye {
    position: absolute;
    right: 3px;
    top: 3px;
    width: 26px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: var(--panel-solid);
    opacity: 0;
  }
  li:hover .eye {
    opacity: 1;
  }
  .eye:hover {
    background: color-mix(in srgb, var(--panel-solid), var(--fg) 12%);
  }
  .eye:active {
    background: color-mix(in srgb, var(--panel-solid), var(--fg) 22%);
  }
  .tile {
    display: block;
    width: var(--tile-w);
    height: var(--tile-h);
    border-radius: 12px;
    text-align: center;
  }
  .inside {
    display: block;
    height: 100%;
    padding: 7px 5px 0;
  }
  li:hover .tile {
    background: var(--hover);
  }
  li .tile:active,
  li .tile.chosen {
    background: var(--press);
  }

  .picture {
    display: grid;
    place-items: center;
    width: var(--picture);
    height: var(--picture);
    margin: 0 auto 6px;
  }
  /* The two pictures lie over each other. */
  .picture img {
    grid-area: 1 / 1;
    max-width: 100%;
    max-height: 100%;
    animation: come 0.12s linear both;
  }
  .picture .waits {
    animation-delay: 0.15s;
  }
  .picture .own {
    border-radius: 3px;
    filter: drop-shadow(0 1px 2px rgb(0 0 0 / 0.28));
    opacity: 0;
    animation: none;
    transition: opacity 0.12s linear;
  }
  .picture .own.here {
    opacity: 1;
  }
  @keyframes come {
    from {
      opacity: 0;
    }
  }

  /* Two lines, and the rest is cut: the tooltip has all of it. */
  .name {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    /* For the feet of letters such as g, which reach out of the second line. */
    padding-bottom: 1px;
    font-size: 11.5px;
    line-height: 14px;
    overflow-wrap: anywhere;
  }

  /* Windows contrast themes: what a colour behind a file or a button said, a line around it says. */
  @media (forced-colors: active) {
    .pill {
      outline: var(--ring-button);
      outline-offset: -1px;
    }
    .pill:hover,
    li:hover .tile,
    .tile.chosen {
      outline: var(--ring-hot);
      outline-offset: -2px;
    }
    /* The edge above is stronger than the ring that every button has (`app.css`), so the ring is said again here. */
    .pill:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
    .picture .own {
      filter: none;
    }
    .eye {
      outline: var(--ring-button);
      outline-offset: -1px;
    }
    .eye:hover {
      outline: var(--ring-hot);
      outline-offset: -1px;
    }
    .name {
      line-height: 16px;
    }
  }
</style>
