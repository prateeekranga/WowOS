<script lang="ts">
  import type { Snippet } from 'svelte';

  // A few words between the cards: what a choice means, or why a row is not there. `warning` says something is wrong or was left alone.
  //
  //   <Aside warning>{t('settings.shortcut.taken')}</Aside>

  let { warning = false, children }: { warning?: boolean; children: Snippet } = $props();
</script>

<p class={['aside', { warning }]}>{@render children()}</p>

<style>
  .aside {
    margin: 0 4px 14px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--fg-dim);
  }
  .aside.warning {
    color: var(--fg);
    padding: 9px 12px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--warn, #e0a030) 22%, transparent);
  }

  @media (forced-colors: active) {
    .aside.warning {
      box-shadow: none;
      outline: 2px solid CanvasText;
      outline-offset: -2px;
    }
  }
</style>
