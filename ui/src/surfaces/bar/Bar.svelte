<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import type { Attachment } from 'svelte/attachments';
  import { stacks } from '../../lib/bar/clock';
  import { TITLE_MOST, fit, type Room } from '../../lib/bar/fit';
  import { PRESS, holdEnds, holdPlaying, shownItems, thereOf, type Held } from '../../lib/bar/items';
  import { LOGO_GLYPH, OPENS_ACTION, OPENS_NAME } from '../../lib/bar/logo';
  import { bridge } from '../../lib/bridge';
  import Liquid from '../../lib/glass/Liquid.svelte';
  import { holdStrip, lookOf, tintStyle } from '../../lib/glass/strip';
  import { hour24Of, localeFor } from '../../lib/locale';
  import { anchorOf, openMenu, openPanel } from '../../lib/panel';
  import { barGlass, seatOf } from '../../lib/seat';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  import type { Anchor, AppInfo, BarItem, MenuModel } from '../../lib/types';
  import Glyph from '../../lib/ui/Glyph.svelte';
  import StatusGlyphs from '../../lib/ui/StatusGlyphs.svelte';
  import { batteryText, networkText } from '../../lib/ui/statusText';
  import Clock from './Clock.svelte';
  import { appMenu, barMenu, frontName, logoMenu, runChoice, standardMenu, standardMenuIds, type StandardMenuId } from './menus';

  /** Which of the menu bars this is: there is one for each display. */
  const seat = seatOf(location.search);

  const s = $derived(shell.s!);
  const glass = $derived(barGlass(s.glass, seat));
  const cfg = $derived(s.settings.bar);

  // The bar draws the strip that the core sent once its picture is decoded: until then the one before stays, with its own tint and text colour, so that a
  // picture never stands with the tint of another and nothing flashes bare between two.
  const firstStrip = untrack(() => glass);
  let shown = $state.raw(firstStrip);
  const stripHold = holdStrip(firstStrip, (strip) => (shown = strip));
  $effect(() => stripHold.give(glass));
  $effect(() => () => stripHold.stop());
  const look = $derived(lookOf(shown, 'bar'));
  const appName = $derived(frontName(s.front));
  /** The regional format's language, for the clock. Undefined means the browser's own. */
  const locale = $derived(localeFor(s.appearance.region));
  /** Two pieces of glass with the wallpaper between them, in place of one strip. */
  const rounded = $derived(cfg.look === 'rounded');
  /** The corners of a piece: a pill while the bar is low, and a little less round when it is high. The piece lies 3 pixels inside the strip at top and bottom. */
  const PIECE_INSET = 3;
  const pieceRadius = $derived(Math.min(12, (cfg.height - 2 * PIECE_INSET) / 2));

  // What plays: the bar keeps what it was told for a minute after it stops (`holdPlaying`), so that a song that ends does not take its symbol away at once.
  let held = $state.raw<Held | null>(null);
  $effect(() => {
    const media = s.status.media;
    // `held` is read only here untracked, and what is kept goes through a local: an effect that depends on what it sets would run for ever.
    const next = holdPlaying(media, untrack(() => held), Date.now());
    held = next;
    const wait = holdEnds(next, Date.now());
    if (wait === null) return;
    const timer = setTimeout(() => (held = holdPlaying(null, next, Date.now())), wait);
    return () => clearTimeout(timer);
  });

  /** The symbols at the right end, in the person's order, those that are there now. The clock is not among them: it always stays, and last. */
  const items = $derived(shownItems(cfg.items, thereOf(s.status, held)));

  // What gives way when the two halves do not fit (`lib/bar/fit.ts`). The widths are those of what is drawn, read when it is drawn and kept for what is left out
  // after that; a width that was never read is a guess that a first reading replaces before the first picture (a resize observer is told before it is painted).
  let barWidth = $state(0);
  let known = $state.raw<Record<string, number>>({});
  /** Reads the width of the element and keeps it in `known`; `forget` makes it 0 when the element goes (the title of what plays: its width is not part of the rest). */
  function sized(key: string, forget = false): Attachment<HTMLElement> {
    return (node) => {
      const read = () => {
        const width = node.offsetWidth;
        if (known[key] !== width) known = { ...known, [key]: width };
      };
      untrack(read);
      const watch = new ResizeObserver(read);
      watch.observe(node);
      return () => {
        watch.disconnect();
        if (forget && known[key] !== 0) known = { ...known, [key]: 0 };
      };
    };
  }
  /** The padding of the bar in each look, both sides, and what a piece adds round its half: the width that the two halves do not have. */
  const chrome = $derived(rounded ? 6 + 4 * PIECE_INSET : 12);
  const room = $derived<Room>({
    total: Math.max(0, barWidth - chrome),
    // The logo, the gap, and the app's name as it is when nothing cuts it (a copy of its button that is not drawn, `.ghost`).
    left: (known.logo ?? 36) + 1 + (known.ghost ?? 70),
    menus: cfg.standardMenus ? standardMenuIds.map((id) => (known[`menu-${id}`] ?? 50) + 1) : [],
    // What the right half is without the title, with the gap that the title's symbol keeps from it.
    right: (known.right ?? 0) - (known.heard ?? 0),
    title: items.includes('playing') ? TITLE_MOST + 5 : 0,
  });
  const drawn = $derived(fit(room));

  /** What became of the shortcuts, for the menu that shows one. */
  let info = $state<AppInfo | null>(null);

  /** Which title or status button has its panel open, if any. */
  let open = $state<string | null>(null);
  /**
   * Every opening and every closing takes the next number, and only the newest may say that nothing is open
   * any more. A call that was closed or replaced settles later (the core reports it when it gets to it) and
   * must not clear what a newer press has just set.
   */
  let turn = 0;

  function modelFor(id: string): MenuModel {
    if (id === 'logo') return logoMenu(s, info);
    if (id === 'app') return appMenu(s);
    if (id === 'items') return barMenu(s);
    return standardMenu(id as StandardMenuId, s);
  }

  async function show(id: string, anchor: Anchor) {
    const mine = ++turn;
    open = id;
    let choice: string | null = null;
    try {
      choice = await openMenu(modelFor(id), anchor);
    } catch (error) {
      // Without this a refused or failed opening leaves the title lit and every hover opening a menu.
      console.warn('bar: the menu did not open', error);
    } finally {
      if (turn === mine) open = null;
    }
    if (choice) await choose(choice);
  }

  async function choose(choice: string) {
    try {
      await runChoice(choice, s);
    } catch (error) {
      console.warn('bar: the menu choice failed', error);
    }
  }

  /** Closes whatever is open, and says so first, so the answer to the call that opened it cannot undo this. */
  function shut() {
    turn++;
    open = null;
    bridge()
      .invoke('close_panel')
      .catch((error: unknown) => console.warn('bar: the panel did not close', error));
  }

  function press(id: string, element: Element) {
    // A second press on the open title closes its menu, as in any menu bar.
    if (open === id) shut();
    else void show(id, anchorOf(element, 'below', 'start'));
  }

  /** With one menu open, moving along the bar opens the menu under the pointer. */
  function glide(id: string, element: Element) {
    if (open !== null && open !== id) void show(id, anchorOf(element, 'below', 'start'));
  }

  /**
   * A click on the mark: its menu, or what the person chose that it opens. Something else that is open is closed first, as a press on a title would.
   * The right button always opens the menu (`context`), so that nothing is out of reach whatever the click does.
   */
  function pressLogo(element: Element) {
    const action = OPENS_ACTION[cfg.logoOpens];
    if (action === null) return press('logo', element);
    if (open !== null) shut();
    bridge()
      .invoke('run_action', { id: action })
      .catch((error: unknown) => console.warn('bar: the logo could not open what it was set to', error));
  }

  /**
   * A press of the right button: on the mark the menu of the mark, anywhere else the menu of the symbols, with a check for each one and the way into Settings.
   * It is opened under the pointer (or, for a key that asks for it, under the button that has the focus).
   */
  function context(e: MouseEvent) {
    e.preventDefault();
    const target = e.target as Element;
    const logo = target.closest('.logo');
    if (logo) return void show('logo', anchorOf(logo, 'below', 'start'));
    const button = target.closest('button');
    if (e.button !== 2 && button) return void show('items', anchorOf(button, 'below', 'start'));
    void show('items', { rect: { x: e.clientX, y: 0, width: 1, height: (e.currentTarget as Element).clientHeight }, side: 'below', align: 'start' });
  }

  /** The two buttons that open a panel of their own, which the keyboard cannot reach: Search asks for them by name. */
  let hubButton = $state<HTMLElement>();
  let clockButton = $state<HTMLElement>();

  // The bar never takes the keyboard, so Search opens the Control Hub and Today for someone who cannot point: it asks the core,
  // and the core tells this page (`bar://open-panel`, sent by `act` in `commands.rs`), which opens the panel under its own button as a press
  // would, so that the button shows it is open. An event that never comes, or one that names no panel, changes nothing here.
  onMount(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    bridge()
      .listen<unknown>('bar://open-panel', (kind) => {
        if (kind !== 'hub' && kind !== 'today') return;
        // The hub's own symbol may be switched off (`bar.items`): the panel then opens under the clock, which is always there and stands next to where it was.
        const element = kind === 'hub' ? (hubButton ?? clockButton) : clockButton;
        // Already open is what was asked for; pressing the button would shut it.
        if (element && open !== `status-${kind}`) void status(kind, element);
      })
      .then((off) => (gone ? off() : (stop = off)))
      .catch((error: unknown) => console.warn('bar: no listening for panels to open', error));
    return () => {
      gone = true;
      stop?.();
    };
  });

  onMount(() => {
    const learn = () =>
      void bridge()
        .invoke<AppInfo>('get_info')
        .then((found) => (info = found))
        .catch((error: unknown) => console.warn('bar: nothing is known about the shortcuts', error));
    learn();
    const stop = bridge().listen('info://changed', learn);
    return () => void stop.then((off) => off());
  });

  /** What the Control Hub hangs under, while the day is a tab in it: its two buttons then mean the one panel (`status`). */
  let hangs: Anchor | null = null;

  async function status(kind: 'hub' | 'today', element: Element) {
    const id = `status-${kind}`;
    if (open === id) {
      shut();
      return;
    }
    // With the day as a tab a press on the other button turns the page of the hub that is open, which stays where it hangs.
    const tabbed = s.settings.hub.today === 'tab';
    const turns = tabbed && (open === 'status-hub' || open === 'status-today');
    const anchor = (turns && hangs) || anchorOf(element, 'below', 'end');
    hangs = anchor;
    const mine = ++turn;
    open = id;
    // A tab of the hub turns its page as well: the button that is lit is the one of the page that shows, and a press on it closes the hub.
    const follow = (page: 'main' | 'today') => {
      if (turn === mine) open = page === 'today' ? 'status-today' : 'status-hub';
    };
    try {
      // With the day as a tab of the Control Hub, the clock opens the hub on that tab; the button of the hub itself opens its first page.
      const request = kind === 'today' && s.settings.hub.today === 'tab' ? ({ kind: 'hub', page: 'today' } as const) : { kind };
      await openPanel(request, anchor, tabbed ? follow : undefined);
    } catch (error) {
      console.warn('bar: the panel did not open', error);
    } finally {
      if (turn === mine) open = null;
    }
  }

  /** What a press on one of the symbols does (`PRESS`): the Control Hub opens under it, or Search runs. */
  function pressItem(id: BarItem, element: Element) {
    const does = PRESS[id];
    if (does === 'hub') void status('hub', element);
    else if (does === 'search') void bridge().invoke('run_action', { id: 'open-search' });
  }

  /**
   * What a button does when it is operated. A pointer press acts at once, as in any menu bar. A click that did
   * not come from a pointer (Enter or Space on a focused button, a screen reader's "activate", voice control)
   * has `detail` 0 and does the same, so one activation never acts twice: a real press has `detail` 1 or more
   * and its click is ignored. Only the main button: a right or a middle press opens nothing.
   */
  function pressed(act: (element: Element) => void) {
    return {
      onmousedown: (e: MouseEvent) => {
        if (e.button === 0 && e.detail > 0) act(e.currentTarget as Element);
      },
      onclick: (e: MouseEvent) => {
        if (e.detail === 0) act(e.currentTarget as Element);
      },
    };
  }

  const battery = $derived(batteryText(s.status.battery));
  const network = $derived(networkText(s.status.network));
  const volumeLabel = $derived(
    s.status.volume.muted ? t('status.muted') : t('status.volume', { percent: Math.round(s.status.volume.level * 100) }),
  );
</script>

<!-- A press beside the titles closes what is open, as one anywhere else does. This window never takes the keyboard, so the core does
     not hear of the press. -->
<svelte:window
  onmousedown={(e) => {
    if (!(e.target as Element).closest('button')) shut();
  }}
/>

{#snippet glassOf()}
  <!-- Rounded: the glass of one piece, 3 pixels inside the strip at the top and the bottom, with corners. The sheet of liquid glass has its own lens in each. -->
  <div class="glass" aria-hidden="true">
    <Liquid pane={look.pane} surface="bar" edge="pill" image={look.image} radius={pieceRadius} frame={true} shadow={false} follows={false} />
  </div>
{/snippet}

<div
  class={['bar', { solid: look.solid, sheet: look.sheet, rounded }]}
  data-scheme={look.pane.scheme}
  data-material={look.pane.material}
  data-glass={look.pane.step}
  style={tintStyle(look.pane)}
  style:--strip={look.image && !look.sheet ? `url("${look.image}")` : 'none'}
  style:--solid={look.colour ?? 'var(--glass-solid)'}
  style:--space="{cfg.spacing / 2}px"
  style:--piece-inset="{PIECE_INSET}px"
  style:--piece-radius="{pieceRadius}px"
  role="group"
  aria-label={t('bar.label')}
  bind:clientWidth={barWidth}
  oncontextmenu={context}
>
  <!-- Liquid glass only: the picture, bent along the lower edge, its tint and the light on that edge. Nothing is drawn here otherwise. -->
  {#if !rounded}<Liquid pane={look.pane} surface="bar" image={look.image} />{/if}
  <!-- A piece is only a box with glass of its own while the bar is rounded; as one strip it is nothing, and its group is a part of the bar. -->
  <div class="piece left">
    {#if rounded}{@render glassOf()}{/if}
    <div class="group left" role="group" aria-label={t('bar.menus')}>
      <button
        {@attach sized('logo')}
        class={['title', 'logo', { open: open === 'logo' }]}
        aria-label={cfg.logoOpens === 'menu' ? t('app.name') : t(OPENS_NAME[cfg.logoOpens])}
        aria-haspopup={cfg.logoOpens === 'menu' ? 'menu' : undefined}
        aria-expanded={cfg.logoOpens === 'menu' ? open === 'logo' : undefined}
        {...pressed((element) => pressLogo(element))}
        onmouseenter={(e) => cfg.logoOpens === 'menu' && glide('logo', e.currentTarget)}
      >
        <Glyph name={LOGO_GLYPH[cfg.logo]} size={16} />
      </button>
      <button
        class={['title', 'app', { open: open === 'app' }]}
        aria-haspopup="menu"
        aria-expanded={open === 'app'}
        {...pressed((element) => press('app', element))}
        onmouseenter={(e) => glide('app', e.currentTarget)}
      >
        <!-- The name comes from the app, so its own direction decides where the ellipsis goes. -->
        <span class="name" dir="auto">{appName}</span>
      </button>
      <!-- The same button, not drawn and not read: its width is what the app's name takes when nothing cuts it (`fit` needs it, and the button itself may be cut). -->
      <span class="title app ghost" aria-hidden="true" {@attach sized('ghost')}><span class="name" dir="auto">{appName}</span></span>
      {#if cfg.standardMenus}
        {#each standardMenuIds.slice(0, drawn.menus) as id (id)}
          <button
            {@attach sized(`menu-${id}`)}
            class={['title', { open: open === id }]}
            aria-haspopup="menu"
            aria-expanded={open === id}
            {...pressed((element) => press(id, element))}
            onmouseenter={(e) => glide(id, e.currentTarget)}
          >
            {t(`menu.${id}`)}
          </button>
        {/each}
      {/if}
    </div>
  </div>

  <div class="piece right">
    {#if rounded}{@render glassOf()}{/if}
    <div class="group right" role="group" aria-label={t('bar.status')} {@attach sized('right')}>
      {#each items as id (id)}
        {#if id === 'awake'}
          <button
            class="item"
            title={t('status.awake')}
            aria-label={t('status.awake')}
            aria-haspopup="dialog"
            aria-expanded={open === 'status-hub'}
            {...pressed((element) => pressItem(id, element))}
          >
            <Glyph name="cup" />
          </button>
        {:else if id === 'playing' && held}
          <button
            class="item playing"
            title={held.artist ? t('status.playingBy', { title: held.title, artist: held.artist }) : t('status.playing', { title: held.title })}
            aria-label={held.artist ? t('status.playingBy', { title: held.title, artist: held.artist }) : t('status.playing', { title: held.title })}
            aria-haspopup="dialog"
            aria-expanded={open === 'status-hub'}
            {...pressed((element) => pressItem(id, element))}
          >
            <Glyph name="note" />
            {#if drawn.title}<span class="heard" dir="auto" {@attach sized('heard', true)}>{held.title}</span>{/if}
          </button>
        {:else if id === 'language'}
          <!-- Said in full for a screen reader; the short tag is only drawn, because "ENG" is not a word. -->
          <span class="item text">
            <span class="sr-only">{t('status.language')}: {s.status.language}</span>
            <span aria-hidden="true" title={t('status.language')}>{s.status.language}</span>
          </span>
        {:else if id === 'battery'}
          <button
            class="item"
            title={battery}
            aria-label={battery}
            aria-haspopup="dialog"
            aria-expanded={open === 'status-hub'}
            {...pressed((element) => pressItem(id, element))}
          >
            {#if cfg.batteryPercent}<span class="tabular pct">{s.status.battery.percent}%</span>{/if}
            <StatusGlyphs kind="battery" battery={s.status.battery} />
          </button>
        {:else if id === 'network'}
          <button
            class="item"
            title={network}
            aria-label={network}
            aria-haspopup="dialog"
            aria-expanded={open === 'status-hub'}
            {...pressed((element) => pressItem(id, element))}
          >
            {#if s.status.network.kind === 'ethernet'}
              <Glyph name="ethernet" />
            {:else if s.status.network.kind === 'none'}
              <Glyph name="offline" />
            {:else}
              <StatusGlyphs kind="wifi" network={s.status.network} />
            {/if}
          </button>
        {:else if id === 'volume'}
          <button
            class="item"
            title={volumeLabel}
            aria-label={volumeLabel}
            aria-haspopup="dialog"
            aria-expanded={open === 'status-hub'}
            {...pressed((element) => pressItem(id, element))}
          >
            <StatusGlyphs kind="volume" volume={s.status.volume} />
          </button>
        {:else if id === 'search'}
          <button
            class="item"
            title={t('status.search')}
            aria-label={t('status.search')}
            {...pressed((element) => pressItem(id, element))}
          >
            <Glyph name="search" />
          </button>
        {:else if id === 'hub'}
          <button
            bind:this={hubButton}
            class={['item', { open: open === 'status-hub' }]}
            title={t('status.hub')}
            aria-label={t('status.hub')}
            aria-haspopup="dialog"
            aria-expanded={open === 'status-hub'}
            {...pressed((element) => pressItem(id, element))}
          >
            <Glyph name="hub" />
          </button>
        {/if}
      {/each}
      <!-- No aria-label: it would replace the date and time, which are this button's name (what is seen is what is said). -->
      <button
        bind:this={clockButton}
        class={['item', 'clock', { open: open === 'status-today' }]}
        title={t('status.today')}
        aria-haspopup="dialog"
        aria-expanded={open === 'status-today'}
        {...pressed((element) => status('today', element))}
      >
        <Clock
          seconds={cfg.clockSeconds}
          date={cfg.clockDate}
          hour24={hour24Of(cfg.clock24h, s.appearance.region)}
          {locale}
          form={cfg.clockForm}
          stacked={stacks(cfg.clockStacked, cfg.clockDate, cfg.height)}
        />
      </button>
    </div>
  </div>
</div>

<style>
  .bar {
    position: relative;
    display: flex;
    align-items: stretch;
    justify-content: space-between;
    width: 100%;
    height: 100%;
    padding: 0 6px;
    color: var(--fg);
    text-shadow: var(--text-shadow);
    isolation: isolate;
    overflow: hidden;
  }

  /* The glass: the blurred wallpaper for this strip of screen, then a tint, then a hairline. */
  .bar::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -2;
    background-image: var(--strip);
    background-size: 100% 100%;
  }
  .bar::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    /* Denser than the dock's shelf: this strip holds text, and white must stay readable over a bright patch. */
    background: var(--bar-tint);
    box-shadow: inset 0 -0.5px 0 var(--glass-rim);
    transition: background-color 0.25s var(--ease-out);
  }
  .bar.solid::before {
    background-image: none;
  }
  .bar.solid::after {
    background: var(--solid);
  }
  /* Liquid glass: the sheet (Liquid.svelte) draws the picture, the tint and the light along the lower edge, so these two are left out. A contrast theme
     draws no sheet and keeps the rules of its own block below. */
  @media not (forced-colors: active) {
    .bar.sheet::before,
    .bar.sheet::after {
      display: none;
    }
  }

  /* As one strip a piece is nothing: its group is a flex item of the bar, as it has always been. */
  .piece {
    display: contents;
  }

  .group {
    display: flex;
    align-items: center;
    min-width: 0;
    gap: 1px;
  }
  .right {
    flex: none;
    gap: 0;
  }

  /* Rounded: the bar itself draws nothing, and each half is a piece of glass 3 pixels inside the strip, with the wallpaper between the two. The buttons are as
     high as the strip as before, so that the edge of the screen still hits them; only the glass is smaller. The pieces are 3 pixels from the edge of the
     screen, and a piece has 3 pixels of its own round its half, so that the symbols stand where they stand in the full strip. */
  .bar.rounded {
    padding: 0 var(--piece-inset);
  }
  .bar.rounded::before,
  .bar.rounded::after {
    display: none;
  }
  .bar.rounded .piece {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: stretch;
    padding: 0 var(--piece-inset);
  }
  .bar.rounded .piece.left {
    min-width: 0;
  }
  .bar.rounded .piece.right {
    flex: none;
  }
  /* The glass of a piece. Frosted: the picture of the strip, fixed to the window so that each piece shows its own part of it, then the tint and a fine line
     all round. Liquid: the sheet in it draws all of that (and these two are left out, as they are for the strip). */
  .glass {
    position: absolute;
    inset: var(--piece-inset) 0;
    z-index: -1;
    isolation: isolate;
    border-radius: var(--piece-radius);
    overflow: hidden;
  }
  .glass::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -2;
    background-image: var(--strip);
    background-size: 100vw 100vh;
    background-attachment: fixed;
  }
  .glass::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    background: var(--bar-tint);
    box-shadow: inset 0 0 0 0.5px var(--glass-rim);
    border-radius: inherit;
    transition: background-color 0.25s var(--ease-out);
  }
  .bar.solid .glass::before {
    background-image: none;
  }
  .bar.solid .glass::after {
    background: var(--solid);
  }
  @media not (forced-colors: active) {
    .bar.sheet .glass::before,
    .bar.sheet .glass::after {
      display: none;
    }
  }

  /* A button is the whole height of the bar, so a pointer pushed against the top edge of the screen still hits it.
     What is drawn is the pill on ::before, inset by 2.5px as the button used to be. */
  .title,
  .item {
    position: relative;
    isolation: isolate;
    display: inline-flex;
    align-items: center;
    height: 100%;
    border-radius: 6px;
    white-space: nowrap;
  }
  .title::before,
  .item::before {
    content: '';
    position: absolute;
    inset: 2.5px 0;
    z-index: -1;
    border-radius: 6px;
    transition: background-color 0.12s var(--ease-press);
  }
  /* The global ring would be cut off by the bar's edge on a button this tall, so it is drawn inside. */
  .title:focus-visible,
  .item:focus-visible {
    outline-offset: -2px;
  }
  /* The lit pill of a button stays inside the glass of its piece, which is smaller than the button, with 2 pixels of glass round it. */
  .bar.rounded .title::before,
  .bar.rounded .item::before {
    inset: calc(var(--piece-inset) + 2px) 0;
  }
  .title {
    padding: 0 9px;
    font-weight: 450;
    letter-spacing: -0.003em;
  }
  .title.logo {
    padding: 0 10px 0 9px;
  }
  .title.app {
    font-weight: 650;
    min-width: 0;
  }
  .name {
    min-width: 0;
    overflow-x: clip;
    text-overflow: ellipsis;
    max-width: 240px;
  }
  .item {
    /* Half of the space that the person chose between the symbols (14 pixels at first). */
    padding: 0 var(--space, 7px);
    gap: 5px;
  }
  .item.text {
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0.02em;
  }
  .item.clock {
    padding: 0 9px;
    font-weight: 500;
  }
  .pct {
    font-size: 12px;
    font-weight: 500;
  }
  /* The title of what plays: at most 160 pixels, and cut with an ellipsis. `overflow-x: clip` and not `hidden`, as the name of the app has it. */
  .heard {
    min-width: 0;
    max-width: 160px;
    overflow-x: clip;
    text-overflow: ellipsis;
    font-size: 12px;
    font-weight: 500;
  }
  /* The name of the app as wide as it is when nothing cuts it: it is not seen and takes no room, and only its width is read. */
  .ghost {
    position: absolute;
    inset-block-start: 0;
    visibility: hidden;
    pointer-events: none;
  }

  button.title:hover::before,
  button.item:hover::before {
    background: var(--hover);
  }
  button.title.open::before,
  button.item.open::before,
  button.title:active::before,
  button.item:active::before {
    background: var(--press);
  }

  /* On liquid glass what the pointer is over, and the menu that is open, are small pieces of glass that light up: a rounder pill, a fill, and light along
     its rim (the fills are the tokens that the contrast test holds; the light is inside the pill and takes nothing from the text). */
  @media not (forced-colors: active) {
    .bar.sheet .title,
    .bar.sheet .item {
      border-radius: 11px;
    }
    .bar.sheet .title::before,
    .bar.sheet .item::before {
      border-radius: 11px;
      transition:
        background-color 0.12s var(--ease-press),
        box-shadow 0.12s var(--ease-press);
    }
    .bar.sheet button.title:hover::before,
    .bar.sheet button.item:hover::before {
      background: var(--bar-hover, var(--hover));
      box-shadow:
        inset 0 0 0 0.5px rgb(255 255 255 / 0.2),
        inset 0 1px 1px -0.5px rgb(255 255 255 / 0.45);
    }
    .bar.sheet button.title.open::before,
    .bar.sheet button.item.open::before,
    .bar.sheet button.title:active::before,
    .bar.sheet button.item:active::before {
      background: var(--bar-press, var(--press));
      box-shadow:
        inset 0 0 0 0.5px rgb(255 255 255 / 0.35),
        inset 0 1px 1px -0.5px rgb(255 255 255 / 0.7);
    }
    /* Light glass is lit with white, and so is a hover: it brightens the glass under dark text, which can only help it. White on glass that is nearly white
       is hardly to be seen, so the piece also lies a little above it: a hair of shade round it and a soft one below, outside the text. */
    .bar.sheet[data-scheme='light'] button.title:hover::before,
    .bar.sheet[data-scheme='light'] button.item:hover::before {
      background: rgb(255 255 255 / 0.38);
      box-shadow:
        inset 0 0 0 0.5px rgb(255 255 255 / 0.7),
        inset 0 1px 1px -0.5px #fff,
        0 0 0 0.5px rgb(0 0 0 / 0.07),
        0 1px 4px rgb(0 0 0 / 0.1);
    }
    .bar.sheet[data-scheme='light'] button.title.open::before,
    .bar.sheet[data-scheme='light'] button.item.open::before,
    .bar.sheet[data-scheme='light'] button.title:active::before,
    .bar.sheet[data-scheme='light'] button.item:active::before {
      background: rgb(255 255 255 / 0.5);
      box-shadow:
        inset 0 0 0 0.5px rgb(255 255 255 / 0.85),
        inset 0 1px 1px -0.5px #fff,
        0 0 0 0.5px rgb(0 0 0 / 0.1),
        0 1px 4px rgb(0 0 0 / 0.14);
    }
  }

  /* The symbols are marks, and the limit on the picture covers text only: on liquid glass, and on clear and thin frosted glass, they get a fine ring
     (`--mark-ring` of app.css, which is empty where no ring belongs; the rule says where it is, so that no filter is made where it is not). */
  @media not (forced-colors: active) {
    .bar[data-material='liquid']:not([data-glass='solid']) :global(svg),
    .bar[data-glass='clear'] :global(svg),
    .bar[data-glass='thin'] :global(svg) {
      filter: drop-shadow(0 0 0.5px var(--mark-ring));
    }
  }

  /* A Windows contrast theme: one solid strip with a line under it, and the lit button in the theme's own
     highlight colours. Shadows and tints do not survive, so each cue is a colour the theme chose. */
  @media (forced-colors: active) {
    .bar::before {
      background-image: none;
    }
    .bar::after,
    .bar.solid::after {
      background: Canvas;
      box-shadow: none;
      border-bottom: 1px solid CanvasText;
    }
    .glass::before {
      background-image: none;
    }
    .glass::after,
    .bar.solid .glass::after {
      background: Canvas;
      box-shadow: none;
      border: 1px solid CanvasText;
    }
    button.title:hover::before,
    button.item:hover::before,
    button.title.open::before,
    button.item.open::before,
    button.title:active::before,
    button.item:active::before {
      background: Highlight;
    }
    button.title:hover,
    button.item:hover,
    button.title.open,
    button.item.open,
    button.title:active,
    button.item:active {
      forced-color-adjust: none;
      color: HighlightText;
      text-shadow: none;
    }
    .title:focus-visible,
    .item:focus-visible {
      outline-offset: -3px;
    }
  }
</style>
