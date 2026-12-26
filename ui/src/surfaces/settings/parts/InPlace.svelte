<script lang="ts">
  import { tick } from 'svelte';
  import { askInfoAgain, endTrial, keepTrial, session, set, startTrial } from '../../../lib/settings/change.svelte';
  import { endOf, isLate, lookOf, secondsShown, STARTING_PATIENCE, switchShowsOn } from '../../../lib/settings/in-place';
  import { t } from '../../../lib/strings';
  import type { AppInfo } from '../../../lib/types';
  import Switch from '../../../lib/ui/Switch.svelte';
  import { aboutOf, describe, titleOf, valueNow } from './at';
  import Row from './Row.svelte';

  // The row "Hide the Windows taskbar" of a start with `--beside`. Turned on, it hides the taskbar for 20 seconds and asks whether to keep it so; the
  // question stands in the place of the row's note. The core counts the 20 seconds and brings the taskbar back by itself (the page may be
  // closed, or stuck): what is counted down here is only for the eye, and every answer of the core (`info://changed`) corrects it. Turned off
  // while the question is up, it puts the taskbar back; turned off after Keep, it does so at once. `status` is the id of the line that says
  // the question aloud and gives the reasons for a refusal (`TaskbarNote.svelte`).

  let { info, status }: { info: AppInfo | null; status: string } = $props();

  const at = 'general.inPlace';

  /** What the page counts down to the end of the 20 seconds: set again by each answer of the core. */
  let seconds = $state<number | null>(null);
  let control: HTMLElement | undefined = $state();
  let back: HTMLButtonElement | undefined = $state();
  /** Runs out when the core has not answered a start. */
  let patience: ReturnType<typeof setTimeout> | undefined;

  const kept = $derived(valueNow(at) === true);
  const left = $derived(info?.trialLeft ?? null);
  const look = $derived(lookOf(kept, left, session.starting));
  const asking = $derived(look === 'asking');
  const secondsNow = $derived(seconds ?? left ?? 0);

  // Any answer of the core ends the waiting: if the trial began, the question is there, and if it was refused, the reason is.
  $effect(() => {
    void info;
    session.starting = false;
  });

  $effect(() => {
    if (left === null) {
      seconds = null;
      return;
    }
    const end = endOf(session.learnedAt, left);
    seconds = secondsShown(end, Date.now());
    const ticker = setInterval(() => {
      const now = Date.now();
      seconds = secondsShown(end, now);
      // The core has surely ended it by now: if its word did not reach the page, ask for it.
      if (isLate(end, now)) {
        clearInterval(ticker);
        askInfoAgain();
      }
    }, 250);
    return () => clearInterval(ticker);
  });

  // The safe answer has the focus while the question is up; when it goes, the focus goes back to the switch rather than to nowhere.
  let wasAsking = false;
  $effect(() => {
    const now = asking;
    const before = wasAsking;
    wasAsking = now;
    if (now && !before) {
      void tick().then(() => back?.focus());
    } else if (!now && before) {
      void tick().then(() => {
        if (!document.activeElement || document.activeElement === document.body) control?.querySelector('button')?.focus();
      });
    }
  });

  async function turnedTo(on: boolean) {
    clearTimeout(patience);
    if (!on) {
      session.starting = false;
      void (kept ? set(at, false) : endTrial());
      return;
    }
    session.starting = true;
    if (!(await startTrial())) {
      session.starting = false;
      return;
    }
    // The core answers whatever came of it. Should its word not reach the page, do not leave the switch on for nothing.
    patience = setTimeout(() => {
      if (!session.starting) return;
      session.starting = false;
      askInfoAgain();
    }, STARTING_PATIENCE);
  }
</script>

<Row {at} instead={asking ? question : undefined}>
  <span class="control" bind:this={control}>
    <Switch
      checked={switchShowsOn(look)}
      label={titleOf(at)}
      describedby={describe(asking ? undefined : aboutOf(at), status)}
      onchange={(on) => void turnedTo(on)}
    />
  </span>
</Row>

{#snippet question()}
  <!-- Said aloud by the status line, which stood there before it had anything to say; here it is only to be seen. -->
  <span class="ask" aria-hidden="true">{t('settings.inPlace.question')}</span>
  <span class="answers">
    <button class="push" type="button" onclick={() => void keepTrial()}>{t('settings.inPlace.keep')}</button>
    <button class="push" type="button" bind:this={back} aria-describedby={status} onclick={() => void endTrial()}>
      {t('settings.inPlace.back')}
    </button>
  </span>
  <span class="left">{t(secondsNow === 1 ? 'settings.inPlace.left.one' : 'settings.inPlace.left', { count: secondsNow })}</span>
{/snippet}

<style>
  .control {
    display: contents;
  }
  .ask {
    font-size: 12px;
    line-height: 1.35;
    color: var(--fg);
  }
  .answers {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 4px;
  }
  .left {
    margin-top: 2px;
    font-size: 12px;
    line-height: 1.35;
    color: var(--fg-dim);
  }
  .push {
    height: 26px;
    padding: 0 12px;
    border-radius: 6px;
    background: var(--well);
    box-shadow: inset 0 0 0 0.5px var(--separator);
  }
  .push:hover {
    background: var(--press);
  }

  @media (forced-colors: active) {
    .push {
      box-shadow: none;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .push:hover {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
    /* The outlines above would otherwise replace the keyboard ring when the pointer is also over the control. */
    .push:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
  }
</style>
