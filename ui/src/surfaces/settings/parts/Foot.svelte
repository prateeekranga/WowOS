<script lang="ts">
  import { reset, undo } from '../../../lib/settings/change.svelte';
  import { asked } from '../../../lib/settings/magnify.svelte';
  import type { PageId } from '../../../lib/settings/pages';
  import { asItComes, namesOn, putsWallpaperBack, wasReset } from '../../../lib/settings/reset';
  import { t } from '../../../lib/strings';
  import type { AppInfo, ShellState } from '../../../lib/types';

  // The foot of a page: the button that puts the usual values back in every setting of the page, and the line that offers to take that back.
  // No question comes first, because Undo stands there afterwards. The line is the window's, not the page's: it stays while the core has
  // something to take back (also after the window was closed), on whichever page the person is, and goes when it was taken back.
  //
  //   <Foot page={current} {s} {info} />

  let { page, s, info }: { page: PageId; s: ShellState; info: AppInfo | null } = $props();

  const names = $derived(namesOn(page));
  /** What the Dock page was asked for by hand (Custom) is as much a part of the page as its settings: it is not as it comes while it is asked for. */
  const asksCustom = $derived(asked.custom && names.includes('dock.magnify'));
  const settled = $derived(asItComes(names, s.settings) && !asksCustom);
  const taken = $derived(info?.undo ?? null);
  /** The page of the styles has an Undo of its own beside the cards, where a person who has just chosen one looks for it. */
  const aside = $derived(taken?.what === 'style' && page === 'appearance');
  const putsBack = $derived(putsWallpaperBack(names, s.settings));

  let resetButton = $state<HTMLButtonElement>();
  let undoButton = $state<HTMLButtonElement>();
  /**
   * Where the keyboard goes once the button that has it is gone. Pressing Reset switches it off (everything is as it comes then) and pressing
   * Undo takes its line away, and a focus that is lost goes to the top of the window. The line arrives with the next answer of the core, so
   * this waits for it for a moment.
   */
  let next: 'undo' | 'reset' | null = null;
  let giveUp: ReturnType<typeof setTimeout> | undefined;

  function wait(target: 'undo' | 'reset'): void {
    next = target;
    clearTimeout(giveUp);
    giveUp = setTimeout(() => (next = null), 1500);
  }

  async function go(): Promise<void> {
    wait('undo');
    // Only the Dock page asks for Custom, and only its Reset takes it back.
    if (asksCustom) asked.custom = false;
    if (!(await reset(names))) next = null;
  }

  async function back(): Promise<void> {
    wait('reset');
    if (!(await undo())) next = null;
  }

  $effect(() => {
    // Every button is read on every run, so that the effect hears about each of them when it comes (a read that is skipped is not heard).
    const buttons = { undo: undoButton, reset: settled ? undefined : resetButton };
    const target = next === null ? undefined : buttons[next];
    if (!target) return;
    next = null;
    target.focus();
  });
</script>

<div class={['foot', { shown: names.length > 0 || (taken && !aside) }]}>
  <!-- Always on the page, so that what is put into it is said. -->
  <p class="undo" role="status">
    {#if taken && !aside}
      <span>{t(wasReset(taken.names, taken.what))}</span>
      <button class="push" bind:this={undoButton} onclick={back}>{t('settings.undo')}</button>
    {/if}
  </p>
  {#if names.length > 0}
    <!-- The place of the button in the index (`dock.reset`), so that Find leads to it. -->
    <button class="push reset" data-at="{page}.reset" bind:this={resetButton} disabled={settled} aria-describedby={putsBack ? 'reset-note' : undefined} onclick={go}>
      {t('settings.reset')}
    </button>
  {/if}
  {#if putsBack}<p class="note" id="reset-note">{t('settings.reset.wallpaper')}</p>{/if}
</div>

<style>
  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
  }
  .foot.shown {
    margin-top: 4px;
  }
  .undo {
    flex: 1 1 14em;
    min-width: 0;
    /* The words stand where the lines between the cards do (`Aside`). */
    margin: 0 0 0 4px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .reset {
    margin-left: auto;
    transition: box-shadow 0.5s ease;
  }
  /* A link to the button (Find, for "reset") lights a ring round it, as it lights the ground of a row (`lib/settings/reveal.ts`). */
  .reset:global([data-lit]) {
    box-shadow:
      inset 0 0 0 0.5px var(--separator),
      0 0 0 4px color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .note {
    flex: 1 1 100%;
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--fg-dim);
    text-align: right;
  }

  /* The same button as the rows have (`OpenButton`). */
  .push {
    flex: none;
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
  }
</style>
