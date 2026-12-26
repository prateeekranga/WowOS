<script lang="ts">
  import { gregorian, monthGrid, shiftMonth, weekStartOf, weekdayNames, weeksOf } from '../../lib/calendar';
  import { piece } from '../../lib/glass/piece';
  import { firstDayFor, localeFor, textDirection } from '../../lib/locale';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  import Glyph from '../../lib/ui/Glyph.svelte';

  // The date in full and a calendar to look ahead in. Two places have it: the panel of its own (`Today.svelte`) and, for a person who has the day as
  // a tab in the Control Hub, the page of that tab (`Hub.svelte`). In the panel it looks as it always did; what the hub changes of it is at the end
  // of the style.
  //
  // Its elements have class names of their own: the rules of the hub and of its looks are global, and a day of class `out` would get the arrow that a
  // quick switch has there (a test reads both and fails when one is shared).

  /** `liquid`: the calendar is a piece of glass on a sheet of liquid glass, as the tiles of the hub are. The panel of its own does not ask for it. */
  let { liquid = false }: { liquid?: boolean } = $props();

  // Dates follow the regional format Windows is set to, and the week starts on the day it says. The page's own
  // language is the display language, which is not the same thing. The calendar is drawn afresh each time it opens,
  // so these are read once.
  const region = shell.s?.appearance.region;
  const locale = localeFor(region);
  const weekStart = firstDayFor(region) ?? weekStartOf(locale);
  const direction = textDirection(locale);
  /** One letter each, for the picture: "S" is Sunday and Saturday. */
  const names = weekdayNames(locale, weekStart);
  /** What a screen reader says for each head. */
  const spokenNames = weekdayNames(locale, weekStart, 'long');
  // The grid is always the Gregorian calendar in Latin digits, so every date written with it is too: in a region that
  // counts another calendar or writes other digits (Persian, Arabic) the header would otherwise say another day.
  const spokenDate = gregorian(locale, { dateStyle: 'full' });

  // The calendar is drawn afresh each time it opens, so "now" is taken once.
  const now = new Date();
  let shown = $state({ year: now.getFullYear(), month: now.getMonth() });

  const weekday = new Intl.DateTimeFormat(locale, { weekday: 'long' }).format(now);
  const fullDate = gregorian(locale, { day: 'numeric', month: 'long' }).format(now);
  const monthTitle = $derived(gregorian(locale, { month: 'long', year: 'numeric' }).format(new Date(shown.year, shown.month, 1)));
  const weeks = $derived(weeksOf(monthGrid(shown.year, shown.month, weekStart)));
  const onThisMonth = $derived(shown.year === now.getFullYear() && shown.month === now.getMonth());

  type Day = { year: number; month: number; day: number };
  const isToday = (c: Day) => c.year === now.getFullYear() && c.month === now.getMonth() && c.day === now.getDate();
  /** "Saturday, 28 November 2026": a bare "28" does not say which month's. */
  const spoken = (c: Day) => spokenDate.format(new Date(c.year, c.month, c.day));

  function turn(by: number) {
    shown = shiftMonth(shown.year, shown.month, by);
  }

  let previous = $state<HTMLButtonElement>();
  /** Back to this month. The button that does it is gone then, so the keyboard goes to the one beside it first: from a button that is taken away it would go nowhere. */
  function thisMonth() {
    previous?.focus();
    shown = { year: now.getFullYear(), month: now.getMonth() };
  }

  function wheel(e: WheelEvent) {
    e.preventDefault();
    if (Math.abs(e.deltaY) > 8) turn(e.deltaY > 0 ? 1 : -1);
  }
</script>

<div class="dates">
  <!-- Not a <header>: inside the dialog it would be exposed as a second landmark (a banner) within the dialog. -->
  <div class="intro" lang={locale}>
    <div class="weekday">{weekday}</div>
    <div class="date">{fullDate}</div>
  </div>

  <section class="calendar" onwheel={wheel} {@attach liquid ? piece() : undefined}>
    <div class="bar">
      <span class="month" lang={locale} aria-live="polite">{monthTitle}</span>
      {#if !onThisMonth}
        <button class="home" onclick={thisMonth}>{t('today.today')}</button>
      {/if}
      <button class="turn" aria-label={t('today.previousMonth')} bind:this={previous} onclick={() => turn(-1)}><Glyph name="back" size={14} /></button>
      <button class="turn" aria-label={t('today.nextMonth')} onclick={() => turn(1)}><Glyph name="chevron" size={14} /></button>
    </div>

    <div class="grid" role="table" aria-label={monthTitle} lang={locale} dir={direction}>
      <div class="week" role="row">
        {#each names as name, i (i)}
          <span class="initial" role="columnheader" aria-label={spokenNames[i]}>{name}</span>
        {/each}
      </div>
      {#each weeks as week, w (w)}
        <div class="week" role="row">
          {#each week as cell (`${cell.year}-${cell.month}-${cell.day}`)}
            <span
              class={['day', 'tabular', { beside: !cell.inMonth, current: isToday(cell) }]}
              role="cell"
              aria-label={spoken(cell)}
              aria-current={isToday(cell) ? 'date' : undefined}>{cell.day}</span
            >
          {/each}
        </div>
      {/each}
    </div>
  </section>
</div>

<style>
  .intro {
    padding: 0 6px 14px;
  }
  .weekday {
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--danger-text);
  }
  .date {
    font: 600 27px/1.15 var(--font-display);
    letter-spacing: -0.01em;
  }

  .calendar {
    padding: 10px 8px 8px;
    border-radius: 15px;
    background: var(--tile);
  }
  /* A piece of glass has its edge and its light from `liquid.css`. */
  .calendar:not([data-piece]) {
    box-shadow: inset 0 0 0 0.5px var(--separator);
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 0 2px 8px 6px;
  }
  .month {
    flex: 1;
    font-size: 13px;
    font-weight: 600;
  }
  .turn {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    color: var(--fg-dim);
  }
  .turn:hover,
  .home:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .home {
    padding: 3px 9px;
    border-radius: 11px;
    font-size: 11.5px;
    font-weight: 600;
    color: var(--fg-dim);
  }

  .grid {
    display: grid;
    row-gap: 2px;
  }
  /* A row of seven. Each row is a grid of its own, so that the table has the rows assistive technology needs. */
  .week {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    justify-items: center;
  }
  .initial {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--fg-dim);
    padding-bottom: 4px;
  }
  .day {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    font-size: 12.5px;
  }
  .day.beside {
    color: var(--fg-dim);
  }
  .day.current {
    background: var(--danger);
    color: #fff;
    font-weight: 700;
  }

  /* In the Control Hub (`data-look` is on its frame, and the panel of its own has none). The page there has the padding of the look round it, so the date
     needs little of its own; the calendar has the corner that the tiles of the look have. */
  :global([data-look]) .intro {
    padding: 4px 6px 12px;
  }
  :global([data-look='rings']) .intro {
    padding-top: 0;
  }
  :global([data-look='rings']) .calendar {
    border-radius: 14px;
  }
  :global([data-look='board']) .calendar {
    border-radius: 8px;
  }
  /* List has no tiles: the calendar stands on the panel, with a hairline above it as between two groups of rows. */
  :global([data-look='list']) .intro {
    padding: 6px 6px 10px;
  }
  :global([data-look='list']) .calendar {
    padding: 8px 0 0;
    border-top: 0.5px solid var(--separator);
    border-radius: 0;
    background: none;
    box-shadow: none;
  }
  /* From 420 px the date stands beside the calendar (Board is 456 wide), as the outputs and the apps do on the page about sound. The page of the hub is
     the container; the calendar is as wide as in the panel of its own. A long month goes on in a second line, and one that is longer still is broken. */
  @container (min-width: 420px) {
    .dates {
      display: grid;
      grid-template-columns: minmax(0, 1fr) 264px;
      gap: 12px;
      align-items: start;
    }
    :global([data-look]) .intro {
      padding: 10px 0 0 6px;
      overflow-wrap: anywhere;
    }
  }

  /* Windows contrast themes: the edge of the calendar was a shadow, today's disc and the hover pills were tints. */
  @media (forced-colors: active) {
    .calendar {
      outline: var(--ring);
      outline-offset: -1px;
    }
    :global([data-look='list']) .calendar {
      outline: none;
    }
    .day.current {
      forced-color-adjust: none;
      background: Highlight;
      color: HighlightText;
    }
    /* Not for today: the grid always has 42 cells, so today can be one of the days of the next or the last month, and
       then it is the Highlight disc, whose text must be HighlightText. */
    .day.beside:not(.current) {
      forced-color-adjust: none;
      color: GrayText;
    }
    .turn:hover,
    .home:hover {
      forced-color-adjust: none;
      background: Highlight;
      color: HighlightText;
    }
  }
</style>
