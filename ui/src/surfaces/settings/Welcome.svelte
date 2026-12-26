<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { fade } from 'svelte/transition';
  import { act } from '../../lib/settings/act';
  import { endTrial, session } from '../../lib/settings/change.svelte';
  import { welcomeKeyDoes } from '../../lib/settings/close';
  import { miniNow, miniOf } from '../../lib/settings/mini-of';
  import { here } from '../../lib/settings/places';
  import { LAST, STEPS, TITLES, after, before, stepFrom, tooSoon, waysOf, type Step, type WelcomeProps } from '../../lib/settings/welcome';
  import { t } from '../../lib/strings';
  import { still } from '../../lib/taste.svelte';
  import Glyph from '../../lib/ui/Glyph.svelte';
  import Mini from './art/Mini.svelte';
  import Cards from './parts/Cards.svelte';
  import Group from './parts/Group.svelte';
  import InPlace from './parts/InPlace.svelte';
  import Segments from './parts/Segments.svelte';
  import TaskbarNote from './parts/TaskbarNote.svelte';
  import Toggle from './parts/Toggle.svelte';

  // What a person sees of WowOS once, at the very first start: four quiet steps in the middle of the window, in place of its tabs and pages (the
  // frame, `Settings.svelte`, shows this and loads it only then). What is chosen takes effect at once, as everywhere in Settings, and nothing is
  // collected for the end: Skip, Done, Escape and closing the window are all an answer, and leave things as the person has them.
  //
  // The rows are the rows of the other pages (`Segments`, `Cards`, `Toggle` and `InPlace` of `parts/`, by the name of the setting): their words, their notes
  // and their values come from the places and the table, and this file writes none of them. What is its own is the frame of each step, the five
  // lines of the third (`lib/settings/welcome.ts` says which keys they show) and the footer.

  /** `onleave` is what Skip, Done and Escape do: the frame decides what that means (it closes the window, or goes back to the page that was open). */
  let { s, info, onleave }: WelcomeProps = $props();

  let step = $state<Step>(stepFrom(location.search));
  let heading = $state<HTMLElement>();
  let body = $state<HTMLElement>();
  /** The welcome has just opened and no step has been gone to: its heading has the keyboard, and shows no ring for it. */
  let opening = $state(true);
  /** When the step came that is shown (see `press`). */
  let came = performance.now();

  const ways = $derived(waysOf(s, info));
  /** The question of the taskbar's trial is up and to be seen, which it is in the last step: Escape then answers it (`welcomeKeyDoes`). */
  const asking = $derived(step === LAST && (info?.trialLeft ?? null) !== null);
  /** A step changes with a short fade and no more; with fewer animations nothing moves. */
  const fadeMs = $derived(still() ? 0 : 150);
  const themes = $derived([
    { value: 'light', text: t('settings.theme.light') },
    { value: 'dark', text: t('settings.theme.dark') },
  ]);

  // A screen reader starts reading where the keyboard is, and Tab goes on from there. The ring waits for the first step that is gone to: nobody has
  // touched a key yet.
  onMount(() => heading?.focus({ preventScroll: true }));

  /** To another step, from its top, with the keyboard on its heading, which says where the person is ("Step 2 of 4: Choose a look") to a screen reader. */
  async function go(to: Step) {
    // Back takes the question of the taskbar's trial off the screen: it gets the safe answer, as in `leave`.
    if (step === LAST) void endTrial();
    step = to;
    opening = false;
    came = performance.now();
    await tick();
    body?.scrollTo(0, 0);
    heading?.focus({ preventScroll: true });
  }

  /**
   * What Back, Continue and Done do when they are pressed: nothing while the step has only just come, so that a double click is one press. `clicks`
   * is which click in a row it is, as the browser counts them.
   */
  function press(what: () => void, clicks?: number) {
    if (!tooSoon(came, performance.now(), clicks)) what();
  }

  /**
   * Skip, Done and the keys that leave. A trial of the taskbar that nobody has answered gets the safe answer first, also one that is only being
   * started and has no question yet; with no trial this is nothing. A welcome shown again from About only makes room for the page that was open, so
   * the window, whose end would end the trial, stays.
   */
  function leave() {
    void endTrial();
    onleave();
  }

  /** What the filled button does, and Enter: Continue, and Done at the last step. */
  const onward = () => (step < LAST ? void go(after(step)) : leave());

  function onKeys(e: KeyboardEvent) {
    const onButton = e.target instanceof Element && e.target.closest('button') !== null;
    const does = welcomeKeyDoes(e, { onButton, asking });
    if (does === null) return;
    e.preventDefault();
    if (does === 'putBack') void endTrial();
    else if (does === 'on') press(onward);
    else leave();
  }
</script>

<svelte:window onkeydown={onKeys} />

{#snippet material(word: string)}<Mini {...miniOf('material', word, s.settings.appearance, s.appearance.theme)} />{/snippet}

<main class="welcome">
  <div class="body" bind:this={body}>
    <div class="step-box">
      {#if info?.saveFailed}<p class="problem" role="alert">{t('settings.saveFailed')}</p>{/if}
      {#if session.problem}<p class="problem" role="alert">{session.problem}</p>{/if}
      {#key step}
        <div class="step" in:fade={{ duration: fadeMs }}>
          <h1 tabindex="-1" class={{ opening }} bind:this={heading}>
            <span class="sr-only">{t('welcome.step', { step, total: STEPS.length })}</span>
            {t(TITLES[step])}
          </h1>

          {#if step === 1}
            <p class="lead">{t('welcome.what')}</p>
            <div class="desk" aria-hidden="true"><Mini {...miniNow(s.settings.appearance, s.appearance.theme)} /></div>
            <p class="way-back">{t('welcome.wayBack')}{#if info?.taskbar === 'hidden'}{' '}{t('welcome.wayBack.taskbar')}{/if}</p>
          {:else if step === 2}
            <p class="lead">{t('welcome.look.lead')}</p>
            <div class="rows">
              <Group>
                <!-- The theme is Windows' own, as on the page Appearance: a choice asks the core to switch it and writes no setting of ours. -->
                <Segments
                  at="windows.theme"
                  options={themes}
                  value={s.appearance.theme}
                  onpick={(theme) => theme !== s.appearance.theme && act('toggle-theme')}
                />
              </Group>
              <Group>
                <Cards at="appearance.material" across={2} picture={material} />
              </Group>
              <Group>
                <Segments at="appearance.appIcons" />
              </Group>
            </div>
          {:else if step === 3}
            <p class="lead">{t('welcome.places.lead')}</p>
            <ul class="ways" role="list">
              {#each ways as way (way.id)}
                <li class="way">
                  <span class="badge"><Glyph name={way.glyph} size={16} /></span>
                  <span class="words">
                    <span class="name">{t(way.name)}</span>
                    <span class="what">{t(way.what)}</span>
                  </span>
                  {#if way.keys.length > 0}
                    <span class="keys">
                      <span class="sr-only">{t('welcome.keys')}</span>
                      {#each way.keys as key, i (i)}<kbd>{key}</kbd>{/each}
                    </span>
                  {:else if way.where}
                    <span class="where">{t(way.where)}</span>
                  {/if}
                </li>
              {/each}
            </ul>
          {:else}
            <p class="lead">{t('welcome.home.lead')}</p>
            <div class="rows">
              <Group>
                <Toggle at="general.startAtLogin" />
                <Toggle at="overview.appSwitcher" />
              </Group>
              <!-- Last, because the question of its trial makes the row taller: nothing that can be pressed moves then. Leaving the welcome ends a
                   trial that nobody has answered (`leave`). -->
              {#if here('general.hideTaskbar', s, info)}
                <Group>
                  <Toggle at="general.hideTaskbar" describedby="taskbar-status" />
                </Group>
                <TaskbarNote {s} {info} />
              {:else if here('general.inPlace', s, info)}
                <Group>
                  <InPlace {info} status="taskbar-status" />
                </Group>
                <TaskbarNote {s} {info} />
              {/if}
            </div>
            <p class="way-back">{t('welcome.home.settings')}</p>
          {/if}
        </div>
      {/key}
    </div>
  </div>

  <footer>
    <div class="start">
      {#if step > 1}<button class="button quiet" onclick={(e) => press(() => void go(before(step)), e.detail)}>{t('welcome.back')}</button>{/if}
    </div>
    <!-- Only to be seen: the heading says where one is. -->
    <div class="dots" aria-hidden="true">
      {#each STEPS as n (n)}<span class={['dot', { on: n === step }]}></span>{/each}
    </div>
    <!-- Skip is not held back like the others: nothing else ever comes to stand in its place. -->
    <div class="end">
      {#if step < LAST}<button class="button quiet" onclick={leave}>{t('welcome.skip')}</button>{/if}
      <button class="button primary" onclick={(e) => press(onward, e.detail)}>{t(step < LAST ? 'welcome.continue' : 'welcome.done')}</button>
    </div>
  </footer>
</main>

<style>
  .welcome {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    /* A little of the accent at the top, which is all the decoration there is. */
    background: radial-gradient(90% 60% at 50% 0%, color-mix(in srgb, var(--accent) 9%, transparent), transparent 75%), var(--page);
  }
  /* The step is in the middle while there is room, and scrolls under the footer when there is not (a low window, a page zoomed in). What is
     cut at the foot fades out over the padding there, so that a card is never seen sliced off by a hard line. */
  .body {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    padding: 16px 40px 24px;
    overflow-y: auto;
    /* What Tab goes to is brought out from under that fade as well. */
    scroll-padding-bottom: 24px;
    scrollbar-width: thin;
    mask-image: linear-gradient(#000 calc(100% - 24px), transparent);
  }
  .step-box {
    width: min(100%, 540px);
    margin: auto;
  }
  .step {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    /* As tall as the second step, which is the fullest: the title of a step then stands where the title of the one before stood. */
    min-height: 510px;
  }
  h1 {
    /* It takes the keyboard when a step comes, so its ring is to stand a little clear of the title: the padding gives it room and the margin
       takes the room back, so that nothing moves. */
    margin: -2px -10px;
    padding: 2px 10px;
    border-radius: 8px;
    font: 600 30px/1.15 var(--font-display);
    letter-spacing: -0.012em;
  }
  h1.opening:focus-visible {
    outline: none;
  }
  .lead {
    max-width: 30em;
    margin: 8px 0 0;
    font-size: 15px;
    line-height: 1.5;
    color: var(--fg-dim);
    text-wrap: balance;
  }
  .way-back {
    max-width: 32em;
    margin: 24px 0 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--fg-dim);
    text-wrap: balance;
  }
  .problem {
    margin: 0 0 14px;
    padding: 9px 12px;
    border-radius: 8px;
    color: #fff;
    background: var(--danger);
    text-align: left;
  }

  /* The first step: the small desktop of the page Appearance, large, as the person has it. */
  .desk {
    width: min(100%, 400px);
    aspect-ratio: 10 / 7;
    margin-top: 32px;
    border-radius: 14px;
    overflow: hidden;
    box-shadow: 0 0 0 0.5px var(--card-edge), 0 18px 40px -14px rgb(0 0 0 / 0.4), 0 3px 10px rgb(0 0 0 / 0.12);
  }

  .rows {
    width: 100%;
    margin-top: 16px;
    text-align: left;
  }
  .rows :global(section) {
    margin-bottom: 8px;
  }
  .rows :global(section:last-child) {
    margin-bottom: 0;
  }

  /* The third step: five places, each with its symbol, its name, what it is for, and the key that opens it drawn as a key. */
  .ways {
    width: 100%;
    margin: 24px 0 0;
    padding: 0;
    list-style: none;
    text-align: left;
    border-radius: 12px;
    background: var(--card);
    box-shadow: 0 0 0 0.5px var(--card-edge);
  }
  .way {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 60px;
    padding: 10px 16px;
  }
  .way + .way {
    box-shadow: inset 0 0.5px 0 var(--separator);
  }
  /* The same tile as the badge of a tab of this window. */
  .badge {
    flex: none;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: 9px;
    color: #fff;
    background: linear-gradient(#8e98ab, #646d80);
  }
  .words {
    flex: 1 1 12em;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .name {
    font-size: 14px;
    font-weight: 600;
  }
  .what {
    font-size: 12.5px;
    line-height: 1.4;
    color: var(--fg-dim);
  }
  .keys {
    flex: none;
    display: flex;
    gap: 4px;
  }
  kbd {
    min-width: 26px;
    height: 26px;
    padding: 0 8px;
    display: inline-grid;
    place-items: center;
    border-radius: 7px;
    font: 600 12px/1 var(--font-text);
    color: var(--fg);
    background: var(--page);
    box-shadow:
      0 0 0 0.5px var(--separator),
      inset 0 -1.5px 0 var(--separator);
  }
  .where {
    flex: none;
    font-size: 12px;
    color: var(--fg-dim);
  }

  footer {
    flex: none;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 12px;
    padding: 8px 24px 16px;
  }
  .start {
    justify-self: start;
  }
  /* Skip is far enough from Continue not to be pressed by somebody who means to go on: it is plain words, and Continue is the one fill. */
  .end {
    justify-self: end;
    display: flex;
    gap: 18px;
  }
  .button {
    height: 30px;
    padding: 0 16px;
    border-radius: 8px;
    white-space: nowrap;
  }
  .quiet {
    color: var(--fg-dim);
  }
  .quiet:hover {
    color: var(--fg);
    background: var(--hover);
  }
  .primary {
    padding: 0 22px;
    font-weight: 600;
    color: var(--accent-fg);
    background: var(--accent);
  }
  .primary:hover {
    filter: brightness(1.08);
  }
  .primary:active {
    filter: brightness(0.94);
  }
  .dots {
    display: flex;
    gap: 7px;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 3px;
    background: var(--fg-faint);
    transition: width 0.15s ease;
  }
  .dot.on {
    width: 18px;
    background: var(--fg);
  }

  /* A narrow window: what has a key or a place drops it under its words. */
  @media (max-width: 520px) {
    .body {
      padding: 16px 20px 24px;
    }
    .way {
      flex-wrap: wrap;
    }
    .keys,
    .where {
      margin-left: 46px;
    }
    footer {
      padding: 10px 16px 16px;
    }
  }

  /* A low window, which a small laptop with large text has: too low for a step of 510 px between the paddings and the footer. Each step is then as
     tall as it is and begins at the top, so the titles still stand in one place and only a step that is really too long is scrolled; and the picture
     of the first step is smaller, so that the way back under it is seen at once. */
  @media (max-height: 603px) {
    .step-box {
      margin-top: 0;
    }
    .step {
      min-height: 0;
    }
    .desk {
      width: min(100%, 290px);
      margin-top: 20px;
    }
    .way-back {
      margin-top: 16px;
    }
  }

  /* A Windows contrast theme drops fills and shadows, so what they said is written in system colours. */
  @media (forced-colors: active) {
    .welcome {
      background: Canvas;
    }
    .desk {
      /* The picture is the thing that is shown: its colours stay. */
      forced-color-adjust: none;
      box-shadow: none;
      outline: 1px solid CanvasText;
    }
    .ways {
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
    .way + .way {
      box-shadow: none;
      border-top: 1px solid CanvasText;
    }
    .badge {
      background-image: none;
      background-color: ButtonFace;
      color: ButtonText;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    kbd {
      box-shadow: none;
      color: ButtonText;
      background: ButtonFace;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .problem {
      box-shadow: none;
      outline: 2px solid CanvasText;
      outline-offset: -2px;
    }
    .quiet:hover {
      background: transparent;
      outline: 1px solid Highlight;
      outline-offset: -1px;
    }
    .primary {
      forced-color-adjust: none;
      background: Highlight;
      color: HighlightText;
    }
    .primary:hover {
      filter: none;
      outline: 2px solid ButtonText;
      outline-offset: -2px;
    }
    .dot {
      forced-color-adjust: none;
      background: GrayText;
    }
    .dot.on {
      background: Highlight;
    }
    /* The outlines above would otherwise replace the keyboard ring when the pointer is also over the button. */
    .button:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
  }
</style>
