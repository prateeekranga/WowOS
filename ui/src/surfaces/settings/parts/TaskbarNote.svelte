<script lang="ts">
  import { session } from '../../../lib/settings/change.svelte';
  import { lookOf } from '../../../lib/settings/in-place';
  import type { PageProps } from '../../../lib/settings/pages';
  import { t, type StringKey } from '../../../lib/strings';
  import type { AppInfo } from '../../../lib/types';
  import Aside from './Aside.svelte';

  // The line under the row that hides the Windows taskbar, wherever that row stands. It is always on the page, so that what is put into it is
  // announced: the question while the trial runs (it is drawn in the row, where it is only to be seen), and in words why the taskbar was left
  // alone. The row's switch names it by its id: `<InPlace {info} status="taskbar-status" />`.

  let { s, info }: PageProps = $props();

  /** Why the taskbar was left alone, in words. */
  const reasons: Partial<Record<AppInfo['taskbar'], StringKey>> = {
    'not-at-bottom': 'settings.taskbar.notAtBottom',
    'no-taskbar': 'settings.taskbar.noTaskbar',
    'no-record': 'settings.taskbar.noSafetyNet',
    'no-guard': 'settings.taskbar.noSafetyNet',
    'auto-hide': 'settings.taskbar.refused',
    ghost: 'settings.taskbar.refused',
    unwatched: 'settings.taskbar.unwatched',
  };

  /**
   * The reason the taskbar was left alone, while the person has asked for it to be hidden: in a plain start, by the setting; beside the taskbar the
   * core keeps the reason of a refused trial until the next try, whatever the switch says. The taskbar not being asked for says nothing. While a
   * try is under way the old reason is gone, so that the same one is new when it comes again, and is announced again.
   */
  const why = $derived(info && !session.starting && (info.mode === 'beside' || s.settings.general.hideTaskbar) ? reasons[info.taskbar] : undefined);

  /** The question of the trial is up. */
  const asking = $derived(lookOf(s.settings.general.inPlace, info?.trialLeft, false) === 'asking');
</script>

<div id="taskbar-status" role="status">
  {#if asking}
    <span class="sr-only">{t('settings.inPlace.question')}</span>
  {:else if info?.taskbar === 'for-now'}
    <Aside>{t('settings.taskbar.forNow')}</Aside>
  {:else if why}
    <Aside warning>{t(why)}</Aside>
  {/if}
</div>
