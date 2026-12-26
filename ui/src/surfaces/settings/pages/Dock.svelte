<script lang="ts">
  import { LOOK_NAMES, changesFor, isLook, lookOfDock } from '../../../lib/dock/looks';
  import { MOST_FOLDERS, folderIds } from '../../../lib/dock/reorder';
  import type { Moving } from '../../../lib/dock/sample';
  import { addFolder } from '../../../lib/settings/act';
  import { change } from '../../../lib/settings/change.svelte';
  import { MAGNIFY_WORDS, asked, isMagnification, magnificationOf, magnifyChanges } from '../../../lib/settings/magnify.svelte';
  import { MARK_WORDS, isMark, markChanges, markOf } from '../../../lib/settings/mark';
  import type { PageProps } from '../../../lib/settings/pages';
  import { here } from '../../../lib/settings/places';
  import { t } from '../../../lib/strings';
  import DockSample from '../art/DockSample.svelte';
  import Aside from '../parts/Aside.svelte';
  import Cards from '../parts/Cards.svelte';
  import Group from '../parts/Group.svelte';
  import OpenButton from '../parts/OpenButton.svelte';
  import Segments from '../parts/Segments.svelte';
  import Select from '../parts/Select.svelte';
  import Slide from '../parts/Slide.svelte';
  import Toggle from '../parts/Toggle.svelte';

  // The page goes from what a person changes first to what they change last: the look, where the dock is, how big it is and whether it grows, whether it
  // hides, then the fine tuning of the shelf with the dock in small above it, how open apps are marked, WowOS's own icons, and the clicks.
  // The sample stands in the page like any other card and does not follow the page down: a box that stays in view hides the control the keyboard is on.
  // The four looks are cards that write five settings at once, with no Undo of their own: moving any slider after one makes the choice a look of your own.

  let { s, info }: PageProps = $props();

  /** What the thumbs of the sliders say now, by setting; a slider that is let go says `null` and the sample goes back to what is set. */
  let moving = $state<Moving>({});
  const follow = (key: keyof Moving) => (value: number | null) => {
    const next = { ...moving };
    if (value === null) delete next[key];
    else next[key] = value;
    moving = next;
  };

  const looks = LOOK_NAMES.map((name) => ({ value: name, text: t(`settings.dockLook.${name}`) }));
  const look = $derived(lookOfDock(s.settings.dock));
  const say = (word: string) => (isLook(word) ? t(`settings.dockLook.${word}.say`) : word);
  const pick = (word: string) => {
    if (isLook(word)) void change(changesFor(word));
  };

  const magnifyNames = {
    off: t('settings.magnify.off'),
    subtle: t('settings.magnify.subtle'),
    large: t('settings.magnify.large'),
    custom: t('settings.magnify.custom'),
  };
  const magnify = MAGNIFY_WORDS.map((word) => ({ value: word, text: magnifyNames[word] }));
  const magnification = $derived(magnificationOf(s.settings.dock));
  /** Custom is asked for here and kept by the window, so that the sliders stay while a thumb is pulled to the values of Subtle or Large. */
  const pickMagnify = (word: string) => {
    if (!isMagnification(word)) return;
    asked.custom = word === 'custom';
    const changes = magnifyChanges(word, s.settings.dock);
    if (changes.length > 0) void change(changes);
  };

  const markNames = {
    none: t('settings.dockMark.none'),
    dot: t('settings.dockMark.dot'),
    dash: t('settings.dockMark.dash'),
    windows: t('settings.dockMark.windows'),
  };
  const marks = MARK_WORDS.map((word) => ({ value: word, text: markNames[word] }));
  const pickMark = (word: string) => {
    if (isMark(word)) void change(markChanges(word));
  };

  /** A wait, which the table keeps in thousandths of a second, as seconds. */
  const seconds = (v: number) => t('settings.seconds', { seconds: (v / 1000).toFixed(1) });
</script>

{#snippet drawing(word: string)}
  {#if isLook(word)}<DockSample {s} look={word} />{/if}
{/snippet}

<Group>
  <Cards row="dock.look" choices={looks} on={look} onpick={pick} picture={drawing} {say} across={4} />
</Group>
<Group>
  <!-- In the order of the screen, which is not the order of the table. -->
  <Segments at="dock.position" words={['left', 'bottom', 'right']} />
  {#if here('dock.display', s, info)}
    <Segments at="dock.display" />
  {/if}
</Group>
<Group>
  <!-- The bar and the dock move on the desktop with every report, so they are reported when the thumb is let go. -->
  <Slide at="dock.size" live={false} readout={(v) => String(v)} onmove={follow('size')} />
  <Segments at="dock.magnify" options={magnify} value={magnification} onpick={pickMagnify} />
  {#if here('dock.magnifyScale', s, info)}
    <!-- The largest size changes only the dock's own window, so it follows the thumb as it moves. The slider offers 1.1 times and more. -->
    <Slide at="dock.magnifyScale" min={1.1} readout={(v) => `${v.toFixed(1)}×`} onmove={follow('magnifyScale')} />
  {/if}
  {#if here('dock.magnifyReach', s, info)}
    <Slide at="dock.magnifyReach" readout={(v) => v.toFixed(1)} onmove={follow('magnifyReach')} />
  {/if}
</Group>
<Group>
  <Segments at="dock.autoHide" />
  <Slide at="dock.showDelay" step={50} readout={seconds} />
  <Slide at="dock.hideDelay" step={100} readout={seconds} />
</Group>
{#if s.settings.dock.autoHide === 'covered'}
  <Aside>{t('settings.dockHide.covered.note')}</Aside>
{/if}

<!-- The dock in small, directly above the sliders that it shows while the thumb is on them and before it is written (`art/DockSample.svelte`). -->
<div class="sample">
  <DockSample {s} {moving} />
</div>
<Group>
  <Segments at="dock.shelf" />
  <!-- What the shelf is made of moves the window the dock stands in, which is wider than the shelf, so these wait for the thumb to be let go. -->
  <Slide at="dock.edgeGap" live={false} readout={(v) => String(v)} onmove={follow('edgeGap')} />
  <Slide at="dock.roundness" readout={(v) => `${v}%`} onmove={follow('roundness')} />
  <Slide at="dock.spacing" live={false} readout={(v) => `${v}×`} onmove={follow('spacing')} />
</Group>
<Group>
  <Segments at="dock.mark" options={marks} value={markOf(s.settings.dock)} onpick={pickMark} />
  <Segments at="dock.markColor" />
</Group>

<h2 class="caption">{t('settings.dockItems')}</h2>
<Group>
  <Select at="dock.items.files" />
  <Select at="dock.items.grid" />
  <Select at="dock.items.today" />
  <Select at="dock.items.downloads" />
  <Select at="dock.items.bin" />
</Group>

<Group>
  <Toggle at="dock.minimizeOnClick" />
  <Segments at="dock.severalWindows" wide />
  <Segments at="dock.middleClick" />
  <Toggle at="dock.previews" />
</Group>
<Group>
  <OpenButton at="dock.folders" text="dock.addFolder" run={addFolder} disabled={folderIds(s.dock).length >= MOST_FOLDERS} />
  <Toggle at="dock.newestFiles" />
</Group>
<Group>
  <Segments at="dock.glass" wide />
</Group>
<Aside>{t('settings.dock.pins')}</Aside>

<style>
  .sample {
    margin-bottom: 12px;
  }
  /* The name of the group of WowOS's own icons: small, above its card, and read as a heading by a screen reader. */
  .caption {
    margin: 22px 4px 8px;
    font: 600 12px/1.3 var(--font-text);
    color: var(--fg-dim);
  }
</style>
