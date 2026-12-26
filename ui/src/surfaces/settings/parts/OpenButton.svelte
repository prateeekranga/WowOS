<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t, type StringKey } from '../../../lib/strings';
  import { doId, rowId } from './at';
  import Row from './Row.svelte';

  // A row with a button that opens or changes something. The button is named by its row as well as by its own words ("Open… Windows
  // Settings", and not just "Open…"), unless its own words say it all (`byItself`: "Quit WowOS").
  //
  //   <OpenButton at="general.windowsSettings" text="settings.open" run={() => act('windows-settings')} />
  //
  // `before` is drawn in front of the button, in the row's control: the sample of a colour that the button changes.

  let {
    at,
    text,
    run,
    disabled = false,
    byItself = false,
    before,
  }: {
    at: string;
    text: StringKey;
    run: () => void;
    disabled?: boolean;
    byItself?: boolean;
    before?: Snippet;
  } = $props();
</script>

<Row {at}>
  {#if before}{@render before()}{/if}
  <button class="push" id={doId(at)} aria-labelledby={byItself ? undefined : `${doId(at)} ${rowId(at)}`} {disabled} onclick={run}>{t(text)}</button>
</Row>

<style>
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
