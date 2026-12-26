<script lang="ts">
  import { MODULE_GLYPHS, lacks, quickOf } from '../../../lib/hub';
  import { drawingsOf, scaleOf } from '../../../lib/hub-picture';
  import { anchorOf, openPanel } from '../../../lib/panel';
  import { miniOf } from '../../../lib/settings/mini-of';
  import type { PageProps } from '../../../lib/settings/pages';
  import { wordsOf } from '../../../lib/settings/table';
  import { t, type StringKey } from '../../../lib/strings';
  import type { HubLook, HubModule } from '../../../lib/types';
  import HubPicture from '../art/HubPicture.svelte';
  import { doId } from '../parts/at';
  import Arrange from '../parts/Arrange.svelte';
  import Cards from '../parts/Cards.svelte';
  import Group from '../parts/Group.svelte';
  import OpenButton from '../parts/OpenButton.svelte';
  import Segments from '../parts/Segments.svelte';

  // The Control Hub: which of its four looks it has, which parts it shows and in what order, which quick switches it has, and a button that opens the
  // real one. The four cards are the hub in each look, drawn small (`lib/hub-picture.ts`, `art/HubPicture.svelte`) for a made-up laptop that has a
  // battery, a brightness to set, both radios and music, so that every part that is switched on below shows, whatever this computer lacks. All four are
  // drawn at one scale and follow the lists below, the choice of the calendar, the scheme, the accent and the kind of glass at once.

  let { s }: PageProps = $props();

  const hub = $derived(s.settings.hub);
  const chosen = $derived(s.settings.appearance);
  /** The glass as it is chosen on the page Appearance, which the pictures are made of, and the scheme of the text on it. */
  const glass = $derived(miniOf('glass', chosen.glass, chosen, s.appearance.theme));

  const drawings = $derived(drawingsOf(hub.modules, hub.switches, s.appearance.theme === 'dark', hub.today === 'tab'));
  const scale = $derived(scaleOf(Object.values(drawings)));

  // What the lists say besides a name ---------------------------------------------------------------------------------------------------

  /** `Not on this computer` for a part that this computer lacks, which can still be switched on for the day it has it. */
  function partSays(word: string): StringKey | null {
    // The quick switches are never missing from a computer: the part is empty when none of them is chosen, and the hub leaves it out then.
    if (word === 'switches') return hub.switches.length === 0 ? 'settings.hubNoQuick' : null;
    return lacks(word as HubModule, s.status) ? 'settings.hubLacks' : null;
  }

  /** The quick switches as the hub knows them: their symbol, and whether pressing one does anything but open a page of Windows Settings. */
  const switches = quickOf(wordsOf('hub.switches'), { dark: false, awake: false });
  const glyphs = Object.fromEntries(switches.map((one) => [one.id, one.glyph]));
  const switchSays = (word: string): StringKey | null => (switches.find((one) => one.id === word)?.kind === 'page' ? 'hub.opensSettings' : null);

  /** The quick switches are the hub's own part `Quick switches`: while it is off, the list is there and cannot be used, and its note says why. */
  const quickOn = $derived(hub.modules.includes('switches'));

  async function open(): Promise<void> {
    const button = document.getElementById(doId('hub.open'));
    if (!button) return;
    try {
      await openPanel({ kind: 'hub' }, anchorOf(button, 'below', 'start'));
    } catch (error) {
      console.warn('hub: the Control Hub did not open', error);
    }
  }
</script>

{#snippet drawing(word: string)}
  <HubPicture drawing={drawings[word as HubLook]} {scale} {...glass} />
{/snippet}

<Group>
  <Cards at="hub.look" across={2} say={(word) => t(`settings.hubLook.say.${word as HubLook}`)} picture={drawing} />
</Group>

<Group>
  <Arrange at="hub.modules" glyphs={MODULE_GLYPHS} details={partSays} />
</Group>

<!-- A disabled fieldset disables every control in it, which Tab and the arrow keys then pass. It is no group for a screen reader (the list has a name). -->
<fieldset class="quick" role="none" disabled={!quickOn}>
  <Group>
    <Arrange at="hub.switches" glyphs={glyphs} details={switchSays} />
  </Group>
</fieldset>

<Group>
  <Segments at="hub.today" />
</Group>

<Group>
  <OpenButton at="hub.open" text="settings.hubOpen.button" byItself run={() => void open()} />
</Group>

<style>
  /* A fieldset has a frame, a padding and a width of its own: here it is only the switch that disables what is inside. */
  .quick {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  /* Only the list is dimmed: the note above it says why, and has to stay as easy to read as any other. */
  .quick:disabled :global(.lines) {
    opacity: 0.5;
  }

  @media (forced-colors: active) {
    .quick:disabled :global(.lines) {
      opacity: 1;
    }
    .quick:disabled :global(.name),
    .quick:disabled :global(.glyph) {
      color: GrayText;
    }
  }
</style>
