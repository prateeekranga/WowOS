<script lang="ts">
  import { act } from '../../../lib/settings/act';
  import { loadSettings, saveSettings, sayOf, type FileOutcome } from '../../../lib/settings/file';
  import type { PageProps } from '../../../lib/settings/pages';
  import { here } from '../../../lib/settings/places';
  import { t } from '../../../lib/strings';
  import Aside from '../parts/Aside.svelte';
  import Group from '../parts/Group.svelte';
  import InPlace from '../parts/InPlace.svelte';
  import OpenButton from '../parts/OpenButton.svelte';
  import TaskbarNote from '../parts/TaskbarNote.svelte';
  import Toggle from '../parts/Toggle.svelte';

  let { s, info }: PageProps = $props();

  /**
   * What the last of the two file buttons came to, and whether Windows' window for choosing a file is open now (the other button waits, as the core
   * would say `busy`).
   */
  let outcome = $state<FileOutcome | null>(null);
  let choosing = $state(false);
  const said = $derived(sayOf(outcome));

  async function choose(go: () => Promise<FileOutcome>): Promise<void> {
    choosing = true;
    outcome = null;
    outcome = await go();
    choosing = false;
  }
</script>

<Group>
  <Toggle at="general.startAtLogin" />
</Group>
{#if here('general.hideTaskbar', s, info)}
  <Group>
    <Toggle at="general.hideTaskbar" describedby="taskbar-status" />
  </Group>
  <TaskbarNote {s} {info} />
{:else if here('general.inPlace', s, info)}
  <Group>
    <InPlace {info} status="taskbar-status" />
  </Group>
  <TaskbarNote {s} {info} />
{:else if info}
  <Aside>{t('settings.safeMode')}</Aside>
{/if}
<Group>
  <OpenButton at="general.saveSettings" text="settings.file.save.button" disabled={choosing} run={() => void choose(saveSettings)} />
  <OpenButton at="general.loadSettings" text="settings.file.load.button" disabled={choosing} run={() => void choose(loadSettings)} />
</Group>
<!-- Always there, so that what is put into it is announced. -->
<div role="status">
  {#if said.length > 0}<Aside>{said.map((key) => t(key)).join(' ')}</Aside>{/if}
</div>
<Group>
  <OpenButton at="general.windowsSettings" text="settings.open" run={() => act('windows-settings')} />
  <OpenButton at="general.quit" text="logo.quit" byItself run={() => act('quit')} />
</Group>
