<script module lang="ts">
  /**
   * The tick `Also change the wallpaper`: no setting, so that a style never puts a picture on the desktop unasked. It starts off in every window and
   * stays as the person left it until the window is closed, also while they look at another page.
   */
  const picture = $state({ on: false });
</script>

<script lang="ts">
  import { act, openPage } from '../../../lib/settings/act';
  import { change, undo } from '../../../lib/settings/change.svelte';
  import { sharedFilters } from '../../../lib/settings/mini-glass';
  import { miniOf, styleMini } from '../../../lib/settings/mini-of';
  import type { PageProps } from '../../../lib/settings/pages';
  import { here } from '../../../lib/settings/places';
  import { NAME_OF, SAY_OF, STYLE_NAMES, changesFor, isStyle, styleOf, type StyleName } from '../../../lib/settings/styles';
  import { wordsOf } from '../../../lib/settings/table';
  import { t } from '../../../lib/strings';
  import { askWallpaper, offered } from '../../../lib/wallpaper';
  import Switch from '../../../lib/ui/Switch.svelte';
  import Mini from '../art/Mini.svelte';
  import MiniFilters from '../art/MiniFilters.svelte';
  import { aboutOf, titleOf } from '../parts/at';
  import Cards from '../parts/Cards.svelte';
  import Group from '../parts/Group.svelte';
  import OpenButton from '../parts/OpenButton.svelte';
  import Row from '../parts/Row.svelte';
  import Segments from '../parts/Segments.svelte';
  import Swatches from '../parts/Swatches.svelte';

  // How everything looks. First the ready-made styles, each of which sets glass, colours, menu bar, dock and Control Hub together; then the choices that
  // those are made of: the kind and strength of the glass, the accent colour, the colour of the text, how the pictures of apps are drawn and the
  // animations, which are WowOS's own choices and reach every surface; and, below them, what Windows decides and WowOS only shows. Every card is the
  // small desktop of `art/Mini.svelte` with that choice in it and the rest as it is now (a style's card shows the whole style).

  let { s, info }: PageProps = $props();

  // The styles --------------------------------------------------------------------------------------------------------------------------------

  /** The designs the core draws, should a style be painted on one that it does not offer. Before the core answers: those of the table. */
  let designs = $state<readonly string[]>(offered(null, wordsOf('wallpaper.design')));
  $effect(() => {
    let alive = true;
    void askWallpaper().then((answer) => {
      if (alive && answer) designs = offered(answer, wordsOf('wallpaper.design'));
    });
    return () => {
      alive = false;
    };
  });

  /** The style whose list is all as it is now, or none once the person has moved one value off. */
  const current = $derived(styleOf(s.settings));
  const styles = $derived(STYLE_NAMES.map((name) => ({ value: name, text: t(NAME_OF[name]) })));
  const undoable = $derived(info?.undo?.what === 'style');

  /** One click: the whole list in one command, which the core keeps so that one Undo takes it back (styles in a row keep the first earlier value). */
  function apply(word: string): void {
    if (isStyle(word)) void change(changesFor(word, { also: picture.on, offered: designs }), 'style');
  }

  let cards = $state<HTMLElement>();
  /** Undo was pressed and its button goes when the core has answered; the keyboard then goes to the cards, as it would be lost otherwise. */
  let waiting = $state(false);
  let giveUp: ReturnType<typeof setTimeout> | undefined;

  async function takeBack(): Promise<void> {
    waiting = true;
    clearTimeout(giveUp);
    giveUp = setTimeout(() => (waiting = false), 1500);
    if (!(await undo())) waiting = false;
  }

  $effect(() => {
    if (!waiting || undoable) return;
    waiting = false;
    cards?.querySelector<HTMLElement>('[role="radio"][tabindex="0"]')?.focus();
  });

  // The choices ---------------------------------------------------------------------------------------------------------------------------------

  /** Windows has transparency off: every surface is solid, so what the strength would do cannot be seen, and its cards are dimmed and cannot be used. */
  const off = $derived(s.appearance.reduceTransparency);

  /** The wallpaper has a colour of its own to take, or has none right now. */
  const wallpaper = $derived(s.appearance.wallpaperAccent);

  /**
   * The small desktop of every card of the page, and the filters they need, each once. The cards are some thirty drawings of three pieces of glass,
   * most of them the same glass over the same wallpaper: they refer to these (`shared`) and do not each make their own.
   */
  const minis = $derived([
    ...STYLE_NAMES.map((name) => styleMini(name, s.appearance.theme)),
    ...wordsOf('appearance.material').map((word) => miniOf('material', word, s.settings.appearance, s.appearance.theme)),
    ...wordsOf('appearance.glass').map((word) => miniOf('glass', word, s.settings.appearance, s.appearance.theme)),
    ...wordsOf('appearance.text').map((word) => miniOf('text', word, s.settings.appearance, s.appearance.theme)),
  ]);
  const filters = $derived(sharedFilters(minis));

  const themes = $derived([
    { value: 'light', text: t('settings.theme.light') },
    { value: 'dark', text: t('settings.theme.dark') },
  ]);
</script>

<MiniFilters {filters} />
{#snippet look(word: string)}<Mini {...styleMini(word as StyleName, s.appearance.theme)} shared />{/snippet}
{#snippet material(word: string)}<Mini {...miniOf('material', word, s.settings.appearance, s.appearance.theme)} shared />{/snippet}
{#snippet strength(word: string)}<Mini {...miniOf('glass', word, s.settings.appearance, s.appearance.theme)} shared />{/snippet}
{#snippet colour(word: string)}<Mini {...miniOf('text', word, s.settings.appearance, s.appearance.theme)} shared />{/snippet}
<!-- A word that the wallpaper has no colour for: an empty disc with a stroke through it, and the note above says why. -->
{#snippet nothing()}
  <svg class="none" viewBox="0 0 30 30" aria-hidden="true"><path d="M9 21 21 9" /></svg>
{/snippet}

<div bind:this={cards}>
  <Group>
    <Cards
      row="appearance.styles"
      choices={styles}
      on={current}
      onpick={apply}
      across={3}
      focusOnly
      picture={look}
      say={(word) => t(SAY_OF[word as StyleName])}
    />
    <Row at="appearance.styleWallpaper">
      <Switch
        checked={picture.on}
        label={titleOf('appearance.styleWallpaper')}
        describedby={aboutOf('appearance.styleWallpaper')}
        onchange={(next) => (picture.on = next)}
      />
    </Row>
    <OpenButton at="appearance.styleUndo" text="settings.undo" disabled={!undoable} run={() => void takeBack()} />
  </Group>
</div>

<Group>
  <Cards at="appearance.material" across={2} picture={material} />
</Group>

<!-- While Windows has transparency off the cards cannot be used: a disabled fieldset disables every button in it, which Tab and the arrow keys
     then pass. It is no group for a screen reader (the radio group with a name is inside it). -->
<fieldset class="steps" role="none" disabled={off}>
  <Group>
    <Cards at="appearance.glass" across={5} picture={strength} />
  </Group>
</fieldset>
{#if here('windows.transparencyOff', s, info)}
  <Group>
    <OpenButton at="windows.transparencyOff" text="settings.open" run={() => openPage('ms-settings:easeofaccess-visualeffects')} />
  </Group>
{/if}

<Group>
  <Swatches at="appearance.accent" colours={{ windows: s.appearance.windowsAccent, ...(wallpaper === null ? {} : { wallpaper }) }} sample={nothing} />
</Group>

<Group>
  <Cards at="appearance.text" across={3} picture={colour} />
</Group>

<Group>
  <Segments at="appearance.appIcons" />
</Group>

<Group>
  <Segments at="appearance.motion" />
</Group>

<h2 class="caption">{t('appearance.fromWindows')}</h2>
<Group>
  <!-- The theme is Windows' own: a choice asks the core to switch it, as Windows Settings does, and writes no setting of ours. -->
  <Segments at="windows.theme" options={themes} value={s.appearance.theme} onpick={(theme) => theme !== s.appearance.theme && act('toggle-theme')} />
  <OpenButton at="windows.accent" text="settings.change" run={() => openPage('ms-settings:colors')}>
    {#snippet before()}
      <span class="swatch" style:background={s.appearance.windowsAccent}></span>
    {/snippet}
  </OpenButton>
</Group>
<Group>
  <Row at="windows.transparency"><span class="value">{t(s.appearance.reduceTransparency ? 'hub.off' : 'hub.on')}</span></Row>
  <!-- What Windows says, not what is in force: the person's own Fewer must not read as if Windows had them off. -->
  <Row at="windows.motion"><span class="value">{t(s.appearance.windowsReduceMotion ? 'hub.off' : 'hub.on')}</span></Row>
  <OpenButton at="windows.visualEffects" text="settings.open" run={() => openPage('ms-settings:easeofaccess-visualeffects')} />
</Group>

<style>
  .value {
    color: var(--fg-dim);
  }
  .swatch {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 0.5px rgb(0 0 0 / 0.2);
  }
  /* The name of the group of what Windows says: small, above its cards, and read as a heading by a screen reader. */
  .caption {
    margin: 22px 4px 8px;
    font: 600 12px/1.3 var(--font-text);
    color: var(--fg-dim);
  }
  /* A fieldset has a frame, a padding and a width of its own: here it is only the switch that disables what is inside. */
  .steps {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  .steps:disabled {
    opacity: 0.5;
  }
  .none {
    width: 100%;
    height: 100%;
    fill: none;
    stroke: var(--fg-dim);
    stroke-width: 2;
    stroke-linecap: round;
  }

  @media (forced-colors: active) {
    /* A sample of the real colour: the one place a contrast theme must not replace it. */
    .swatch {
      forced-color-adjust: none;
      box-shadow: none;
      outline: 1px solid CanvasText;
    }
    .steps:disabled {
      opacity: 1;
    }
    .steps:disabled :global(.name) {
      color: GrayText;
    }
    .none {
      stroke: CanvasText;
    }
  }
</style>
