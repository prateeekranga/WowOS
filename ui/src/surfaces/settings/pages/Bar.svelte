<script lang="ts">
  import { dateTextOf } from '../../../lib/bar/clock';
  import { LOGO_GLYPH } from '../../../lib/bar/logo';
  import { hour24Of, localeFor } from '../../../lib/locale';
  import type { PageProps } from '../../../lib/settings/pages';
  import { here } from '../../../lib/settings/places';
  import type { StringKey } from '../../../lib/strings';
  import type { BarItem, BarLogo, ClockForm } from '../../../lib/types';
  import Glyph, { type GlyphName } from '../../../lib/ui/Glyph.svelte';
  import BarPicture from '../art/BarPicture.svelte';
  import Arrange from '../parts/Arrange.svelte';
  import Cards from '../parts/Cards.svelte';
  import Group from '../parts/Group.svelte';
  import Segments from '../parts/Segments.svelte';
  import Slide from '../parts/Slide.svelte';
  import Toggle from '../parts/Toggle.svelte';
  import { choicesOf } from '../parts/at';

  // The menu bar: its shape (two cards, each the bar in that look with what is set below), how high it is, the symbols at its right end and their order,
  // the clock, the logo and what a click on it opens, and the glass. The form of the date is shown as today's date in the person's region, and each mark as
  // itself.

  let { s, info }: PageProps = $props();

  /** The symbol before the name of each of the bar's symbols in the list; the language has a keyboard, since the bar itself writes it as a tag. */
  const ITEM_GLYPHS: Readonly<Record<BarItem, GlyphName>> = {
    awake: 'cup',
    playing: 'note',
    language: 'keyboard',
    battery: 'battery',
    network: 'wifi',
    volume: 'sound',
    search: 'search',
    hub: 'hub',
  };
  /** What a symbol is there for, said below its name: some are drawn only when there is something to tell. The others need no more than their name. */
  const ITEM_SAYS: Readonly<Partial<Record<BarItem, StringKey>>> = {
    awake: 'settings.barItems.awake.says',
    playing: 'settings.barItems.playing.says',
    language: 'settings.barItems.language.says',
    battery: 'settings.barItems.battery.says',
  };
  const itemSays = (word: string): StringKey | null => ITEM_SAYS[word as BarItem] ?? null;

  /** The forms of the date as today's date: the person sees what the clock will say, in the order and the language of their region. */
  const locale = $derived(localeFor(s.appearance.region));
  const today = new Date();
  const forms = $derived(choicesOf('bar.clockForm').map((form) => ({ value: form.value, text: dateTextOf(form.value as ClockForm, locale, today) })));
</script>

{#snippet looks(word: string)}
  <BarPicture {s} look={word === 'rounded' ? 'rounded' : 'full'} />
{/snippet}

{#snippet marks(word: string)}
  <span class="mark"><span class="size"><Glyph name={LOGO_GLYPH[word as BarLogo]} size={32} /></span></span>
{/snippet}

<Group>
  <Cards at="bar.look" across={2} shape="200 / 36" picture={looks} />
  <!-- The bar and the dock move on the desktop with every report, so they are reported when the thumb is let go. -->
  <Slide at="bar.height" live={false} readout={(v) => String(v)} />
  <Toggle at="bar.standardMenus" />
</Group>
{#if here('bar.displays', s, info)}
  <Group>
    <Segments at="bar.displays" />
  </Group>
{/if}
<Group>
  <Arrange at="bar.items" glyphs={ITEM_GLYPHS} details={itemSays} />
</Group>
<Group>
  <Toggle at="bar.batteryPercent" />
  <!-- The symbols move only inside the bar, so the spacing follows the thumb as it moves. -->
  <Slide at="bar.spacing" readout={(v) => String(v)} />
</Group>
<Group>
  <Toggle at="bar.clockDate" />
  <Segments at="bar.clockForm" options={forms} wide />
  <Toggle at="bar.clockStacked" />
  <Toggle at="bar.clockSeconds" />
  <!-- It shows what the clock does now: the person's own choice, or what Windows does until they make one. Switching it writes a choice. -->
  <Toggle at="bar.clock24h" checked={hour24Of(s.settings.bar.clock24h, s.appearance.region)} />
</Group>
<Group>
  <Cards at="bar.logo" across={3} shape="5 / 2" picture={marks} />
  <Segments at="bar.logoOpens" wide />
</Group>
<Group>
  <Segments at="bar.glass" wide />
</Group>

<style>
  /* A mark in the middle of its card, at twice the size of the bar's: the card's own rule makes every drawing in it as large as the card, so the mark has a
     box of its own to fill. */
  .mark {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--fg);
  }
  .size {
    width: 32px;
    height: 32px;
  }
</style>
