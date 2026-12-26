<script lang="ts">
  import { pixelsText, type SizeChoice } from '../../../lib/wallpaper';
  import { t } from '../../../lib/strings';
  import type { WallpaperSaveSize, WallpaperSaving } from '../../../lib/types';

  // The controls of the row `Save a copy`: a list of sizes with their pixels, the button, and while a copy is written how far it is with a way to
  // stop it; afterwards the name of the file and a button that shows it in its folder. What happened is said in a status area that is always on the
  // page, so that it is heard when it comes. The size is the page's to keep (it is no setting), and so are the calls to the core.
  //
  //   <WallSave {ready} {what} {sizes} {size} {onsize} {saving} {saved} {outcome} {onsave} {onstop} {onshow} describedby="row-wallpaper-save-note" />

  let {
    ready,
    what,
    sizes,
    size,
    onsize,
    saving,
    saved,
    outcome,
    onsave,
    onstop,
    onshow,
    describedby,
  }: {
    /** Whether the core has said which designs there are, so that there is something to save. A copy that is being written can be stopped all the same. */
    ready: boolean;
    /** The picture that is saved, `Ridges, rose, dark`: the design and the colours that are chosen, whatever is on the desktop. */
    what: string;
    sizes: readonly SizeChoice[];
    size: WallpaperSaveSize;
    onsize: (size: WallpaperSaveSize) => void;
    /** The copy that is being written, with how far it is; null while none is. */
    saving: WallpaperSaving | null;
    /** The name of the file that was saved last. */
    saved: string | null;
    /** What came of the last try, when it did not end in a file: stopped, failed, or refused as busy. */
    outcome: 'stopped' | 'failed' | 'busy' | null;
    onsave: () => void;
    onstop: () => void;
    onshow: () => void;
    describedby?: string;
  } = $props();

  const nameOf = (one: SizeChoice) => t('wallpaper.size.option', { name: t(`wallpaper.size.${one.size}`), pixels: pixelsText(one) });
  const said = $derived(
    saving ? 'wallpaper.save.saving' : outcome === 'failed' ? 'wallpaper.save.failed' : outcome === 'busy' ? 'wallpaper.save.busy' : outcome === 'stopped' ? 'wallpaper.save.stopped' : null,
  );
  /** A file is named only while it is the last thing that happened. */
  const file = $derived(!saving && outcome === null ? saved : null);
</script>

<div class="save">
  <div class="line">
    <span class="what">{what}</span>
    <select aria-label={t('wallpaper.size.list')} aria-describedby={describedby} disabled={saving !== null} value={size} onchange={(e) => onsize(e.currentTarget.value as WallpaperSaveSize)}>
      {#each sizes as one (one.size)}
        <option value={one.size}>{nameOf(one)}</option>
      {/each}
    </select>
    {#if saving}
      <progress max="1" value={saving.done} aria-label={t('wallpaper.save.progress')}></progress>
      <button class="push" onclick={onstop}>{t('wallpaper.button.stop')}</button>
    {:else}
      <button class="push" disabled={!ready} aria-describedby={ready ? undefined : describedby} onclick={onsave}>{t('wallpaper.button.save')}</button>
    {/if}
  </div>
  <div class={['after', { quiet: !said && !file }]}>
    <span class="status" role="status">
      {#if said}{t(said)}{:else if file}{t('wallpaper.save.saved', { name: file })}{/if}
    </span>
    {#if file}<button class="push" onclick={onshow}>{t('wallpaper.button.show')}</button>{/if}
  </div>
</div>

<style>
  .save {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .line,
  .after {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
  }
  .what {
    font-weight: 500;
  }
  /* With nothing to say the line takes no room, though its status area stays on the page, where what is put into it is heard. */
  .after.quiet {
    margin-top: -8px;
  }
  .status {
    flex: 1 1 14em;
    min-width: 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--fg-dim);
    overflow-wrap: anywhere;
  }
  progress {
    flex: 1 1 8em;
    min-width: 6em;
    max-width: 18em;
    height: 6px;
    appearance: none;
    border: 0;
    border-radius: 3px;
    overflow: hidden;
    background: var(--well);
  }
  progress::-webkit-progress-bar {
    background: var(--well);
  }
  progress::-webkit-progress-value {
    border-radius: 3px;
    background: var(--accent);
    transition: width 0.2s var(--ease-out);
  }

  .push {
    height: 26px;
    padding: 0 12px;
    border-radius: 6px;
    background: var(--well);
    box-shadow: inset 0 0 0 0.5px var(--separator);
  }
  .push:hover {
    background: var(--press);
  }
  .push:disabled {
    opacity: 0.45;
    background: var(--well);
  }

  /* The list is drawn as the lists of the corners are; an engine that does not know a list of this kind draws its own, which reads as well. */
  select {
    min-width: 0;
    height: 28px;
    padding: 0 10px;
    border: 0;
    border-radius: 7px;
    font: inherit;
    color: var(--fg);
    background: var(--well);
    box-shadow: 0 0 0 1px var(--control-edge);
    cursor: default;
  }
  select:hover:not(:disabled) {
    background: var(--press);
  }
  select:disabled {
    opacity: 0.55;
  }
  select:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
  option {
    color: var(--fg);
    background: var(--page);
  }
  @supports (appearance: base-select) {
    select,
    select::picker(select) {
      appearance: base-select;
    }
    select {
      display: flex;
      align-items: center;
    }
    select::picker-icon {
      margin-left: auto;
      color: var(--fg-dim);
      scale: 0.8;
    }
    select::picker(select) {
      margin: 4px 0;
      padding: 4px;
      border: 0;
      border-radius: 10px;
      background: var(--page);
      box-shadow: var(--shadow-panel);
    }
    option {
      min-height: 26px;
      padding: 0 10px 0 6px;
      border-radius: 6px;
      gap: 6px;
      background: none;
    }
    option:hover,
    option:focus-visible {
      outline: 0;
      color: var(--accent-fg);
      background: var(--accent);
    }
  }

  @media (forced-colors: active) {
    .push {
      box-shadow: none;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .push:hover {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
    .push:disabled {
      opacity: 1;
      color: GrayText;
      outline: 1px solid GrayText;
    }
    /* The outlines above would otherwise replace the keyboard ring when the pointer is also over the control. */
    .push:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
    select {
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    select:disabled {
      opacity: 1;
      color: GrayText;
      outline-color: GrayText;
    }
    select:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
    select::picker(select) {
      border: 1px solid CanvasText;
    }
    option:hover,
    option:focus-visible {
      forced-color-adjust: none;
      color: HighlightText;
      background: Highlight;
    }
    progress {
      forced-color-adjust: none;
      outline: 1px solid CanvasText;
      background: Canvas;
    }
    progress::-webkit-progress-bar {
      background: Canvas;
    }
    progress::-webkit-progress-value {
      background: Highlight;
    }
    .status {
      color: CanvasText;
    }
  }
</style>
