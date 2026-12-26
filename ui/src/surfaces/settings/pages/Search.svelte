<script lang="ts">
  import { chordOptions } from '../../../lib/settings/chords';
  import { CLOSE_RATIO } from '../../../lib/search/picture';
  import { forgetUsed, openPage } from '../../../lib/settings/act';
  import type { PageProps } from '../../../lib/settings/pages';
  import { here } from '../../../lib/settings/places';
  import { t } from '../../../lib/strings';
  import SearchPicture from '../art/SearchPicture.svelte';
  import Aside from '../parts/Aside.svelte';
  import Cards from '../parts/Cards.svelte';
  import Group from '../parts/Group.svelte';
  import OpenButton from '../parts/OpenButton.svelte';
  import Segments from '../parts/Segments.svelte';
  import Select from '../parts/Select.svelte';
  import Slide from '../parts/Slide.svelte';
  import TextField from '../parts/TextField.svelte';
  import Toggle from '../parts/Toggle.svelte';

  // Search: how it opens, how it looks and what it finds. On top is the box in small on the main display, with what is set below and a line that says how
  // many results show at once (`art/SearchPicture.svelte`). The look is two cards, each the box in one look, close up. Every row of what is found is a
  // switch; the last rows are what Search learns and the folders that Windows keeps for the files.

  let { s, info }: PageProps = $props();

  /** The cards are as wide for their height as a close-up of the box is, so that the picture fills one. */
  const shape = `${CLOSE_RATIO} / 1`;
</script>

{#snippet drawing(word: string)}
  {#if word === 'list' || word === 'preview'}<SearchPicture {s} look={word} />{/if}
{/snippet}

<!-- What is chosen in the rows below, drawn small. -->
<div class="sample">
  <SearchPicture {s} />
</div>
<Group>
  <Cards at="search.look" across={2} {shape} picture={drawing} />
</Group>
<Group>
  <Segments at="search.size" />
  <Segments at="search.place" />
  <Slide at="search.rows" readout={(v) => String(v)} />
</Group>
<Group>
  <Segments at="search.shortcut" options={chordOptions('search.shortcut')} describedby="shortcut-status" />
  {#if here('search.winKey', s, info)}
    <Toggle at="search.winKey" />
  {/if}
</Group>
{#if info?.safe}
  <Aside>{t('settings.shortcut.safe')}</Aside>
{/if}
<!-- Always there, so that what is put into it is announced. -->
<div id="shortcut-status" role="status">
  {#if !info?.safe && info?.shortcut === 'taken'}<Aside warning>{t('settings.shortcut.taken')}</Aside>{/if}
</div>
{#if info && info.mode !== 'safe' && s.settings.search.winKey && info.taskbar !== 'hidden'}
  <!-- Left alone for a reason, the switch under General is on already: there the reason stands. -->
  <Aside>{t(info.taskbar === 'shown' || info.taskbar === 'for-now' ? 'settings.winKey.needsTaskbar' : 'settings.winKey.leftAlone')}</Aside>
{/if}
<Group>
  <Toggle at="search.windows" />
  <Toggle at="search.pages" />
  <Toggle at="search.actions" />
  <Toggle at="search.answers" />
  <!-- A core that does not send the setting yet has it on, which is its default. -->
  <Toggle at="search.files" checked={s.settings.search.files !== false} />
  <OpenButton at="search.folders" text="settings.searchFolders.button" run={() => openPage('ms-settings:search')} />
  <Toggle at="search.web" />
</Group>
<Group>
  <Select at="search.webEngine" />
  {#if here('search.webAddress', s, info)}
    <TextField at="search.webAddress" example="settings.webAddress.example" />
  {/if}
</Group>
<Group>
  <Toggle at="search.learn" />
  <OpenButton at="search.forget" text="settings.searchForget.button" run={forgetUsed} />
  <Segments at="search.start" />
</Group>
<Aside>{t('settings.search.finds')}</Aside>

<style>
  /* The small box stands in the page like any other card. A box that stayed in view while the page scrolls would hide the control that the keyboard is on. */
  .sample {
    margin: -2px 0 12px;
  }
</style>
