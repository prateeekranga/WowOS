<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { devicePixelRatio as pixelRatio } from 'svelte/reactivity/window';
  import { bridge } from '../../lib/bridge';
  import Liquid from '../../lib/glass/Liquid.svelte';
  import { prewarm } from '../../lib/glass/lens';
  import { piece } from '../../lib/glass/piece';
  import { drawsLiquid, paneOf, paneStyleText } from '../../lib/glass/steps';
  import { localeFor } from '../../lib/locale';
  import { HEADER, ICON, INSET, PLAYER, TEXT_PAD, factsOf, layoutQuick, notesOf, patienceFor, saidBy, shapeOf, type QuickLayout, type Size } from '../../lib/quick';
  import { plain } from '../../lib/search/files';
  import { keepSecondClick } from '../../lib/second-click';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  import type { PanelPlacement, QuickShow } from '../../lib/types';

  // The file that is selected in File Explorer, large. The core says what is in it, this page draws that and says how large it is, and
  // the core places the window of this page. The window never has the keyboard: the arrow keys go on moving in File Explorer, and the
  // core then sends the next file.
  //
  // This page gets text, and pictures that Windows made. A film, a sound, a drawing or a PDF is in a frame, which knows nothing of the
  // program (`frame.html`). It is made here unseen, says how large it is, and is then shown.

  /** Room around the window's content for its shadow. The core makes the window this much larger on each side. */
  const PAD = 28;

  /** A file, how large its frame says it is, and how it is laid out. */
  interface Layer {
    show: QuickShow;
    natural: Size | null;
    layout: QuickLayout;
  }

  /** What is on the screen, and what takes its place as soon as it can be seen. */
  let current = $state.raw<Layer | null>(null);
  let coming = $state.raw<Layer | null>(null);
  let backdrop = $state<string | null>(null);
  let visible = $state(false);
  /** It has been put away, and fades: its window stays for that long (`goodbye.rs`). */
  let leaving = $state(false);
  let waiting: ReturnType<typeof setTimeout> | undefined;
  const frames = new Map<number, HTMLIFrameElement>();
  let words = $state<HTMLElement>();

  /** In this order: what is shown first is made first, and a frame that is moved in the page would load again. */
  const layers = $derived([current, coming].filter((layer) => layer !== null));
  const top = $derived(current ?? coming);
  /** The pane of the file that is shown. The core keeps the one it opened with from file to file, so it is the same one all the time that Quick Preview is open. */
  const pane = $derived(top && paneOf(top.show));
  /** The glass is drawn by the sheet of liquid glass and not by the box (`Liquid.svelte`). */
  const liquid = $derived(pane !== null && drawsLiquid(pane, backdrop));
  /** The sheet, to ask it whether its lens is there before the preview is shown. */
  let sheet = $state<ReturnType<typeof Liquid>>();
  const ratio = $derived(pixelRatio.current || 1);
  const locale = $derived(localeFor(shell.s?.appearance.region));
  const iconUrl = (key: string, size: number) => bridge().iconUrl(key, Math.ceil(size * ratio));

  function lay(show: QuickShow, natural: Size | null): Layer {
    return { show, natural, layout: layoutQuick(show, natural, ratio, visible && current ? current.layout : null) };
  }

  /** Loads a picture before it is shown, so that there is no moment without it. One that cannot be loaded is let be. */
  async function load(url: string): Promise<void> {
    const picture = new Image();
    picture.src = url;
    await picture.decode().catch(() => undefined);
  }

  function reset() {
    clearTimeout(waiting);
    // With its frame gone, a film is no longer heard.
    [current, coming, backdrop, visible, leaving] = [null, null, null, false, false];
  }

  function show(next: QuickShow) {
    // Opened again while the one before still fades: it comes in as any other.
    if (leaving) reset();
    clearTimeout(waiting);
    coming = lay(next, null);
    const patience = patienceFor(next);
    if (patience === 0) return void put();
    waiting = setTimeout(() => void put(), patience);
    if (shapeOf(next) === 'picture') void load(next.picture!.url).then(() => void (coming?.show.token === next.token && put()));
    // Where the engine does not show these at all, its frame would stay empty.
    if (shapeOf(next) === 'pages' && navigator.pdfViewerEnabled === false) act(next, 'refused');
  }

  /** What has been waited for is shown. */
  async function put() {
    clearTimeout(waiting);
    if (!coming) return;
    [current, coming] = [coming, null];
    await place();
  }

  async function place() {
    const token = current?.show.token;
    await tick();
    if (!current || current.show.token !== token) return;
    if (shapeOf(current.show) === 'text' && !current.natural) {
      // How high a text is, is seen when it is there.
      current = lay(current.show, { width: 0, height: words?.offsetHeight ?? 0 });
      await tick();
      if (current?.show.token !== token) return;
    }
    const { width, height } = current.layout;
    const placed = await bridge().invoke<PanelPlacement | null>('quick_ready', { token, width, height, pad: PAD });
    // The core says nothing about a file that it has gone on from.
    if (!placed || current?.show.token !== token) return;
    if (placed.backdrop && placed.backdrop !== backdrop) await load(placed.backdrop);
    if (current?.show.token !== token) return;
    backdrop = placed.backdrop;
    // Liquid glass is shown with its lens, or without it after 100 ms, and then stays without it.
    if (liquid && !visible) await sheet?.ready(100);
    if (current?.show.token !== token) return;
    visible = true;
  }

  /** A frame has said something. */
  function heard(e: MessageEvent) {
    const layer = layers.find(({ show }) => frames.get(show.token)?.contentWindow === e.source);
    const said = saidBy(e.data);
    if (!layer || !said || leaving) return;
    if (said === 'failed') return act(layer.show, 'refused');
    if (layer === coming) {
      coming = lay(layer.show, said);
      void put();
    } else {
      // It took longer than was waited for.
      current = lay(layer.show, said);
      void place();
    }
  }

  function act(show: QuickShow, what: 'open' | 'close' | 'refused') {
    bridge()
      .invoke('quick_act', { token: show.token, act: what })
      .catch((error: unknown) => console.warn(`quick preview: ${what}`, error));
  }

  onMount(() => {
    // The lenses of liquid glass are made ahead in idle moments, so that the first Quick Preview does not make them.
    if (shell.s?.settings.appearance.material === 'liquid') {
      prewarm([['panel', 14]]);
    }
    const b = bridge();
    const stops = [
      b.listen<QuickShow>('quick://show', show),
      b.listen('quick://leave', () => {
        // One that had not appeared yet has nothing to fade.
        if (!visible) return reset();
        clearTimeout(waiting);
        coming = null;
        leaving = true;
        // A film or a sound is not heard while it fades, as if its frame had gone already.
        for (const frame of frames.values()) frame.contentWindow?.postMessage({ hush: true }, '*');
      }),
      b.listen('quick://hide', reset),
    ];
    // Nothing is asked of this page before it says that it is listening.
    void Promise.all(stops)
      .then(() => b.invoke('surface_loaded'))
      .catch((error: unknown) => console.error(error));
    return () => stops.forEach((stop) => void stop.then((off) => off()));
  });
</script>

<svelte:window onmessage={heard} />

{#if top && pane}
  {const name = $derived(plain(top.show.name))}
  {const facts = $derived(factsOf(top.show, top.natural, locale).join(' · '))}
  <div
    class={['box', { visible, leaving, plain: backdrop === null, liquid }]}
    data-scheme={pane.scheme}
    data-material={pane.material}
    data-glass={pane.step}
    role="group"
    aria-label={t('quick.label', { name })}
    style={paneStyleText(pane)}
    style:left="{PAD}px"
    style:top="{PAD}px"
    style:width="{top.layout.width}px"
    style:height="{top.layout.height}px"
    style:--header="{HEADER}px"
    style:--inset="{INSET}px"
    style:--backdrop={liquid ? undefined : backdrop ? `url("${backdrop}")` : 'none'}
    inert={leaving}
  >
    <Liquid {pane} surface="panel" image={backdrop} bind:this={sheet} />
    <header>
      <button
        class="close"
        aria-label={t('quick.close')}
        {@attach liquid ? piece() : undefined}
        onclick={(e) => {
          keepSecondClick(e);
          act(top.show, 'close');
        }}
      >
        <svg viewBox="0 0 10 10" width="9" height="9" aria-hidden="true"><path d="M1 1l8 8M9 1L1 9" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" fill="none" /></svg>
      </button>
      <div class="words">
        <bdi class="name" title={name}>{name}</bdi>
        {#if facts}<span class="facts tabular">{facts}</span>{/if}
      </div>
      {#if top.show.opens}
        <button
          class="pill"
          {@attach liquid ? piece() : undefined}
          onclick={(e) => {
            keepSecondClick(e);
            act(top.show, 'open');
          }}
        >
          {top.show.app ? t('quick.openWith', { app: plain(top.show.app) }) : t('quick.open')}
        </button>
      {/if}
    </header>
    <p class="sr-only" role="status">{visible ? [name, facts].filter(Boolean).join(', ') : ''}</p>

    <div class="stage">
      {#each layers as { show, layout } (show.token)}
        {const shape = $derived(shapeOf(show))}
        <div class={['layer', shape, { coming: show !== current?.show }]}>
          {#if shape === 'text'}
            <!-- The page does not have the keyboard, so nothing could be done with words that are selected here. -->
            <div class="sheet" style:padding="{TEXT_PAD}px">
              <pre dir="auto" bind:this={words}>{show.text}</pre>
              {#if show.more}<p class="more">{t('quick.more')}</p>{/if}
            </div>
          {:else if shape === 'picture'}
            <img src={show.picture!.url} alt="" style:width="{layout.content!.width}px" style:height="{layout.content!.height}px" />
          {:else if show.frame}
            {#if shape === 'sound'}
              {#if show.picture}<img class="cover" src={show.picture.url} alt="" />{:else}<img src={iconUrl(show.icon, ICON)} width={ICON} height={ICON} alt="" />{/if}
            {/if}
            <iframe
              title={t('quick.label', { name })}
              src={show.frame}
              allow="autoplay"
              style:width={layout.content ? `${layout.content.width}px` : null}
              style:height={layout.content ? `${layout.content.height}px` : shape === 'sound' ? `${PLAYER}px` : null}
              {@attach (frame) => {
                frames.set(show.token, frame);
                return () => frames.delete(show.token);
              }}
              onload={() => {
                // The engine's own page for these says nothing.
                if (shape === 'pages' && coming?.show === show) void put();
              }}
            ></iframe>
          {:else}
            <div class="icon">
              <img src={iconUrl(show.icon, ICON)} width={ICON} height={ICON} alt="" />
              {#if show.reading}<span class="wheel" role="img" aria-label={t('quick.reading')}></span>{/if}
            </div>
            {#each notesOf(show, locale) as note (note)}<p>{note}</p>{/each}
          {/if}
        </div>
      {/each}
    </div>
  </div>
{/if}

<style>
  .box {
    position: absolute;
    display: flex;
    flex-direction: column;
    border-radius: 14px;
    color: var(--fg);
    background-image: linear-gradient(var(--panel-tint), var(--panel-tint)), var(--backdrop);
    background-size:
      auto,
      100% 100%;
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      var(--shadow-panel);
    opacity: 0;
    transform: scale(0.97);
  }
  .box[data-scheme='dark'] {
    --sheet: rgb(22 24 30 / 0.72);
  }
  .box[data-scheme='light'] {
    --sheet: rgb(255 255 255 / 0.82);
  }
  .box.plain {
    background: var(--panel-solid);
  }
  /* Liquid glass: the sheet draws the picture, the tint, the light on the rim and the lift; the box grows out of its middle, from .86 of its size, in no
     more time than it takes today. Frosted glass appears as it always did. */
  @media not (forced-colors: active) {
    .box.liquid {
      isolation: isolate;
      background: none;
      box-shadow: none;
      transform: scale(var(--grow-from));
    }
    .box.liquid.visible {
      transform: none;
      transition:
        opacity 0.12s linear,
        transform 0.18s var(--grow-ease);
    }
  }
  /* As it appears. Going from file to file it is simply there. */
  .box.visible {
    opacity: 1;
    transform: none;
    transition:
      opacity 0.12s linear,
      transform 0.18s var(--ease-out);
  }
  /* Put away: it fades where it stands, and its window goes when that is over (`goodbye.rs`). */
  .box.visible.leaving,
  .box.liquid.visible.leaving {
    opacity: 0;
    transform: scale(0.985);
    transition:
      opacity 0.1s linear,
      transform 0.1s var(--ease-press);
  }

  header {
    flex: none;
    display: flex;
    align-items: center;
    gap: 11px;
    height: var(--header);
    padding: 0 10px 0 12px;
  }
  .close {
    flex: none;
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--well);
  }
  .close:hover {
    color: #fff;
    background: var(--danger);
  }
  .words {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
  }
  .words > * {
    max-width: 100%;
    min-width: 0;
    overflow-x: clip;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .name {
    line-height: 18px;
    font-weight: 600;
  }
  .facts {
    line-height: 15px;
    font-size: 11.5px;
    color: var(--fg-dim);
  }
  .pill {
    flex: none;
    max-width: 45%;
    height: 26px;
    padding: 0 13px;
    min-width: 0;
    overflow-x: clip;
    white-space: nowrap;
    text-overflow: ellipsis;
    border-radius: 13px;
    background: var(--well);
  }
  .pill:hover {
    background: var(--press);
  }

  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    margin: 0 var(--inset) var(--inset);
  }
  .layer {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    border-radius: 8px;
    overflow: hidden;
  }
  /* It has to be drawn to be ready, so it is there and not seen. */
  .layer.coming {
    opacity: 0;
    pointer-events: none;
  }

  img,
  iframe {
    display: block;
    flex: none;
    border: 0;
  }
  .picture img,
  .frame iframe {
    border-radius: 6px;
  }
  .pages iframe {
    width: 100%;
    height: 100%;
  }
  .frame iframe {
    color-scheme: inherit;
  }

  .sheet {
    width: 100%;
    height: 100%;
    overflow: auto;
    background: var(--sheet);
    border-radius: inherit;
  }
  pre {
    margin: 0;
    font-family: 'Cascadia Mono', Consolas, ui-monospace, monospace;
    font-size: 13px;
    /* The usual weight of this font is close to bold beside that of the interface. */
    font-weight: 350;
    line-height: 19px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    tab-size: 4;
  }
  .more {
    margin: 12px 0 0;
    color: var(--fg-dim);
  }

  .sound {
    gap: 20px;
  }
  .sound iframe {
    width: 100%;
    max-width: 480px;
  }
  /* On a small display it gives way to the player. */
  .cover {
    flex: 0 1 auto;
    min-height: 0;
    max-width: 220px;
    max-height: 220px;
    border-radius: 8px;
    box-shadow: 0 0 0 0.5px var(--glass-rim);
  }

  .card {
    gap: 7px;
    text-align: center;
  }
  .card p {
    margin: 0;
    padding: 0 24px;
    font-size: 12px;
    color: var(--fg-dim);
  }
  .icon {
    position: relative;
    display: grid;
    margin-bottom: 4px;
  }
  .wheel {
    position: absolute;
    right: -26px;
    bottom: 6px;
    width: 18px;
    height: 18px;
    border: 2px solid var(--well);
    border-top-color: var(--fg-dim);
    border-radius: 50%;
    animation: turn 0.9s linear infinite;
  }
  @keyframes turn {
    to {
      transform: rotate(1turn);
    }
  }

  /* A Windows contrast theme draws no pictures of the page and no shadows: the glass becomes one solid sheet with an edge. */
  @media (forced-colors: active) {
    .box,
    .box.plain {
      background-image: none;
      background-color: Canvas;
      box-shadow: none;
      outline: var(--ring);
      outline-offset: -1px;
    }
    .close,
    .pill {
      color: ButtonText;
      background: ButtonFace;
      outline: var(--ring-button);
      outline-offset: -1px;
    }
    .close:hover,
    .pill:hover {
      forced-color-adjust: none;
      color: HighlightText;
      background: Highlight;
    }
    .facts {
      line-height: 17px;
    }
    .sheet {
      background: Canvas;
      outline: var(--ring);
      outline-offset: -1px;
    }
    .wheel {
      border-color: GrayText;
      border-top-color: CanvasText;
    }
  }
</style>
