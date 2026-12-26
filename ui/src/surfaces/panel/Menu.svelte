<script lang="ts">
  import { onMount } from 'svelte';
  import { menuRoom } from '../../lib/panel';
  import { keepSecondClick } from '../../lib/second-click';
  import type { MenuAction, MenuModel } from '../../lib/types';
  import Glyph from '../../lib/ui/Glyph.svelte';

  /**
   * `displayRoom` is the height of the display's part for windows, CSS pixels, when the core says it. `liquid`: the glass is liquid, and the chosen row
   * says so (`data-chosen`, which `liquid.css` gives its light).
   */
  let {
    menu,
    displayRoom,
    onpick,
    liquid = false,
  }: { menu: MenuModel; displayRoom?: number | null; onpick: (id: string | null) => void; liquid?: boolean } = $props();

  /** Index of the highlighted row, or -1. */
  let active = $state(-1);
  /** Index of the row that was chosen; it blinks once before the menu closes. */
  let chosen = $state(-1);
  let blinkOff = $state(false);

  const hasChecks = $derived(menu.entries.some((e) => 'id' in e && e.checked !== undefined));

  /** A row with a check mark is a check box, or one of a set (a window list); the others are plain items. */
  const roleOf = (e: MenuAction) => (e.checked === undefined ? 'menuitem' : e.radio ? 'menuitemradio' : 'menuitemcheckbox');

  /**
   * A heading with no rows under it (it is followed by a separator, another heading or nothing) is a notice about the
   * whole menu, such as why every command of an app that runs as administrator is off. It is read out with the menu's
   * name: arrow keys go to rows, and the rows it explains cannot be reached when they are off. A heading over rows
   * only names the run that follows, which anyone going through the rows hears one by one.
   */
  const notices = $derived(
    menu.entries.flatMap((e, i) => {
      const next = menu.entries[i + 1];
      return e.type === 'heading' && (next === undefined || next.type === 'separator' || next.type === 'heading') ? [`mh-${i}`] : [];
    }),
  );

  /**
   * A menu longer than its display scrolls. The window's own height says nothing yet: it is sized after this is drawn, and
   * `screen` is still about the display it was on before, so the core says how much room there is.
   */
  const room = $derived(menuRoom(displayRoom ?? (screen.availHeight || screen.height)));

  // The blink before a pick closes the menu runs on timers. A menu that is replaced meanwhile must not report
  // afterwards: its pick would be sent to whatever panel is open by then.
  let blinkTimer: ReturnType<typeof setTimeout> | undefined;
  let doneTimer: ReturnType<typeof setTimeout> | undefined;
  onMount(() => () => {
    clearTimeout(blinkTimer);
    clearTimeout(doneTimer);
  });

  const action = (i: number): MenuAction | undefined => {
    const e = menu.entries[i];
    return e && 'id' in e && !e.disabled ? e : undefined;
  };

  function pick(i: number) {
    const entry = action(i);
    if (!entry || chosen >= 0) return;
    chosen = i;
    active = i;
    blinkOff = true;
    blinkTimer = setTimeout(() => {
      blinkOff = false;
      doneTimer = setTimeout(() => onpick(entry.id), 70);
    }, 60);
  }

  /** Keeps the highlighted row on show when the menu scrolls. */
  function reveal(i: number) {
    document.getElementById(`mi-${i}`)?.scrollIntoView({ block: 'nearest' });
  }

  /** Moves the highlight to the next row that can be chosen, in either direction. */
  function step(from: number, by: 1 | -1) {
    const n = menu.entries.length;
    for (let k = 1; k <= n; k++) {
      const i = (((from + by * k) % n) + n) % n;
      if (action(i)) {
        active = i;
        reveal(i);
        return;
      }
    }
  }

  function onKey(e: KeyboardEvent) {
    if (chosen >= 0) return;
    switch (e.key) {
      case 'ArrowDown':
        step(active, 1);
        break;
      case 'ArrowUp':
        step(active < 0 ? 0 : active, -1);
        break;
      case 'Home':
        step(-1, 1);
        break;
      case 'End':
        step(0, -1);
        break;
      case 'Enter':
      case ' ':
        if (active >= 0) pick(active);
        break;
      case 'Escape':
        onpick(null);
        break;
      case 'Tab':
        // The panel is a window of its own, so there is nowhere to tab to: a menu closes, and the keyboard goes back.
        onpick(null);
        break;
      default: {
        // Typing a letter jumps to the next row that starts with it.
        if (e.key.length !== 1 || e.ctrlKey || e.altKey || e.metaKey) return;
        const letter = e.key.toLocaleLowerCase();
        const n = menu.entries.length;
        for (let k = 1; k <= n; k++) {
          const i = (active + k + n) % n;
          if (action(i)?.label.toLocaleLowerCase().startsWith(letter)) {
            active = i;
            reveal(i);
            break;
          }
        }
      }
    }
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={onKey} />

<div
  class="menu"
  role="menu"
  tabindex="-1"
  aria-label={menu.label}
  aria-describedby={notices.length > 0 ? notices.join(' ') : undefined}
  aria-activedescendant={active >= 0 ? `mi-${active}` : undefined}
  style:min-width="{menu.minWidth ?? 180}px"
  style:max-height={room === undefined ? undefined : `${room}px`}
  onpointerleave={() => {
    if (chosen < 0) active = -1;
  }}
>
  {#each menu.entries as entry, i (i)}
    {#if entry.type === 'separator'}
      <div class="separator" role="separator"></div>
    {:else if entry.type === 'heading'}
      <div class="heading" id="mh-{i}">{entry.label}</div>
    {:else}
      <div
        id="mi-{i}"
        class={['row', { active: i === active && !(i === chosen && blinkOff), disabled: entry.disabled, danger: entry.danger }]}
        data-chosen={liquid && i === active && !(i === chosen && blinkOff) ? '' : undefined}
        role={roleOf(entry)}
        tabindex="-1"
        aria-checked={entry.checked}
        aria-disabled={entry.disabled ? 'true' : undefined}
        aria-describedby={entry.hint ? `mk-${i}` : undefined}
        onpointermove={() => {
          if (!entry.disabled && chosen < 0) active = i;
        }}
        onpointerup={(e) => {
          if (e.button !== 0 || !action(i)) return;
          keepSecondClick(e);
          pick(i);
        }}
        onclick={(e) => {
          // A click that no pointer made (a screen reader's "activate", voice control) has no pointer events, only this.
          // An ordinary click was already handled on pointer up, and `pick` ignores a second one anyway.
          if (e.detail === 0) pick(i);
        }}
      >
        {#if hasChecks}
          <span class="check">{#if entry.checked}<Glyph name="check" size={12} />{/if}</span>
        {/if}
        <!-- The label can be a window's title or an app's name, which another program wrote: its own direction decides. -->
        <span class="text" dir="auto">{entry.label}</span>
        <!-- The shortcut is the row's description and not part of its name ("Minimize", not "Minimize Win+Down"). -->
        {#if entry.hint}<span class="hint" id="mk-{i}" aria-hidden="true">{entry.hint}</span>{/if}
      </div>
    {/if}
  {/each}
</div>

<style>
  .menu {
    padding: 5px;
    outline: none;
    font-size: 13px;
    max-width: 360px;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--fg-faint) transparent;
  }
  /* The panel puts the page's focus here so a screen reader names it; the highlighted row is the cue people see. */
  .menu:focus-visible {
    outline: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    padding: 0 10px;
    border-radius: var(--radius-row);
    white-space: nowrap;
  }
  .row.active {
    background: var(--accent);
    color: var(--accent-fg);
  }
  .row.disabled {
    color: var(--fg-faint);
  }
  .row.danger:not(.active):not(.disabled) {
    color: var(--danger-text);
  }

  .check {
    flex: none;
    width: 12px;
    margin-left: -3px;
  }
  /* The fine ring of a mark where the glass is liquid, or frosted and clear or thin (`--mark-ring` is empty elsewhere, but a filter that is empty still
     costs a layer, so the symbol only has it where it can show). */
  :global([data-material='liquid']) .check,
  :global([data-glass='clear']) .check,
  :global([data-glass='thin']) .check {
    filter: drop-shadow(0 0 0.5px var(--mark-ring));
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow-x: clip;
    text-overflow: ellipsis;
    /* A title in a language that runs right to left is still set at the left, with the rest of the column: only the order
       of its own letters and where its ellipsis falls follow its direction (dir="auto"). */
    text-align: left;
  }
  .hint {
    flex: none;
    margin-left: 22px;
    color: var(--fg-dim);
    font-size: 12px;
  }
  .row.active .hint {
    color: inherit;
  }
  .row.disabled .hint {
    color: inherit;
  }

  .heading {
    padding: 5px 10px 3px;
    font-size: 11px;
    font-weight: 600;
    color: var(--fg-dim);
    white-space: nowrap;
    min-width: 0;
    overflow-x: clip;
    text-overflow: ellipsis;
  }

  .separator {
    height: 1px;
    margin: 5px 10px;
    background: var(--separator);
  }

  /* Windows contrast themes. --accent and --accent-fg are Highlight and HighlightText there, and --separator and
     --fg-faint are CanvasText and GrayText, so what is left to say is the cues that were a tint or a shadow. */
  @media (forced-colors: active) {
    .row.active {
      forced-color-adjust: none;
      background: Highlight;
      color: HighlightText;
    }
    .row.disabled {
      forced-color-adjust: none;
      color: GrayText;
    }
    .separator {
      height: 0;
      background: none;
      border-top: 1px solid CanvasText;
    }
  }
</style>
