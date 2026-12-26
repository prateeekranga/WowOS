<script lang="ts">
  import { onMount, tick, untrack, type Component } from 'svelte';
  import { createAnnouncer, matchesText, searchWords } from '../../lib/announce';
  import { bridge } from '../../lib/bridge';
  import { composing } from '../../lib/ime';
  import { chosenIndex, step, type Pick as Chosen } from '../../lib/search/selection';
  import { endTrial, learnInfo, session } from '../../lib/settings/change.svelte';
  import { keyDoes } from '../../lib/settings/close';
  import { pageFor, wayTo } from '../../lib/settings/go';
  import { PAGES, pageFile, type PageId, type PageProps } from '../../lib/settings/pages';
  import { placesOn } from '../../lib/settings/places';
  import { reveal } from '../../lib/settings/reveal';
  import { WELCOME, type WelcomeProps } from '../../lib/settings/welcome';
  import { shell } from '../../lib/state.svelte';
  import { t } from '../../lib/strings';
  import { still } from '../../lib/taste.svelte';
  import Glyph from '../../lib/ui/Glyph.svelte';
  import Find from './parts/Find.svelte';
  import Foot from './parts/Foot.svelte';
  import Found from './parts/Found.svelte';

  // WowOS's own settings, in an ordinary window. Every control writes its setting straight away; there is nothing to save or cancel.
  //
  // This is the frame: the field that finds a setting, the tabs, the heading, the line that says what went wrong, the page and its foot (Reset
  // This Page, Undo). The pages are files of their own in `pages/`, made of the parts in `parts/`; a page gets its tab as soon as its file is
  // there and its places file (`lib/settings/places/`) has a row in it, so adding a page needs no change here. See README.md in this folder.
  //
  // The welcome (`Welcome.svelte`) is not a page: it takes the place of the tabs and the page, while it is up, and a word for any page or row ends
  // it. It is loaded when it is asked for, because nearly every window of Settings is never shown it.

  // Every page that is written. Not every page of the list has been: the tab of one that has not is left out.
  const written = import.meta.glob<{ default: Component<PageProps> }>('./pages/*.svelte', { eager: true });
  const tabs = PAGES.filter((page) => written[`./pages/${pageFile(page.id)}`] !== undefined && placesOn(page.id).length > 0);
  const open = tabs.map((tab) => tab.id);

  /** What the window was opened for (the page, or the name of a row), which it shows as soon as the state is there. */
  const asked = new URLSearchParams(location.search).get('section');

  let current = $state<PageId>(pageFor(asked, open));
  /** A word to show once the state is there: from the address, from the core while the window is open, or from a result of the find field. */
  let pending = $state<string | null>(asked === WELCOME ? null : asked);
  /**
   * The welcome is up: `first` when the window was made for it (leaving it is all the window was for, so the window closes), `again` when it was
   * asked for in a window that was open (the page that was shown comes back).
   */
  let welcome = $state<'first' | 'again' | null>(null);
  let Welcome = $state.raw<Component<WelcomeProps> | null>(null);
  /** What was typed in the find field, and which result the arrow keys have chosen (by name, for that text: see `lib/search/selection.ts`). */
  let query = $state('');
  let pick = $state.raw<Chosen | null>(null);
  let heading = $state<HTMLElement>();
  let main = $state<HTMLElement>();
  let field = $state<HTMLInputElement>();
  /**
   * The index of the field (`lib/settings/find`), which is a good part of what the window loads and which nothing needs until a person goes to the field:
   * it is fetched when the field first gets the focus, which is well before the first word is typed.
   */
  let finder = $state.raw<Pick<typeof import('../../lib/settings/find'), 'findPlaces'> | null>(null);
  let finderAsked = false;
  function learnFinder() {
    if (finderAsked) return;
    finderAsked = true;
    // An index that cannot be fetched finds nothing, and the field says so, instead of leaving the window with a blank list.
    import('../../lib/settings/find').then(
      (module) => (finder = module),
      () => (finder = { findPlaces: () => [] }),
    );
  }
  /** What the hidden status line says: how many results, once typing has paused. */
  let status = $state('');
  /** Set a moment after the window is made: a core that does not answer `get_info` must not keep a row from being shown. */
  let infoLate = $state(false);

  const say = createAnnouncer((text) => (status = text));
  const s = $derived(shell.s);
  const Page = $derived(written[`./pages/${pageFile(current)}`]?.default);
  const info = $derived(session.info);
  const searching = $derived(query.trim() !== '');
  /**
   * The question of the taskbar's trial is up and to be seen: Escape then answers it (`keyDoes`). It is in its row on General, and neither another page
   * nor results, which stand in the place of the page, show it; a few spaces in the field find nothing and cover nothing. Where it is not to be seen,
   * Escape closes the window as always, and that is the same answer.
   */
  const asking = $derived(!searching && current === 'general' && (info?.trialLeft ?? null) !== null);
  /** The page whose tab is marked: none while results stand in its place. */
  const shown = $derived(searching ? null : current);
  const found = $derived(s && searching && finder ? finder.findPlaces(query, s, info) : []);
  const rows = $derived(found.map((one) => ({ key: one.name, kind: 'setting' })));
  const chosen = $derived(chosenIndex(rows, pick, query));

  /** A page changes: it starts at its top, whatever the one before was scrolled to. */
  async function top() {
    await tick();
    main?.scrollTo(0, 0);
  }

  /** From a tab: the page changes, and a person using the keyboard (or a screen reader) is taken to its heading, which names it. */
  function choose(id: PageId) {
    query = '';
    pick = null;
    current = id;
    void top().then(() => heading?.focus({ preventScroll: true }));
  }

  /**
   * Shows what a word asks for: the page, and for the name of a row also the row, lit and with the keyboard on its control. It is the same
   * whether the word comes from the address, from outside while the window is open, or from a result of the find field.
   */
  async function arrive(word: string) {
    const way = wayTo(word, shell.s!, session.info, open);
    query = '';
    pick = null;
    const changed = way.page !== current;
    current = way.page;
    await tick();
    if (changed) main?.scrollTo(0, 0);
    if (main) reveal(main, heading, way.light, still());
  }

  // A word waits for the state, and for the answer of `get_info` (some rows depend on it) for as long as that takes, but not for ever.
  $effect(() => {
    if (pending === null || !s || !(info || infoLate)) return;
    const word = pending;
    pending = null;
    untrack(() => void arrive(word));
  });

  // The count of results is said once typing has paused, and the line is emptied at once when the field is.
  $effect(() => {
    if (!searching) return say.now('');
    const best = found[0];
    say.later(matchesText(found.length, best ? t(best.place.title) : undefined, searchWords));
  });

  /** The welcome is asked for: its file is loaded first, so that the window never shows the page for a moment and then the welcome. */
  async function showWelcome(how: 'first' | 'again') {
    Welcome ??= (await import('./Welcome.svelte')).default;
    welcome = how;
  }

  /** The welcome is over (Skip, Done, Escape): the window that was made for it has nothing else to show, and the one that was open has its page. */
  function leaveWelcome() {
    if (welcome === 'first') {
      void bridge().invoke('close_surface', { name: 'settings' });
      return;
    }
    welcome = null;
    void top().then(() => heading?.focus({ preventScroll: true }));
  }

  /** A word from outside while the window is open: the welcome again, or a page or a row, which end the welcome if it is up. */
  function hear(word: string) {
    if (word === WELCOME) {
      if (welcome === null) void showWelcome('again');
      return;
    }
    welcome = null;
    pending = word;
  }

  /** The keys of the window as a whole; the arrow keys of the results are the field's (`inField`). */
  function onKeys(e: KeyboardEvent) {
    // The welcome has no field and no tabs, and answers Escape itself.
    if (welcome) return;
    const does = keyDoes(e, query !== '', asking);
    if (does === 'putBack') {
      e.preventDefault();
      void endTrial();
    } else if (does === 'find') {
      e.preventDefault();
      field?.focus();
      field?.select();
    } else if (does === 'clear') {
      e.preventDefault();
      query = '';
      field?.focus();
    } else if (does === 'close') {
      void bridge().invoke('close_surface', { name: 'settings' });
    }
  }

  /** The keys of the find field that move through the results and open one, as in Search. */
  function inField(e: KeyboardEvent) {
    if (composing(e)) return;
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      pick = step(rows, pick, query, 1) ?? pick;
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      pick = step(rows, pick, query, -1) ?? pick;
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const one = found[chosen];
      if (one) pending = one.name;
    }
  }

  onMount(() => {
    const b = bridge();
    const stopInfo = learnInfo();
    // The window is told to show another page, or a row, when it is asked for one while it is open.
    const section = b.listen<string>('settings://section', hear);
    const late = setTimeout(() => (infoLate = true), 800);
    // The window is made hidden and shown once there is something to see. A welcome that cannot be loaded is not worth a window that never
    // comes: it gives way to General, which is what a word that leads nowhere shows.
    const loaded = asked === WELCOME ? showWelcome('first').catch(() => undefined) : Promise.resolve();
    void loaded.then(tick).then(() => b.invoke('surface_ready'));
    return () => {
      stopInfo();
      void section.then((off) => off());
      clearTimeout(late);
      say.cancel();
    };
  });
</script>

<svelte:window onkeydown={onKeys} />

<div class="window" data-scheme={s?.appearance.theme ?? 'dark'}>
  {#if welcome && Welcome}
    {#if s}<Welcome {s} {info} onleave={leaveWelcome} />{/if}
  {:else}
    <div class="side">
      <Find bind:value={query} bind:field active={found[chosen] ? `found-${chosen}` : undefined} listed={found.length > 0} onkeydown={inField} onfocus={learnFinder} />
      <nav aria-label={t('settings.pages')}>
        {#each tabs as tab (tab.id)}
          <button class={['tab', { current: shown === tab.id }]} aria-current={shown === tab.id ? 'page' : undefined} onclick={() => choose(tab.id)}>
            <span class="badge"><Glyph name={tab.glyph} size={13} /></span>
            {t(tab.label)}
          </button>
        {/each}
      </nav>
    </div>

    <main bind:this={main}>
      <h1 tabindex="-1" bind:this={heading}>{searching ? t('search.results') : t(PAGES.find((page) => page.id === current)!.label)}</h1>
      {#if info?.saveFailed}<p class="problem" role="alert">{t('settings.saveFailed')}</p>{/if}
      {#if session.problem}<p class="problem" role="alert">{session.problem}</p>{/if}
      <!-- Always on the page, so that what is put into it is said. -->
      <div class="sr-only" role="status">{status}</div>

      {#if !s || !Page}
        <!-- Nothing to show until the first state arrives, which is at once. -->
      {:else if searching}
        <!-- Until the index has come the list is not drawn at all, so that "Nothing matches that" is not said before anything was looked for. -->
        {#if finder}
          <Found {found} {chosen} onpoint={(i) => (pick = { text: query, key: found[i]!.name })} onopen={(name) => (pending = name)} />
        {/if}
      {:else}
        <Page {s} {info} />
        <Foot page={current} {s} {info} />
      {/if}
    </main>
  {/if}
</div>

<style>
  .window {
    position: absolute;
    inset: 0;
    display: flex;
    color: var(--fg);
    background: var(--page);
    font-size: 13px;
    /* Settings is not glass: the keyboard ring is the text colour, which stands out on the page whatever the accent is (a pale one would not). */
    --focus: var(--fg);
  }
  .window[data-scheme='dark'] {
    --page: #1f2126;
    --side: #26282e;
    /* Not see-through: a ring of this colour round a mark has to hide what is under it. */
    --card: #2b2d32;
    --card-edge: rgb(255 255 255 / 0.08);
  }
  .window[data-scheme='light'] {
    --page: #f4f5f8;
    --side: #e8eaef;
    --card: #fff;
    --card-edge: rgb(0 0 0 / 0.08);
  }

  /* The field and the tabs, in a column the width of the tabs. The field stays where it is; the tabs scroll when the window is too low for them. */
  .side {
    flex: none;
    width: 208px;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--side);
    box-shadow: inset -0.5px 0 0 var(--separator);
  }
  nav {
    flex: 1 1 auto;
    min-height: 0;
    padding: 10px 10px 14px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-y: auto;
    scrollbar-width: thin;
  }
  .tab {
    /* A tab keeps its height when there are too many for the window: they scroll instead of being squeezed. */
    flex: none;
    display: flex;
    align-items: center;
    gap: 9px;
    height: 32px;
    padding: 0 8px;
    border-radius: 7px;
    text-align: left;
  }
  .tab:hover {
    background: var(--hover);
  }
  .tab.current {
    background: var(--accent);
    color: var(--accent-fg);
  }
  .badge {
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: 6px;
    color: #fff;
    background: linear-gradient(#8e98ab, #646d80);
  }
  /* The glyph follows the text on the accent: black on a pale one. */
  .tab.current .badge {
    color: var(--accent-fg);
    background: color-mix(in srgb, var(--accent-fg) 22%, transparent);
  }

  main {
    flex: 1;
    min-width: 0;
    min-height: 0;
    padding: 22px 28px 28px;
    overflow-y: auto;
    scrollbar-width: thin;
  }
  h1 {
    /* It takes the focus when a page opens: its ring should hug the title, not run the width of the page. */
    width: fit-content;
    max-width: 100%;
    margin: 0 0 16px;
    border-radius: 4px;
    font: 600 20px/1.2 var(--font-display);
    transition: box-shadow 0.5s ease;
  }
  /* A link to a row that is not on the page lights the heading, which says where the person has come to (see `lib/settings/reveal.ts`). */
  h1:global([data-lit]) {
    box-shadow: 0 0 0 6px color-mix(in srgb, var(--accent) 22%, transparent);
  }
  .problem {
    margin: 0 0 14px;
    padding: 9px 12px;
    border-radius: 8px;
    color: #fff;
    background: var(--danger);
  }

  /* A window made narrower, or a page zoomed in (which narrows what it has to draw in): the tabs go above the page instead of beside it. */
  @media (max-width: 620px) {
    .window {
      flex-direction: column;
    }
    /* The field stays; the tabs wrap, and scroll when they would take more than half of the window. */
    .side {
      width: auto;
      max-height: 50%;
      box-shadow: inset 0 -0.5px 0 var(--separator);
    }
    nav {
      flex-direction: row;
      flex-wrap: wrap;
      align-content: flex-start;
      padding: 8px;
    }
    main {
      padding: 16px;
    }
  }
  /* Much narrower (page zoom of 200% and more): the tabs drop their icons, which only decorate the words, to leave room for the page. */
  @media (max-width: 480px) {
    nav {
      padding: 6px 8px;
    }
    .badge {
      display: none;
    }
    .tab {
      height: 30px;
      padding: 0 10px;
    }
  }

  /* A Windows contrast theme drops shadows and replaces colours, so the system colours are written out here. */
  @media (forced-colors: active) {
    .side {
      box-shadow: none;
      border-right: 1px solid CanvasText;
    }
    h1:global([data-lit]) {
      box-shadow: none;
      outline: 2px solid Highlight;
      outline-offset: 4px;
    }
    .tab:hover {
      outline: 1px solid Highlight;
      outline-offset: -1px;
    }
    .tab.current {
      forced-color-adjust: none;
      background: Highlight;
      color: HighlightText;
    }
    .badge {
      background-image: none;
      background-color: ButtonFace;
      color: ButtonText;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .tab.current .badge {
      background: transparent;
      color: HighlightText;
      outline-color: HighlightText;
    }
    .problem {
      box-shadow: none;
      outline: 2px solid CanvasText;
      outline-offset: -2px;
    }
    /* The outline above would otherwise replace the keyboard ring when the pointer is also over the tab. */
    .tab:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
  }

  @media (forced-colors: active) and (max-width: 620px) {
    .side {
      border-right: 0;
      border-bottom: 1px solid CanvasText;
    }
  }
</style>
