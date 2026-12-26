<script lang="ts">
  import { dateFormatOf, widest, zeroOf } from '../../lib/bar/clock';
  import { hourCycleOf, textDirection } from '../../lib/locale';
  import type { ClockForm } from '../../lib/types';

  /**
   * `locale` is the tag Windows' regional format gives (`localeFor(appearance.region)`), or undefined for
   * the browser's own. It is already one that `Intl` accepts. `form` says how much of the day the date tells (`bar.clockForm`). `stacked` puts the date
   * under the time on two lines: the bar has decided that it is high enough (`stacks` of `lib/bar/clock.ts`), so nothing is asked of its height here.
   */
  let {
    seconds,
    date,
    hour24,
    locale,
    form = 'short',
    stacked = false,
  }: { seconds: boolean; date: boolean; hour24: boolean; locale?: string; form?: ClockForm; stacked?: boolean } = $props();

  let now = $state(new Date());

  // Wake exactly when the displayed text changes: on the next second or the next minute.
  $effect(() => {
    const step = seconds ? 1000 : 60_000;
    let timer: ReturnType<typeof setTimeout>;
    const tick = () => {
      now = new Date();
      timer = setTimeout(tick, step - (Date.now() % step) + 15);
    };
    tick();
    return () => clearTimeout(timer);
  });

  // Built when a setting changes, not on every tick. `hourCycle` and not `hour12`: whether `hour12: false`
  // writes midnight as 24:05 or 00:05 depends on the engine, `h23` always writes 00:05.
  const dateFormat = $derived(dateFormatOf(form, locale));
  const timeFormat = $derived(
    new Intl.DateTimeFormat(locale, {
      hour: 'numeric',
      minute: '2-digit',
      second: seconds ? '2-digit' : undefined,
      hourCycle: hourCycleOf(hour24),
    }),
  );
  const dateText = $derived(dateFormat.format(now));
  const timeText = $derived(timeFormat.format(now));
  // With the seconds on, the time keeps the width of the widest digits. Digits of a font are not all as wide, also with tabular figures (in Segoe UI
  // Variable at this weight a 7 is a quarter of a pixel narrower), and a clock that is a little narrower moves everything that stands to the left of it:
  // that is a repaint of the whole right side of the bar twice in ten seconds, and the clock must paint nothing but its own digits. The ruler is the
  // same text with every digit written as a zero, which no digit is wider than, laid in the same cell and not drawn; it changes when the number of
  // digits does, and not at the ticks. With the seconds off the time is as it always was: its width moves things once in a while, and nothing ticks.
  const zero = $derived(zeroOf(locale));
  const ruler = $derived(seconds ? widest(timeText, zero) : null);
</script>

{#snippet clock()}{#if ruler !== null}<span class="time"><span>{timeText}</span><span class="ruler" aria-hidden="true">{ruler}</span></span>{:else}<span>{timeText}</span>{/if}{/snippet}

<!-- The date and time are written in the regional format's language, so they say which it is (the rest of the bar is English)
     and which way they run. The space between the two is a real one, so a screen reader hears "Mon, Dec 24 10:32". It is
     the last character of the date's own text and not a text node of its own: measured in Chrome's accessibility tree, a
     whitespace-only node beside the comment that marks the end of the `{#if}` block is left out of the button's name.
     On two lines the time is the first, and the date is a line of its own, which needs no space after it. -->
<span class={['clock', 'tabular', { stacked: stacked && date }]} lang={locale} dir={textDirection(locale)}>
  {#if stacked && date}{@render clock()}<span class="day">{dateText}</span>{:else}{#if date}<span>{dateText + ' '}</span>{/if}{@render clock()}{/if}
</span>

<style>
  .clock {
    white-space: nowrap;
  }
  /* A space is about 3.5px wide; the gap has always been 9px. */
  .clock > span + span {
    margin-inline-start: 5.5px;
  }
  /* Two lines: the time and the date, each 11 pixels high and 12 apart, and both ending where the bar's right end is. */
  .clock.stacked {
    display: inline-flex;
    flex-direction: column;
    align-items: flex-end;
    font-size: 11px;
    line-height: 12px;
  }
  .clock.stacked > span + span {
    margin-inline-start: 0;
  }
  .time {
    display: inline-grid;
    justify-items: end;
  }
  .time > span {
    grid-area: 1 / 1;
  }
  .ruler {
    visibility: hidden;
  }
</style>
