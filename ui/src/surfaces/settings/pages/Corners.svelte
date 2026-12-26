<script lang="ts">
  import { set } from '../../../lib/settings/change.svelte';
  import type { PageProps } from '../../../lib/settings/pages';
  import { t } from '../../../lib/strings';
  import CornerMap from '../art/CornerMap.svelte';
  import Aside from '../parts/Aside.svelte';
  import Group from '../parts/Group.svelte';

  let { s }: PageProps = $props();
</script>

<Group>
  <CornerMap corners={s.settings.corners} dock={s.settings.dock.position} onpick={(corner, action) => void set(`corners.${corner}`, action)} />
</Group>
<Aside>{t('settings.corners.note')}</Aside>
{#if s.displays.length > 1}<Aside>{t('settings.corners.several')}</Aside>{/if}
