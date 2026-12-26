<script lang="ts">
  import { t } from '../../lib/strings';
  import Calendar from './Calendar.svelte';

  // Today: the date in full and a calendar to look ahead in, as a panel of its own, which the clock and the date tile of the dock open. A person can have
  // the day as a tab in the Control Hub instead (`Hub.svelte`): the clock then opens that, and the date tile still opens this.

  /** `clear`: how high it can be without covering what opened it, CSS pixels. What does not fit there scrolls, as in the Control Hub. */
  let { clear }: { clear?: number | null } = $props();
</script>

<div class="today" role="dialog" aria-label={t('status.today')} tabindex="-1" style:max-height={clear ? `${clear}px` : undefined}>
  <Calendar />
</div>

<style>
  .today {
    width: 292px;
    padding: 16px 14px 14px;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--fg-faint) transparent;
  }
  /* The panel puts the page's focus here so a screen reader names it; the buttons carry the visible ring. */
  .today:focus-visible {
    outline: none;
  }
</style>
