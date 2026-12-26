<script lang="ts">
  import type { HTMLAttributes } from 'svelte/elements';
  import type { Hub } from '../../../lib/hub-state.svelte';
  import { t } from '../../../lib/strings';

  // What the hub has to say about a radio that would not be switched, with the way to where something can be done about it. The place for it is
  // always on the page, with nothing in it: a note that appears in a place that was not there is not announced by a screen reader. A look puts the
  // control where the note should stand, and gives the class of the card (`tile note` in Tiles).

  let { hub, class: cls, ...rest }: HTMLAttributes<HTMLDivElement> & { hub: Hub } = $props();
</script>

<div role="status">
  {#if hub.note}
    <div {...rest} class={[cls, 'note']}>
      <p>{hub.note.words}</p>
      <button class="pill" onclick={() => hub.note && hub.act(hub.note.action)}>{t('hub.openSettings')}</button>
    </div>
  {/if}
</div>

<style>
  .note {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 10px;
    padding: 10px 12px;
  }
  .note p {
    flex: 1;
    margin: 0;
    font-size: 12px;
    line-height: 1.35;
  }
</style>
