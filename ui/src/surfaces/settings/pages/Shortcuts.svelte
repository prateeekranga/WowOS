<script lang="ts">
  import { chordOptions } from '../../../lib/settings/chords';
  import type { PageProps } from '../../../lib/settings/pages';
  import { t, type StringKey } from '../../../lib/strings';
  import Aside from '../parts/Aside.svelte';
  import Group from '../parts/Group.svelte';
  import Row from '../parts/Row.svelte';
  import Segments from '../parts/Segments.svelte';
  import Toggle from '../parts/Toggle.svelte';

  let { info }: PageProps = $props();

  /** Keys, and what they do, by where they work. */
  const shortcuts: { where: StringKey; keys: [string, StringKey][] }[] = [
    {
      where: 'settings.altTab',
      keys: [
        ['Alt+Tab', 'keys.switchApp'],
        ['Tab  Shift+Tab  ←  →  ↑  ↓', 'keys.move'],
        ['Home  End', 'keys.ends'],
        ['Enter', 'keys.goApp'],
        ['Esc', 'keys.giveUp'],
      ],
    },
    {
      where: 'settings.explorer',
      keys: [
        ['Space', 'keys.preview'],
        ['↑  ↓', 'keys.nextFile'],
        ['Esc', 'keys.close'],
      ],
    },
    {
      where: 'settings.search',
      keys: [
        ['↑  ↓', 'keys.move'],
        ['Enter', 'keys.open'],
        ['Ctrl+Enter', 'keys.reveal'],
        ['Esc', 'keys.clearThenClose'],
      ],
    },
    {
      where: 'grid.title',
      keys: [
        ['←  →  ↑  ↓', 'keys.move'],
        ['Page Up  Page Down', 'keys.page'],
        ['Enter', 'keys.open'],
        ['Esc', 'keys.clearThenClose'],
      ],
    },
    {
      where: 'overview.title',
      keys: [
        ['←  →  ↑  ↓', 'keys.move'],
        ['Enter', 'keys.go'],
        ['Delete', 'keys.closeWindow'],
        ['Esc', 'keys.close'],
      ],
    },
    {
      where: 'settings.menus',
      keys: [
        ['↑  ↓', 'keys.move'],
        ['Enter', 'keys.choose'],
        ['Esc', 'keys.close'],
      ],
    },
    {
      where: 'settings.here',
      keys: [
        ['Ctrl+F', 'keys.find'],
        ['↑  ↓', 'keys.move'],
        ['Enter', 'keys.open'],
        ['Esc', 'keys.clearThenClose'],
      ],
    },
  ];
</script>

{#if info?.safe}<Aside>{t('settings.shortcut.safe')}</Aside>{/if}
{#each shortcuts as group (group.where)}
  <h2>{t(group.where)}</h2>
  <Group>
    {#if group.where === 'settings.altTab'}
      <Toggle at="overview.appSwitcher" />
    {:else if group.where === 'settings.explorer'}
      <Toggle at="general.quickPreview" />
    {:else if group.where === 'overview.title'}
      <Segments at="overview.shortcut" options={chordOptions('overview.shortcut')} describedby="overview-status" />
      <Segments at="overview.appShortcut" options={chordOptions('overview.appShortcut')} describedby="overview-status" />
    {/if}
    {#each group.keys as [keys, what] (keys)}
      <Row title={what}><span class="keys">{keys}</span></Row>
    {/each}
  </Group>
  {#if group.where === 'overview.title'}
    <!-- Always there, so that what is put into it is announced. -->
    <div id="overview-status" role="status">
      {#if !info?.safe}
        {#if info?.overviewShortcut === 'taken'}<Aside warning>{t('settings.shortcut.takenOf', { what: t('settings.overviewShortcut') })}</Aside>{/if}
        {#if info?.appShortcut === 'taken'}<Aside warning>{t('settings.shortcut.takenOf', { what: t('settings.appShortcut') })}</Aside>{/if}
      {/if}
    </div>
  {/if}
{/each}

<style>
  h2 {
    margin: 18px 2px 8px;
    font: 600 12px/1.2 var(--font-text);
    color: var(--fg-dim);
  }
  h2:first-of-type {
    margin-top: 0;
  }
  .keys {
    font: 12px/1 var(--font-text);
    letter-spacing: 0.02em;
    color: var(--fg-dim);
    white-space: pre;
  }

  @media (max-width: 620px) {
    .keys {
      white-space: pre-wrap;
    }
  }
</style>
