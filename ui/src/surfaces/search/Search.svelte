<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { devicePixelRatio as pixelRatio, innerHeight } from 'svelte/reactivity/window';
  import { createAnnouncer, matchesText, searchWords } from '../../lib/announce';
  import { bridge } from '../../lib/bridge';
  import Liquid from '../../lib/glass/Liquid.svelte';
  import { prewarm } from '../../lib/glass/lens';
  import { piece } from '../../lib/glass/piece';
  import { drawsLiquid, paneOf, paneStyleText } from '../../lib/glass/steps';
  import { refusedNote } from '../../lib/hub';
  import { composing } from '../../lib/ime';
  import { dayText, localeFor } from '../../lib/locale';
  import { Look } from '../../lib/look.svelte';
  import { connectOverlay, dismiss } from '../../lib/overlay';
  import { dockTopOf, lineHeight, listHeight, PANE_WIDTH, SIZES, TYPE, type ListLine } from '../../lib/search/box';
  import { isConversion, kindKey, spokenOf, titleOf } from '../../lib/search/describe';
  import { answered, ASK_DELAY, awaiting, canReveal, due, kindWords, newFeed, noteKey, openProblem, plain, refused, reset, shouldAsk, typed, type FileFeed } from '../../lib/search/files';
  import { viewOf } from '../../lib/search/pane';
  import { Peeker } from '../../lib/search/peek.svelte';
  import { LEAST_TEXT, loadFinder, type OwnFinder } from '../../lib/search/own';
  import { chosenIndex, defaultKey, meant, point, pointerMoved, settle, shifted, stands, step, type Pick, type Shift } from '../../lib/search/selection';
  import { searchParts, type Result, type SearchContext } from '../../lib/search/sources';
  import { whatOf } from '../../lib/search/used';
  import { keepSecondClick } from '../../lib/second-click';
  import { shell } from '../../lib/state.svelte';
  import { t, type StringKey } from '../../lib/strings';
  import { taskbarWay } from '../../lib/taskbar';
  import type { AppEntry, AppInfo, OpenedFile, Pane, Peek, Rect, UsedEntry } from '../../lib/types';
  import Glyph from '../../lib/ui/Glyph.svelte';
  import Beside from './Pane.svelte';

  // Search: a field in the middle of the screen that finds apps, open windows, settings pages
  // and actions, works out sums, and offers the web for everything else.

  /** Room around the box for its shadow. The core sizes the window with the same number (`SEARCH_PAD`, which a test holds this to). */
  const PAD = 28;
  /** The best matches fill all of the rows in view but two; the files come after them, and the rest is reached by scrolling. */
  const SPARE_ROWS = 2;
  /** The longest text the box takes. A pasted page is no search, and every row is worked out again for each change of the text. */
  const MAX_TEXT = 1000;

  /** The pane of this showing, which Search keeps until it is put away: the theme or a setting that changes meanwhile is for the next showing. */
  let pane = $state.raw<Pane>({ scheme: 'dark', material: 'frosted', step: 'standard' });
  let backdrop = $state<string | null>(null);
  /** The strip that the dock keeps for itself, from the corner of this window, as the core told it when this showing began (null: none, or not told). */
  let dock = $state.raw<Rect | null>(null);
  let visible = $state(false);
  /** It has been put away, and fades. */
  let leaving = $state(false);
  /** The glass is drawn by the sheet of liquid glass and not by the box (`Liquid.svelte`). */
  const liquid = $derived(drawsLiquid(pane, backdrop));
  /** The sheet, to ask it whether its lens is there before the window is shown. */
  let sheet = $state<ReturnType<typeof Liquid>>();
  let query = $state('');
  /** What Search is used to open, as the core told it when this showing began: empty while learning is off. */
  let used = $state.raw<UsedEntry[]>([]);
  /**
   * What was chosen with the keys or the pointer, by the row's key and for the text it was chosen for (`lib/search/selection.ts`).
   * Never a position: file rows arrive after the text and stand in front of the web row, and a position would then name another row.
   */
  let pick = $state.raw<Pick | null>(null);
  let apps = $state.raw<AppEntry[]>([]);
  /** The files for the text in the box, and which request is the newest (`lib/search/files.ts`). */
  let feed = $state.raw<FileFeed>(newFeed());
  /** The file row that Enter could not open, and the words that say why; they stand in place of its kind. */
  let trouble = $state<{ key: string; words: StringKey } | null>(null);
  let copied = $state(false);
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLDivElement>();
  /** Closes Search a moment after "Copied"; kept so that a new showing can cancel it. */
  let copyTimer: ReturnType<typeof setTimeout> | undefined;
  /** The index of WowOS's own settings, once text of three characters asked for it, and what `get_info` says that decides which of its rows there are. */
  let finder = $state.raw<OwnFinder | null>(null);
  let about = $state.raw<AppInfo | null>(null);
  /** The index was asked for already (it is asked for once, however much more is typed while it comes). */
  let indexAsked = false;
  /** The pause in typing after which files are asked for. */
  let askTimer: ReturnType<typeof setTimeout> | undefined;
  /** The key of the file row being opened, so that a second Enter on it is not a second request. */
  let opening: string | null = null;
  /** Where the pointer was last seen, over a row or not; see `pointerMoved`. */
  let lastPointer: { x: number; y: number } | null = null;
  /** Quick Preview of the chosen file, in a window of its own over this one. */
  const look = new Look();
  /** The look at the chosen file, for the pane beside the list (`lib/search/peek.svelte.ts`). */
  const peeker = new Peeker((set, row) => bridge().invoke<Peek>('peek_file', { set, row }));
  /** What stood in the list, and which rows have moved since; see `shifted`. */
  let stood: string[] = [];
  let shift: Shift = { from: 0, at: -Infinity };
  /** What the hidden status line says; see `say` and the effect below. */
  let status = $state('');
  const say = createAnnouncer((text) => (status = text));

  const s = $derived(shell.s);
  // Numbers are read the way Windows' regional format writes them, which is what the numeric keypad's
  // decimal key follows; the browser's own language (the display language) is the fallback.
  const locale = $derived(localeFor(s?.appearance.region));
  /** A core that does not send the setting yet is taken to have it on, which is its default. */
  const filesOn = $derived(s?.settings.search.files !== false);
  /** How Search looks, by the settings of its page: a word that a core does not send yet is the usual one. */
  const sizeWord = $derived(s?.settings.search.size ?? 'usual');
  const size = $derived(SIZES[sizeWord] ?? SIZES.usual);
  const type = $derived(TYPE[sizeWord] ?? TYPE.usual);
  const rowsInView = $derived(Math.max(6, Math.min(12, s?.settings.search.rows ?? 10)));
  const beside = $derived(s?.settings.search.look === 'preview');
  /** Learning is on: what is run is told to the core, and the core told Search what it knows (`used`). Never anything that was typed. */
  const learning = $derived(s?.settings.search.learn === true);
  /** Before anything is typed, what is opened often: only while learning is on, since only then there is anything to show. */
  const often = $derived(learning && s?.settings.search.start === 'often');
  const parts = $derived.by(() => {
    if (!s) return { head: [], files: [], tail: [] };
    const search = s.settings.search;
    const context: SearchContext = {
      apps,
      dock: s.dock,
      engine: search.webEngine,
      address: search.webAddress,
      theme: s.appearance.theme,
      locale,
      status: s.status,
      files: filesOn ? feed.rows : [],
      fileSet: feed.set,
      kinds: { windows: search.windows, pages: search.pages, actions: search.actions, answers: search.answers, web: search.web },
      used: learning ? used : [],
      often,
      drawn: s.settings.wallpaper.source === 'drawn',
      taskbar: taskbarWay(s, about),
      settings: finder ? finder(query, s, about) : [],
    };
    return searchParts(query, context, rowsInView - SPARE_ROWS);
  });
  const results = $derived([...parts.head, ...parts.files, ...parts.tail]);
  /** Something was typed and nothing answers it (the web row is off): the box keeps a place under the field for the one line that says so. */
  const bare = $derived(query.trim() !== '' && results.length === 0);
  /** An answer about files is still to come: the line is not said yet, so that it never stands over rows that are about to arrive. The place stays, and the box does not jump. */
  const waiting = $derived(awaiting(feed, query, filesOn));
  /** What is on show is the list of what is opened often, which has a heading of its own and no choice made. */
  const oftenShown = $derived(query.trim() === '' && parts.head.length > 0);
  /** Where the file rows stand, or would stand: after the rows that matched, before a guessed address and the web row. */
  const filesAt = $derived(parts.head.length);
  /** The one quiet line that says why there are no file rows, when the core said so. */
  const noteWords = $derived(filesOn && parts.files.length === 0 && query.trim() !== '' && feed.note ? t(noteKey(feed.note)!) : '');
  /** The line of words that stands between the rows, if there is one, for the height of the list. */
  const line = $derived.by((): ListLine | null => {
    if (oftenShown) return { over: 0, height: lineHeight('heading', type.aside) };
    if (parts.files.length > 0) return { over: filesAt, height: lineHeight('heading', type.aside) };
    return noteWords !== '' && filesAt < results.length ? { over: filesAt, height: lineHeight('note', type.aside) } : null;
  });
  /** How high the list is: whole rows, and as many as fit above the end of the window and above the dock, when the box would otherwise cover it. */
  const listHigh = $derived(listHeight({ rows: rowsInView, row: size.row, field: size.field, windowHeight: innerHeight.current ?? null, dockTop: dockTopOf(dock) }, line));
  /** What stands in the list from top to bottom, with the line over the files or in their place. */
  const standing = $derived(stands(results, parts.files.length > 0 || noteWords !== '' ? filesAt : -1));
  /** The position of the chosen row, worked out from its key every time the list is read. -1 for an empty list, and for a list where nothing is chosen yet. */
  const chosen = $derived(chosenIndex(results, pick, query));
  /** What the pane beside the list says of the chosen row. A look that is for another row is not used for this one. */
  const view = $derived.by(() => {
    const row = beside ? results[chosen] : undefined;
    return row ? viewOf(row, peeker.at === row.key ? peeker.look : { is: 'none' }, s?.dock ?? [], locale) : null;
  });
  /** Search opens on the display in use, so the pixel ratio may be another one each time. */
  const iconSize = $derived(Math.round(type.picture * (pixelRatio.current || 1)));
  /**
   * "5 results. Best match: Notes", in the words the best match is drawn with: the row Enter takes before any key is
   * pressed, which is never a file. Nothing until something is typed. The line about the file search follows.
   */
  const summary = $derived.by(() => {
    if (query.trim() === '') return oftenShown ? t(results.length === 1 ? 'search.often.count.one' : 'search.often.count', { count: results.length }) : '';
    const best = results.find((row) => row.key === defaultKey(results, query));
    const count = matchesText(results.length, best ? spokenOf(best) : undefined, searchWords);
    return noteWords === '' ? count : `${count}. ${noteWords}`;
  });

  function loadApps() {
    void bridge()
      .invoke<AppEntry[]>('list_apps')
      .then((found) => (apps = found))
      .catch((error: unknown) => console.warn('list_apps', error));
  }

  /** Sends a request for files. A refusal of the command itself is only logged: the rows are then simply not there, and none is awaited. */
  function send(request: { ask: number; query: string }) {
    bridge()
      .invoke('find_files', { ask: request.ask, query: request.query })
      .catch((error: unknown) => {
        console.warn('find_files', error);
        feed = refused(feed, request.ask);
      });
  }

  /** Asks for the files of the text in the box, if there is a reason to. */
  function askNow() {
    const next = due(feed, query, filesOn);
    if (!next) return;
    feed = next.feed;
    send(next);
  }

  /**
   * Enter, Ctrl+Enter or a click on a file row. The core is given the set and the row, never a path, and decides what is done
   * (a program is shown in its folder, not started). It closes Search itself when it opened something, as for an address.
   */
  async function openFile(result: Result, how: { set: number; row: number }, reveal: boolean) {
    if (opening === result.key) return;
    opening = result.key;
    try {
      await bridge().invoke<OpenedFile>('open_file', reveal ? { set: how.set, row: how.row, reveal: true } : { set: how.set, row: how.row });
    } catch (error) {
      // An answer that comes after the rows were replaced or cleared says nothing about the rows on screen now.
      if (feed.set !== how.set) return;
      const why = openProblem(error);
      if (why === 'stale') {
        // The core keeps only its newest list, and this one is not it: ask again for the text in the box.
        feed = typed(feed);
        askNow();
      } else if (why === 'off') {
        feed = typed(feed);
      } else {
        const words: StringKey = why === 'gone' ? 'search.files.gone' : 'search.files.failed';
        trouble = { key: result.key, words };
        // Said at once and not after the typing pause: it answers something the person just did.
        say.now(t(words));
        // Search stays, so the next key belongs to its field.
        input?.focus();
      }
    } finally {
      if (opening === result.key) opening = null;
    }
  }

  /**
   * Tells the core that this row was run, when it is something that may be learned and learning is on: the row's own key (an app, a place of the dock, a
   * page of Windows Settings, a few actions), and never a file, a window, a sum or what was typed. Before the row is run: running it takes the keyboard elsewhere.
   */
  function learn(result: Result) {
    const what = learning ? whatOf(result) : null;
    if (what !== null) bridge().invoke('note_used', { what }).catch((error: unknown) => console.warn('note_used', error));
  }

  async function run(result: Result | undefined, reveal = false) {
    if (!result) return;
    const b = bridge();
    const how = result.run;
    learn(result);
    try {
      // Opening an app, a window or an address takes the keyboard elsewhere, and the core closes
      // Search as part of doing so. The others leave it to us.
      if (how.do === 'file') await openFile(result, how, reveal);
      else if (how.do === 'app') await b.invoke('activate_app', { id: how.id });
      else if (how.do === 'window') await b.invoke('activate_window', { id: how.id });
      else if (how.do === 'uri') await b.invoke('open_uri', { uri: how.uri });
      else if (how.do === 'action') {
        // These take Search's place by themselves, and Settings at a row of its own (`settings:dock.size`) does too.
        if (how.id !== 'open-settings' && how.id !== 'open-grid' && !how.id.startsWith('settings:')) dismiss();
        await b.invoke('run_action', { id: how.id });
      } else if (how.do === 'item') {
        // The dock's places and the commands below do not close Search themselves, so it is closed first, which hands the keyboard back.
        dismiss();
        await b.invoke('open_item', { id: how.id });
      } else if (how.do === 'app-command') {
        dismiss();
        if (how.command === 'quit') await b.invoke('quit_app', { id: how.id, force: false });
        else if (how.command === 'hide') await b.invoke('hide_app', { id: how.id });
        else await b.invoke('pin_app', { id: how.id, pinned: how.command === 'pin' });
      } else if (how.do === 'status') {
        dismiss();
        if (how.command === 'toggle-mute') await b.invoke('toggle_mute');
        else await b.invoke('media_control', { action: how.command.slice('media-'.length) });
      } else if (how.do === 'awake') {
        dismiss();
        await b.invoke('keep_awake', { on: how.on });
      } else if (how.do === 'radio') {
        dismiss();
        try {
          await b.invoke('set_radio', { radio: how.radio, on: how.on });
        } catch (error) {
          // Search is gone by now and cannot say it, so the page of Windows opens where the person can do something about it.
          const note = refusedNote(how.radio, how.on, error);
          if (note) await b.invoke('run_action', { id: note.action });
        }
      } else {
        await navigator.clipboard.writeText(how.text);
        copied = true;
        // Said at once and not after the typing pause. The window closes soon, so a screen reader may be cut off.
        say.now(t('search.copied'));
        clearTimeout(copyTimer);
        copyTimer = setTimeout(dismiss, 420);
      }
    } catch (error) {
      console.warn('search result failed', error);
    }
  }

  /** Shows the chosen file large, or puts that away. With another row chosen it is the first file, which is what the person means. */
  function preview() {
    if (look.open) return look.close();
    const file = results[chosen]?.kind === 'file' ? results[chosen] : parts.files[0];
    if (file?.run.do !== 'file') return;
    pick = point(results, results.indexOf(file), query) ?? pick;
    look.start(titleOf(file), file.run.set, file.run.row);
  }

  /**
   * A click on a row. One that comes right after the row came to stand there was meant for what stood there before: it only
   * chooses the row, and the next one runs it.
   */
  function onClick(e: MouseEvent, result: Result, i: number) {
    if (meant(i, shift, e.timeStamp)) {
      keepSecondClick(e);
      void run(result);
    } else {
      pick = point(results, i, query) ?? pick;
    }
  }

  function onKey(e: KeyboardEvent) {
    // A key that belongs to an input method composing text is not a command (Enter commits the text).
    if (composing(e)) return;
    if (e.key === 'ArrowDown' || (e.key === 'Tab' && !e.shiftKey)) {
      e.preventDefault();
      pick = step(results, pick, query, 1) ?? pick;
    } else if (e.key === 'ArrowUp' || (e.key === 'Tab' && e.shiftKey)) {
      e.preventDefault();
      pick = step(results, pick, query, -1) ?? pick;
    } else if (e.key === 'Enter') {
      e.preventDefault();
      // Ctrl with Enter shows a file in its folder instead of opening it; for every other row it is Enter.
      void run(results[chosen], e.ctrlKey);
    } else if (e.key === ' ' && e.ctrlKey && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      if (!e.repeat) preview();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      // What is in front goes first: the preview, then what was typed, then Search.
      if (look.open) look.close();
      else if (query !== '') query = '';
      else dismiss();
    }
  }

  // A new text starts again from the top (the choice is bound to its text, see `chosenKey`), and the files and the
  // trouble of the old text are gone at once, so that no row for an older text is ever on screen. Files are asked
  // for once typing has paused.
  $effect(() => {
    void query;
    untrack(() => {
      copied = false;
      trouble = null;
      feed = typed(feed);
    });
    clearTimeout(askTimer);
    if (shouldAsk(query, true)) askTimer = setTimeout(askNow, ASK_DELAY);
  });

  // The choice is kept as it is while its row is in the list. When its row is gone it goes back to the default and stays
  // there, so that a row that comes back does not take it again.
  $effect.pre(() => {
    const kept = untrack(() => pick);
    const next = settle(results, kept, query);
    if (next !== kept) pick = next;
  });

  // The preview goes along with the choice, and goes when that is not a file any more.
  $effect(() => {
    if (!look.open) return;
    const run = results[chosen]?.run;
    if (run?.do === 'file') look.follow(run.set, run.row);
    else look.close();
  });

  // The look at a file follows the chosen row while the pane is there; a row that is no file, or no pane, has none. Asked for only once the choice has rested.
  $effect(() => {
    const row = beside ? results[chosen] : undefined;
    const how = row?.run;
    const next = row && how?.do === 'file' ? { key: row.key, set: how.set, row: how.row } : null;
    untrack(() => peeker.follow(next));
  });

  // The index of WowOS's own settings is loaded the first time that three characters are typed, and the rows follow when it is there: nothing waits for it.
  $effect(() => {
    if (indexAsked || query.trim().length < LEAST_TEXT) return;
    indexAsked = true;
    untrack(() => {
      void loadFinder().then((found) => (finder = found)).catch((error: unknown) => console.warn('settings index', error));
      askInfo();
    });
  });

  /** How things stand with the core, for the rows that depend on it: asked for with the index, and again whenever the core says that something changed. */
  function askInfo() {
    void bridge().invoke<AppInfo>('get_info').then((info) => (about = info)).catch((error: unknown) => console.warn('get_info', error));
  }

  // The setting was switched off while Search was up: what was found is not shown any more, and what is in flight is not taken.
  $effect(() => {
    if (!filesOn) untrack(() => (feed = reset(feed)));
  });

  // A moment after typing stops, say how many results there are and which one Enter would take. The arrow
  // keys are announced by the list itself (aria-activedescendant), so they are not repeated here. `summary`
  // is a string, so this runs only when what is said changes.
  $effect(() => {
    if (summary === '') say.now('');
    else say.later(summary);
  });

  // Which rows have just moved, for a click that was on its way when they did. After the list is drawn.
  $effect(() => {
    shift = shifted(stood, standing, shift, performance.now());
    stood = standing;
  });

  // Keep the chosen row in view when the list is longer than its box.
  $effect(() => {
    if (chosen >= 0) list?.querySelector(`[data-row="${chosen}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  onMount(() => {
    // The lenses of liquid glass are made ahead in idle moments, so that the first Search does not make them.
    if (s?.settings.appearance.material === 'liquid') {
      prewarm([['panel', 18]]);
    }
    loadApps();
    const b = bridge();
    const stops = [
      connectOverlay({
        prepare(info) {
          pane = paneOf(info);
          backdrop = info.backdrop;
          dock = info.dock ?? null;
          used = info.used ?? [];
          visible = false;
          leaving = false;
          query = '';
          copied = false;
          pick = null;
          trouble = null;
          opening = null;
          lastPointer = null;
          // Nothing from the last showing may close this one, or be said again; and an answer about files that is still on
          // its way for the last showing must not be taken (it takes the next number), while this one may ask afresh.
          clearTimeout(copyTimer);
          clearTimeout(askTimer);
          feed = reset(feed);
          peeker.clear();
          say.now('');
          loadApps();
        },
        // Liquid glass is shown with its lens, or without it after 100 ms, and then stays without it.
        async drawn() {
          if (liquid) await sheet?.ready(100);
        },
        reveal() {
          visible = true;
          input?.focus();
        },
        leave() {
          leaving = true;
          // It goes as it was left: no more files are asked for, none are taken any more (below), and nothing is said.
          clearTimeout(copyTimer);
          clearTimeout(askTimer);
          say.cancel();
        },
        hide() {
          visible = false;
          leaving = false;
          clearTimeout(copyTimer);
          clearTimeout(askTimer);
          feed = reset(feed);
          peeker.clear();
          say.cancel();
        },
      }),
      b.listen('apps://changed', loadApps),
      b.listen('info://changed', () => indexAsked && askInfo()),
      // What the core found, for the request that is still the newest and the text that is still in the box; anything else is dropped.
      b.listen<unknown>('search://files', (payload) => {
        if (!leaving) feed = answered(feed, payload, query);
      }),
      look.connect(),
    ];
    return () => {
      clearTimeout(copyTimer);
      clearTimeout(askTimer);
      peeker.clear();
      say.cancel();
      stops.forEach((stop) => void stop.then((off) => off()));
    };
  });
</script>

<!-- Whenever this page has the keyboard, the field has it: also when it comes back from the preview, where a click had taken it. -->
<svelte:window onfocus={() => input?.focus()} />

<!-- The window is larger than the box. Anything outside the box is "elsewhere". Where the pointer is is noted for all of it,
     after a row has had the event: a row that comes under a pointer at rest is then not taken for one it moved to. -->
<div
  class="room"
  role="presentation"
  onpointerdown={(e) => e.target === e.currentTarget && dismiss()}
  onpointermove={(e) => (lastPointer = { x: e.clientX, y: e.clientY })}
>
  <div
    class={['box', { visible, leaving, plain: backdrop === null, liquid }]}
    inert={leaving}
    data-scheme={pane.scheme}
    data-material={pane.material}
    data-glass={pane.step}
    data-size={sizeWord}
    style={paneStyleText(pane)}
    style:--pad="{PAD}px"
    style:--field="{size.field}px"
    style:--row="{size.row}px"
    style:--list="{listHigh}px"
    style:--beside="{PANE_WIDTH}px"
    style:--input="{type.input}px"
    style:--title="{type.title}px"
    style:--aside="{type.aside}px"
    style:--kind="{type.kind}px"
    style:--sum="{type.sum}px"
    style:--picture="{type.picture}px"
    style:--symbol="{type.symbol}px"
    style:--backdrop={liquid ? undefined : backdrop ? `url("${backdrop}")` : 'none'}
  >
    <!-- The picture is that of the whole window, and the box stands in the same place in it. The field and the list are one sheet, whatever the list is
         long: the sheet follows the box. -->
    <Liquid {pane} surface="panel" image={backdrop} frame at={{ x: PAD, y: PAD }} bind:this={sheet} />
    <div class="field">
      {#if liquid}<span class="well" {@attach piece()}></span>{/if}
      <Glyph name="search" size={type.mark} />
      <!-- svelte-ignore a11y_autofocus -->
      <input
        bind:this={input}
        bind:value={query}
        onkeydown={onKey}
        type="text"
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={results.length > 0}
        aria-controls={results.length > 0 ? 'results' : undefined}
        aria-activedescendant={results[chosen] ? `result-${chosen}` : undefined}
        aria-label={t('search.placeholder')}
        placeholder={t('search.placeholder')}
        maxlength={MAX_TEXT}
        spellcheck="false"
        autocomplete="off"
        autocapitalize="off"
      />
    </div>
    <!-- Always on the page: a live region has to exist before its text changes. -->
    <div class="sr-only" role="status">{status}</div>
    <div class="sr-only" role="status">{look.said}</div>

    {#if results.length > 0}
      <div class={['body', { preview: beside }]}>
        <div class="results" id="results" role="listbox" aria-label={t('search.results')} bind:this={list}>
          {#each results as result, i (result.key)}
            <!-- None of these is an option, and none is in the accessibility tree: each file option says its own kind, and the
                 line about the file search, and the one over what is opened often, are said by the status line. -->
            {#if i === 0 && oftenShown}
              <div class="heading" aria-hidden="true">{t('search.often.heading')}</div>
            {/if}
            {#if i === filesAt && parts.files.length > 0}
              <div class="heading" aria-hidden="true">{t('search.files.heading')}</div>
            {:else if i === filesAt && noteWords !== ''}
              <div class="note" aria-hidden="true">{noteWords}</div>
            {/if}
            <div
              class={['row', { chosen: i === chosen, file: result.kind === 'file' }]}
              data-chosen={liquid && i === chosen ? '' : undefined}
              id="result-{i}"
              data-row={i}
              role="option"
              tabindex="-1"
              aria-selected={i === chosen}
              aria-label={result.kind === 'file' ? spokenOf(result) : undefined}
              aria-keyshortcuts={result.file ? (canReveal(result.file) ? 'Control+Enter Control+Space' : 'Control+Space') : undefined}
              title={result.file ? plain(result.file.path) : undefined}
              onpointermove={(e) => {
                // Only a pointer that really moved chooses a row: see `pointerMoved`. Beside a preview it chooses none: a nudge of the
                // mouse would take that away, or put another file into it.
                if (!look.open && pointerMoved(lastPointer, e.clientX, e.clientY)) pick = point(results, i, query) ?? pick;
              }}
              onmousedown={(e) => {
                // A press on a row must not take the keyboard from the field.
                e.preventDefault();
              }}
              onclick={(e) => onClick(e, result, i)}
              onkeydown={onKey}
            >
              <span class="picture">
                {#if result.icon !== undefined}
                  <img src={bridge().iconUrl(result.icon, iconSize)} alt="" draggable="false" />
                {:else if result.glyph}
                  <span class={['symbol', result.kind]}><Glyph name={result.glyph} size={Math.round(type.symbol * 0.615)} /></span>
                {/if}
              </span>
              <span class={['text', { stacked: result.kind === 'file' }]}>
                {#if result.kind === 'file' && result.file}
                  <!-- A file's name and folder come from outside, so each is isolated: nothing in them can turn the text around it. -->
                  <span class="title" dir="auto"><bdi>{titleOf(result)}</bdi></span>
                  <span class="where">
                    <span class="place" dir="auto"><bdi>{plain(result.file.place)}</bdi></span>
                    {#if dayText(result.file.modified, locale) !== ''}<span class="when">{dayText(result.file.modified, locale)}</span>{/if}
                  </span>
                {:else if isConversion(result)}
                  <!-- How the question was read comes first ("90 min"), so that a wrong reading can be caught. -->
                  <span class="detail">{result.detail}</span>
                  <span class="title sum tabular">= {result.title}</span>
                {:else if result.kind === 'sum'}
                  <span class="title sum tabular">= {result.title}</span>
                {:else}
                  <!-- Window titles and app names come from other programs: dir="auto" puts their ends on the right side. -->
                  <span class="title" dir="auto">{titleOf(result)}</span>
                  {#if result.detail && result.kind === 'window'}
                    <span class="detail" dir="auto">{result.detail}</span>
                  {/if}
                {/if}
              </span>
              <span class="kind">
                {#if trouble && trouble.key === result.key}
                  {t(trouble.words)}
                {:else if result.kind === 'file' && result.file}
                  <!-- What Enter does is in the row's own kind ("Folder", "Show in folder"); for a file that it opens, the way to show it in its folder. -->
                  {#if i === chosen && canReveal(result.file)}<span class="hint">{t('search.files.revealHint')}</span>{/if}
                  <bdi>{kindWords(result.file)}</bdi>
                {:else if result.kind === 'sum'}
                  {copied ? t('search.copied') : i === chosen ? t('search.copyHint') : t(kindKey(result))}
                {:else if result.kind === 'web' && result.detail}
                  {result.detail}
                {:else}
                  {t(kindKey(result))}
                {/if}
              </span>
              {#if i === chosen && result.kind === 'file'}
                <!-- For the mouse. What it does is one of the row's keys, and an option of a list has no controls of its own. -->
                <button
                  class="eye"
                  tabindex="-1"
                  aria-hidden="true"
                  title={t('search.files.preview')}
                  onclick={(e) => {
                    e.stopPropagation();
                    // The second click of a double click would put it away again.
                    if (e.detail < 2) preview();
                  }}
                >
                  <Glyph name="eye" size={17} />
                </button>
              {/if}
            </div>
          {/each}
        </div>
        {#if beside}
          {#if view}
            <Beside {view} ratio={pixelRatio.current || 1} />
          {:else}
            <div class="blank">{t('search.pane.empty')}</div>
          {/if}
        {/if}
      </div>
    {:else if bare}
      <!-- The status line says it already, to a screen reader. -->
      <div class="none" aria-hidden="true">
        {#if !waiting}
          {t('search.empty')}
          {#if noteWords !== ''}<span class="why">{noteWords}</span>{/if}
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .room {
    position: absolute;
    inset: 0;
  }

  .box {
    position: absolute;
    left: var(--pad);
    top: var(--pad);
    right: var(--pad);
    border-radius: 18px;
    color: var(--fg);
    /* The picture covers the whole window, so it is moved back by the room around the box. */
    background-image: linear-gradient(var(--panel-tint), var(--panel-tint)), var(--backdrop);
    background-size:
      auto,
      calc(100% + var(--pad) * 2) calc(100vh);
    background-position:
      0 0,
      calc(var(--pad) * -1) calc(var(--pad) * -1);
    background-repeat: no-repeat;
    box-shadow:
      inset 0 0 0 0.5px var(--glass-edge),
      var(--shadow-panel);
    opacity: 0;
    transform: scale(0.98) translateY(-4px);
    transform-origin: 50% 0;
  }
  .box.plain {
    background: var(--panel-solid);
  }
  .box.visible {
    opacity: 1;
    transform: none;
    transition:
      opacity 0.09s linear,
      transform 0.2s var(--ease-out);
  }
  /* Liquid glass: the sheet draws the picture (that of the whole window, cut to the box), the tint, the light on the rim and the lift. The box grows out
     of the middle of its top edge, from .86 of its size, in the 200 ms that it takes today. Frosted glass appears as it always did. */
  @media not (forced-colors: active) {
    .box.liquid {
      isolation: isolate;
      background: none;
      box-shadow: none;
      transform: scale(var(--grow-from));
    }
    .box.liquid.visible {
      transform: none;
      transition:
        opacity 0.09s linear,
        transform 0.2s var(--grow-ease);
    }
  }
  /* Put away: it fades where it stands, and its window goes when that is over (`goodbye.rs`). */
  .box.visible.leaving,
  .box.liquid.visible.leaving {
    opacity: 0;
    transform: scale(0.985);
    transition:
      opacity 0.1s linear,
      transform 0.1s var(--ease-press);
  }

  .field {
    display: flex;
    align-items: center;
    gap: 12px;
    height: var(--field);
    padding: 0 18px;
    color: var(--fg-dim);
  }
  /* The field is a piece of glass inside the sheet, behind its text and its symbol, which stay where they were. */
  .box.liquid .field {
    position: relative;
  }
  .well {
    position: absolute;
    z-index: -1;
    inset: calc((var(--field) - 40px) / 2) 10px;
    border-radius: 12px;
    background: var(--tile);
    pointer-events: none;
  }
  /* The symbol is a mark: its ring is on where the glass is liquid, or frosted and clear or thin. */
  :global([data-material='liquid']) .field :global(svg),
  :global([data-glass='clear']) .field :global(svg),
  :global([data-glass='thin']) .field :global(svg) {
    filter: drop-shadow(0 0 0.5px var(--mark-ring));
  }
  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    outline: 0;
    padding: 0;
    background: none;
    color: var(--fg);
    font: 400 var(--input) / 1 var(--font-display);
    letter-spacing: -0.01em;
    caret-color: var(--accent);
    user-select: text;
  }
  input::placeholder {
    color: var(--fg-dim);
  }

  .results {
    /* On a display with little room the window ends at its bottom edge, and the dock may lie in the way: the field and the room for the shadow stay, the list
       gives way, by whole rows (`rowsShown`). The window's own height is the last word, should the page not have heard of a resize yet. */
    max-height: min(var(--list), calc(100vh - var(--field) - var(--pad) * 2));
    overflow-y: auto;
    padding: 6px;
    border-top: 0.5px solid var(--separator);
    scrollbar-width: none;
    /* The rows ask how wide the list is: see `.hint`. */
    container-type: inline-size;
  }
  /* On liquid glass the field is a piece with a rim of its own, which parts the two: a line below it would be a second one. It keeps its place, so that
     nothing below moves. */
  .box.liquid .results {
    border-top-color: transparent;
  }

  /* Nothing answers what was typed (the web row is off): one quiet line in the place of the list, which has the line over it that the list has. */
  .none {
    box-sizing: border-box;
    display: grid;
    align-content: start;
    gap: 3px;
    min-height: calc(var(--title) * 1.3 + 34px);
    padding: 16px 18px 18px;
    border-top: 0.5px solid var(--separator);
    font-size: var(--title);
    line-height: 1.3;
    text-align: center;
    color: var(--fg-dim);
    user-select: none;
  }
  .box.liquid .none {
    border-top-color: transparent;
  }
  .why {
    font-size: var(--aside);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 11px;
    height: var(--row);
    padding: 0 10px 0 8px;
    border-radius: 10px;
    outline: 0;
  }
  .row.chosen {
    background: var(--accent);
    color: var(--accent-fg);
  }

  .picture {
    flex: none;
    width: var(--picture);
    height: var(--picture);
    display: grid;
    place-items: center;
  }
  .picture img {
    width: var(--picture);
    height: var(--picture);
  }
  .symbol {
    width: var(--symbol);
    height: var(--symbol);
    display: grid;
    place-items: center;
    border-radius: 7px;
    color: #fff;
    background: linear-gradient(#8e98ab, #646d80);
  }
  .symbol.setting {
    background: linear-gradient(#9aa3b4, #5f6879);
  }
  .symbol.action {
    background: linear-gradient(#6d8cf5, #3f5fd6);
  }
  .symbol.sum {
    background: linear-gradient(#ffb04a, #f0822d);
  }
  .symbol.web {
    background: linear-gradient(#4cc3ee, #2a8fd8);
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: 9px;
  }
  .title {
    min-width: 0;
    overflow-x: clip;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: var(--title);
  }
  .title.sum {
    font: 500 var(--sum) / 1 var(--font-display);
  }
  .detail {
    flex: none;
    max-width: 40%;
    min-width: 0;
    overflow-x: clip;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: var(--aside);
    color: var(--fg-dim);
  }
  .kind {
    flex: none;
    font-size: var(--kind);
    color: var(--fg-dim);
  }
  /* What Ctrl+Enter does takes the place of the kind of the chosen file. In a narrow list, beside the pane on a display with large text, it would take the room
     of the name as well, which is what a person chooses by: the kind stays there. */
  .hint + bdi {
    display: none;
  }
  @container (max-width: 520px) {
    .hint {
      display: none;
    }
    .hint + bdi {
      display: inline;
    }
  }
  .row.chosen .detail,
  .row.chosen .kind,
  .row.chosen .where {
    color: var(--accent-fg);
  }
  .eye {
    flex: none;
    width: 30px;
    height: 26px;
    margin-left: -5px;
    display: grid;
    place-items: center;
    border-radius: 7px;
  }
  .eye:hover {
    background: color-mix(in srgb, currentColor 20%, transparent);
  }
  .eye:active {
    background: color-mix(in srgb, currentColor 32%, transparent);
  }

  /* A file or folder: its name, and under it the folder it is in and the day it changed. */
  .text.stacked {
    flex-direction: column;
    align-items: stretch;
    gap: 1px;
  }
  .text.stacked .title {
    line-height: 1.25;
  }
  .where {
    display: flex;
    gap: 8px;
    min-width: 0;
    overflow-x: clip;
    white-space: nowrap;
    font-size: var(--kind);
    line-height: 1.25;
    color: var(--fg-dim);
  }
  .place {
    min-width: 0;
    overflow-x: clip;
    text-overflow: ellipsis;
  }
  .when {
    flex: none;
  }

  /* The small label over the file rows, and the one quiet line that stands there when the file search could not answer.
     Neither is a row: the pointer goes through them and they cannot be chosen. */
  .heading,
  .note {
    padding: 8px 10px 3px;
    font-size: calc(var(--aside) - 1px);
    line-height: 1.3;
    color: var(--fg-dim);
    pointer-events: none;
    user-select: none;
  }
  .heading {
    font-weight: 600;
    letter-spacing: 0.02em;
  }
  .note {
    padding-bottom: 6px;
    font-size: var(--aside);
  }

  /* With the preview the list has a column of its own and the pane another, as high as the list can be: the box does not change its height as the
     rows change. The line under the field runs across both. */
  .body.preview {
    display: grid;
    grid-template-columns: minmax(0, 1fr) var(--beside);
    height: min(var(--list), calc(100vh - var(--field) - var(--pad) * 2));
    border-top: 0.5px solid var(--separator);
  }
  .box.liquid .body.preview {
    border-top-color: transparent;
  }
  .body.preview .results {
    height: 100%;
    max-height: none;
    border-top: 0;
  }
  .blank {
    display: grid;
    place-items: center;
    padding: 0 28px;
    border-left: 0.5px solid var(--separator);
    font-size: var(--aside);
    line-height: 1.35;
    text-align: center;
    color: var(--fg-dim);
    user-select: none;
  }

  /* Windows contrast themes: the engine drops pictures, tints and shadows, so what marks the box, the chosen
     row and the symbols is drawn with system colours and outlines. */
  @media (forced-colors: active) {
    .box,
    .box.plain {
      background-image: none;
      background-color: Canvas;
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
    .row.chosen {
      forced-color-adjust: none;
      background: Highlight;
      color: HighlightText;
    }
    .row.chosen .detail,
    .row.chosen .kind,
    .row.chosen .where {
      color: HighlightText;
    }
    .eye:hover {
      outline: 1px solid HighlightText;
      outline-offset: -1px;
    }
    .text.stacked .title,
    .where {
      line-height: 1.4;
    }
    .symbol,
    .symbol.setting,
    .symbol.action,
    .symbol.sum,
    .symbol.web {
      background-image: none;
      background-color: ButtonFace;
      color: ButtonText;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
  }
</style>
