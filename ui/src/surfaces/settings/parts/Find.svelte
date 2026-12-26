<script lang="ts">
  import { t } from '../../../lib/strings';
  import Glyph from '../../../lib/ui/Glyph.svelte';

  // The field above the tabs that finds a setting. It only holds what was typed and the way a screen reader is told about the list below it
  // (an editable combobox: the field keeps the keyboard while the arrow keys move through the results, which `aria-activedescendant` names).
  // What the keys do, and the results themselves, are the frame's (`Settings.svelte`, `Found.svelte`).
  //
  //   <Find bind:value={query} bind:field {active} listed={found.length > 0} {onkeydown} {onfocus} />
  //
  // `onfocus` is told when the field gets the keyboard, so that the frame can fetch the index of settings then and not at the start of the window.

  let {
    value = $bindable(''),
    field = $bindable(),
    active,
    listed,
    onkeydown,
    onfocus,
  }: {
    value?: string;
    field?: HTMLInputElement;
    /** The id of the result the arrow keys have chosen. */
    active?: string;
    /** Whether a list of results stands below, for `aria-controls`. */
    listed: boolean;
    onkeydown: (e: KeyboardEvent) => void;
    onfocus?: () => void;
  } = $props();
</script>

<div class="find" role="search" aria-label={t('settings.find')}>
  <div class="field">
    <span class="icon"><Glyph name="search" size={14} /></span>
    <input
      bind:this={field}
      bind:value
      {onkeydown}
      {onfocus}
      type="text"
      role="combobox"
      aria-autocomplete="list"
      aria-expanded={listed}
      aria-controls={listed ? 'found' : undefined}
      aria-activedescendant={active}
      aria-label={t('settings.find')}
      placeholder={t('settings.find')}
      maxlength="100"
      spellcheck="false"
      autocomplete="off"
      autocapitalize="off"
    />
    {#if value !== ''}
      <!-- Not a tab stop: Escape empties the field for the keyboard, and the arrow keys and Tab have somewhere better to go. -->
      <button
        class="clear"
        tabindex="-1"
        aria-label={t('settings.find.clear')}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => {
          value = '';
          field?.focus();
        }}
      >
        <svg viewBox="0 0 16 16" width="10" height="10" aria-hidden="true"><path d="m4 4 8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
      </button>
    {/if}
  </div>
</div>

<style>
  .find {
    flex: none;
    padding: 14px 10px 4px;
  }
  /* --control-edge: a 1px ring just outside the field, invisible in the dark scheme (see Switch). */
  .field {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 4px 0 8px;
    border-radius: 7px;
    background: var(--well);
    box-shadow: 0 0 0 1px var(--control-edge);
    color: var(--fg-dim);
  }
  .field:focus-within {
    outline: 2px solid var(--focus, var(--accent));
    outline-offset: 1px;
  }
  .icon {
    flex: none;
    display: grid;
  }
  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    outline: none;
    background: none;
    color: var(--fg);
    font: inherit;
    /* The page does not let text be selected; the text of a field has to be. */
    user-select: text;
    cursor: text;
  }
  input::placeholder {
    color: var(--fg-dim);
    opacity: 1;
  }
  .clear {
    flex: none;
    width: 20px;
    height: 20px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: var(--fg-dim);
  }
  .clear:hover {
    background: var(--hover);
    color: var(--fg);
  }

  /* A window made narrower, or a page zoomed in: the field stands over the tabs, which are now above the page. */
  @media (max-width: 620px) {
    .find {
      padding: 8px 8px 0;
    }
  }

  @media (forced-colors: active) {
    .field {
      box-shadow: none;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    /* The outline above would otherwise replace the keyboard ring. */
    .field:focus-within {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
    .clear:hover {
      outline: 1px solid Highlight;
      outline-offset: -1px;
    }
  }
</style>
