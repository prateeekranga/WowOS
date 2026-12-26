<script lang="ts">
  import { devicePixelRatio as pixelRatio } from 'svelte/reactivity/window';
  import { onMount, untrack, type Snippet } from 'svelte';
  import { bridge } from '../../lib/bridge';
  import { piece } from '../../lib/glass/piece';
  import { OUTPUT_GLYPHS, WINDOWS_SOUNDS, inPlace, remembered } from '../../lib/hub';
  import { radioAfter } from '../../lib/roving';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  import type { SoundDetails } from '../../lib/types';
  import Glyph from '../../lib/ui/Glyph.svelte';
  import Slider from '../../lib/ui/Slider.svelte';
  import StatusGlyphs from '../../lib/ui/StatusGlyphs.svelte';

  // The page of sound in the Control Hub: what sound comes out of, and how loud each app is. `volume` draws the volume of the computer as on the
  // page of controls. How a tile, a badge and a name look is written in the frame (`Hub.svelte`); what each look changes of it is at the end of this
  // file.
  // Its sliders are always straight (`shape`): a thin line in List, the bar in the others. From 420 px the outputs and the apps stand side by side.

  let { volume, liquid = false, shape = 'bar', onback }: { volume: Snippet; liquid?: boolean; shape?: 'bar' | 'line'; onback: () => void } = $props();

  /** List's sound page: its sliders are thin lines, and it has no discs to light, so what is used has a check mark. */
  const slim = $derived(shape === 'line');
  /** Its tiles are pieces of glass on liquid glass, except where they have no surface of their own to be glass: a lens over nothing would only bend the panel. */
  const pieces = $derived(liquid && !slim);
  const s = $derived(shell.s!);
  /** What was read last. The core lets go of it when the hub is left, which can be a moment before this page is. */
  let last = $state.raw<SoundDetails | null>(null);
  $effect.pre(() => {
    if (s.status.sound) last = s.status.sound;
  });
  const details = $derived(s.status.sound ?? last);

  let backButton: HTMLButtonElement;
  onMount(() => {
    backButton.focus({ preventScroll: true });
    return () => clearTimeout(waiting);
  });

  // The output ------------------------------------------------------------------------------------

  const outputs = $derived(details?.outputs ?? []);
  const used = $derived(outputs.find((output) => output.current)?.id ?? null);
  /** The one that was just chosen. It is shown as the one that is used until the core says so, or until that has taken too long. */
  let asked = $state<string | null>(null);
  const PATIENCE = 2500;
  let waiting: ReturnType<typeof setTimeout> | undefined;
  /** Windows did not go along. */
  let refused = $state(false);
  const shown = $derived(asked ?? used);

  function choose(id: string) {
    refused = false;
    if (id === shown) return;
    asked = id;
    clearTimeout(waiting);
    waiting = setTimeout(() => {
      refused = used !== asked;
      asked = null;
    }, PATIENCE);
    void bridge().invoke('choose_output', { id });
  }
  $effect(() => {
    if (asked !== null && used === asked) {
      clearTimeout(waiting);
      asked = null;
    }
  });

  /** The row that Tab goes to. The arrow keys go from row to row and choose nothing: on the way to the third output the second would be used for a moment. */
  let stop = $state<string | null>(null);
  const stopAt = $derived([stop, shown].find((id) => outputs.some((output) => output.id === id)) ?? outputs[0]?.id);
  const buttons: Record<string, HTMLElement> = $state({});

  function onOutputKey(e: KeyboardEvent) {
    const next = radioAfter(e.key, outputs.findIndex((output) => output.id === stopAt), outputs.length);
    if (next === null || e.altKey || e.ctrlKey) return;
    e.preventDefault();
    stop = outputs[next]!.id;
    buttons[stop]?.focus();
  }

  // The apps --------------------------------------------------------------------------------------

  const PICTURE = 26;
  const ratio = $derived(pixelRatio.current || 1);
  let order = $state.raw<readonly string[]>([]);
  $effect.pre(() => {
    const apps = details?.apps;
    if (apps) order = remembered(untrack(() => order), apps);
  });
  const apps = $derived(
    inPlace(order, details?.apps ?? []).map((app) => ({ ...app, name: app.id === WINDOWS_SOUNDS ? t('hub.windowsSounds') : app.name })),
  );
</script>

<div class={['sound', { slim }]}>
  <header>
    <button class="back" bind:this={backButton} aria-label={t('hub.back')} onclick={onback}><Glyph name="back" size={14} /></button>
    <h2>{t('hub.sound')}</h2>
  </header>

  <div class="tile" {@attach pieces ? piece() : undefined}>{@render volume()}</div>

  <div class="scroll">
    {#if details}
      <section class="tile list" {@attach pieces ? piece() : undefined}>
        <h3 class="caption" id="hub-output">{t('hub.output')}</h3>
        {#if outputs.length === 0}
          <p class="detail none">{t('hub.nothingToHear')}</p>
        {:else}
          <div role="radiogroup" aria-labelledby="hub-output" tabindex="-1" onkeydown={onOutputKey}>
            {#each outputs as output (output.id)}
              <button
                class="output"
                role="radio"
                aria-checked={output.id === shown}
                tabindex={output.id === stopAt ? 0 : -1}
                bind:this={buttons[output.id]}
                onfocus={() => (stop = output.id)}
                onclick={() => choose(output.id)}
              >
                <span class={['badge', { on: output.id === shown }]}><Glyph name={OUTPUT_GLYPHS[output.kind]} /></span>
                <span class="words">
                  <span class="name" dir="auto">{output.name}</span>
                  {#if output.device}<span class="detail" dir="auto">{output.device}</span>{/if}
                </span>
                <!-- The one that is used, in a way that is not only a colour, for the look that has no lit disc for it. -->
                {#if slim && output.id === shown}<span class="check" aria-hidden="true"><Glyph name="check" size={14} /></span>{/if}
              </button>
            {/each}
          </div>
        {/if}
        <div role="status">
          {#if refused}<p class="refused">{t('hub.outputKept')}</p>{/if}
        </div>
      </section>

      <section class="tile list" aria-labelledby="hub-apps" {@attach pieces ? piece() : undefined}>
        <h3 class="caption" id="hub-apps">{t('hub.apps')}</h3>
        {#if apps.length === 0}
          <p class="detail none">{t('hub.noApps')}</p>
        {:else}
          <ul>
            {#each apps as app (app.id)}
              <li>
                <span class="picture">
                  {#if app.id === WINDOWS_SOUNDS}
                    <Glyph name="sound" size={18} />
                  {:else}
                    <img src={bridge().iconUrl(app.id, Math.ceil(PICTURE * ratio))} width={PICTURE} height={PICTURE} alt="" draggable="false" />
                  {/if}
                </span>
                <span class="middle">
                  <span class="line">
                    <span class="name" dir="auto">{app.name}</span>
                    {#if app.playing}<span class="detail">{t('hub.playing')}</span>{/if}
                  </span>
                  <Slider
                    {shape}
                    size={slim ? 14 : 16}
                    thick={slim ? 4 : undefined}
                    {liquid}
                    value={app.muted ? 0 : app.level}
                    label={t('hub.volumeOf', { name: app.name })}
                    onchange={(level) => bridge().invoke('set_app_volume', { id: app.id, level })}
                  />
                </span>
                <button
                  class={['round', { on: app.muted }]}
                  aria-label={t('hub.muteApp', { name: app.name })}
                  aria-pressed={app.muted}
                  onclick={() => bridge().invoke('mute_app', { id: app.id, muted: !app.muted })}
                >
                  <StatusGlyphs kind="volume" volume={{ level: 0, muted: true }} />
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/if}
  </div>

  <button
    class="tile row"
    aria-describedby="hub-opens-settings"
    onclick={() => bridge().invoke('run_action', { id: 'sound-settings' })}
    {@attach pieces ? piece() : undefined}
  >
    <span class="name">{t('hub.soundSettings')}</span>
  </button>
</div>

<style>
  .sound {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    margin: -2px 0 -2px -4px;
  }
  h2 {
    margin: 0;
    font: 600 14px/1.25 var(--font-display);
  }
  .back {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
  }
  .back:hover {
    background: var(--hover);
  }
  .back:active {
    background: var(--press);
  }

  /* As wide as the panel, so that the rings of what is in it are not cut off at its sides. */
  .scroll {
    display: grid;
    /* One column that is never wider than the page, so that the long name of an output or an app is cut short and does not push the rows out. */
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    gap: 10px;
    min-height: 0;
    margin: -4px -12px;
    padding: 4px 12px;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--fg-faint) transparent;
  }
  .sound > :global(.tile) {
    flex: none;
  }

  .list {
    padding: 10px 6px 6px;
  }
  .list h3 {
    margin: 0 6px 4px;
  }
  .none {
    margin: 0 6px 6px;
    white-space: normal;
  }
  .refused {
    margin: 4px 6px;
    font-size: 12px;
    line-height: 1.35;
  }
  [role='radiogroup']:focus-visible {
    outline: none;
  }

  .output {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 6px;
    border-radius: 10px;
  }
  .output:hover {
    background: var(--hover);
  }
  .output:active {
    background: var(--press);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: grid;
    grid-template-columns: 30px minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    padding: 6px;
  }
  .picture {
    display: grid;
    place-items: center;
    height: 30px;
  }
  .middle {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 4px;
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .line .detail {
    flex: none;
  }
  li .round {
    align-self: end;
    margin-bottom: -5px;
  }

  /* From 420 px the outputs and the apps stand side by side (Board is 456 wide). The page itself is the container: the look sets how wide it is. */
  .sound {
    container-type: inline-size;
  }
  @container (min-width: 420px) {
    .scroll {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      align-items: start;
    }
  }

  /* List has no tiles: the groups stand on the panel with a hairline between them, a row is 34 px, and the output that is used has a check mark where
     the other looks light a disc. */
  :global([data-look='list']) .sound {
    gap: 0;
  }
  :global([data-look='list']) .tile {
    border-radius: 0;
    background: none;
    box-shadow: none;
  }
  :global([data-look='list']) .scroll {
    gap: 0;
  }
  :global([data-look='list']) .scroll > .tile {
    border-top: 0.5px solid var(--separator);
  }
  :global([data-look='list']) .sound > .tile:first-of-type {
    padding: 4px 6px 8px;
  }
  :global([data-look='list']) .list {
    padding: 6px 0;
  }
  :global([data-look='list']) .list h3 {
    margin: 0 6px 2px;
    color: var(--fg-dim);
    font-size: 12px;
    font-weight: 600;
  }
  :global([data-look='list']) .output {
    min-height: 34px;
    padding: 2px 6px;
    border-radius: 8px;
  }
  :global([data-look='list']) .output .badge,
  :global([data-look='list']) .output .badge.on {
    background: none;
    border-radius: 8px;
    color: var(--fg);
  }
  :global([data-look='list']) .output .words {
    flex: 1;
  }
  .check {
    display: grid;
    place-items: center;
    flex: none;
  }
  :global([data-look='list']) li {
    padding: 4px 6px;
  }
  /* Its hairline is a line of its own, so that the rounded corners of the row do not cut it short. */
  :global([data-look='list']) .sound > .tile.row {
    position: relative;
    margin-top: 4px;
    padding: 8px 6px;
    border-radius: 8px;
  }
  :global([data-look='list']) .sound > .tile.row::before {
    content: '';
    position: absolute;
    inset: -4px 0 auto;
    height: 0.5px;
    background: var(--separator);
  }
  /* The mute button of an app stands level with the middle of its line. */
  .sound.slim li .round {
    margin-bottom: 2px;
  }
  :global([data-look='list']) .sound > button.tile:hover {
    background: var(--hover);
  }

  @media (forced-colors: active) {
    .output:hover,
    .back:hover {
      outline: var(--ring-hot);
      outline-offset: -2px;
    }
    .output:focus-visible,
    .back:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: -1px;
    }
  }
</style>
