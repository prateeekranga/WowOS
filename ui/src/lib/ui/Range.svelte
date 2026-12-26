<script lang="ts">
  import { untrack } from 'svelte';
  import { pace } from '../pace';

  // A thin slider for a setting. It shows the pointer's value at once and keeps showing it until the
  // core agrees, and reports changes a few times a second, since each report is written to disk.

  let {
    value,
    min,
    max,
    step = 1,
    label,
    onchange,
    live = true,
    readout,
    onmove,
  }: {
    value: number;
    min: number;
    max: number;
    step?: number;
    label: string;
    onchange: (value: number) => void;
    /** Report while the thumb is still being moved. Off for settings that move things about on the desktop: they are reported when it is let go. */
    live?: boolean;
    /** The value as text, drawn before the slider and following the thumb as it moves, not the core's older value. */
    readout?: (value: number) => string;
    /**
     * Told the value the thumb is at as it moves, and `null` once the slider shows the setting's own value again (the core agreed, or the thumb
     * went back). For a picture that follows the thumb at once and goes back to what is set when the thumb is let go.
     */
    onmove?: (value: number | null) => void;
  } = $props();

  /** What the thumb was last put at. It is shown, and not `value`, until the core says the same. */
  let draft = $state<number | null>(null);
  const shown = $derived(draft ?? value);
  const filled = $derived(((shown - min) / (max - min)) * 100);

  /** How long the thumb keeps what it was given while it waits for the core to agree, if the core never does (it may have refused). */
  const HOLD = 600;
  // Every report is a flushed settings write: a handful a second at most, and the newest always goes out in the end.
  // This also bounds a held arrow key, which fires a change for every repeat.
  const reports = pace((v: number) => onchange(v), 150);
  let wait: ReturnType<typeof setTimeout> | undefined;
  let hold: ReturnType<typeof setTimeout> | undefined;
  /** The value `wait` is about to report, so that leaving the page does not lose it. */
  let queued: number | null = null;
  /** The thumb moved (`input`) and has not been let go yet (`commit`). */
  let moving = false;

  function release() {
    clearTimeout(hold);
    if (draft !== null) onmove?.(null);
    draft = null;
  }

  /**
   * The thumb is let go, or a key made its step: report the value at once and keep showing it until the core agrees.
   * Chrome sends no `change` when a drag ends on the value it started from (away and back again), so the pointer
   * coming up commits too; without it `draft` would stay for ever and hide every later change the core makes.
   */
  function commit(v: number) {
    moving = false;
    draft = v;
    clearTimeout(wait);
    queued = null;
    reports.push(v);
    clearTimeout(hold);
    hold = setTimeout(release, HOLD);
  }
  // The core has caught up: its value is the truth again. Compared without tracking the draft, so that moving the thumb does not run this.
  $effect(() => {
    const asked = untrack(() => draft);
    if (asked !== null && Math.abs(value - asked) < step / 1000) release();
  });
  // Whatever is still waiting goes out when the slider goes away, so a change made just before leaving the page is not lost.
  $effect(() => () => {
    clearTimeout(wait);
    clearTimeout(hold);
    // A value still in the short wait before its first report is sent too, not dropped.
    if (queued !== null) reports.push(queued);
    reports.flush();
  });
</script>

<span class="range">
  {#if readout}<span class="value tabular" aria-hidden="true">{readout(shown)}</span>{/if}
  <input
    type="range"
    {min}
    {max}
    {step}
    value={shown}
    aria-label={label}
    aria-valuetext={readout?.(shown)}
    style:--filled="{filled}%"
    oninput={(e) => {
      const v = Number(e.currentTarget.value);
      draft = v;
      moving = true;
      onmove?.(v);
      // A new grab ends the wait on the last one, or its timer would put the thumb back halfway through this drag.
      clearTimeout(hold);
      clearTimeout(wait);
      if (live) {
        queued = v;
        wait = setTimeout(() => {
          queued = null;
          reports.push(v);
        }, 70);
      }
    }}
    onchange={(e) => {
      // The pointer coming up has already committed a drag, which Chrome may or may not follow with a change.
      if (moving) commit(Number(e.currentTarget.value));
    }}
    onpointerup={(e) => {
      if (moving) commit(Number(e.currentTarget.value));
    }}
    onpointercancel={(e) => {
      if (moving) commit(Number(e.currentTarget.value));
    }}
  />
</span>

<style>
  /* The readout and the slider stay together when a row wraps, and the slider gives way when the row is narrower than both. */
  .range {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  /* Wide enough for the longest readout ("1.7×"), and on the right of its box, so that the sliders of one section start
     and end at the same place whatever they say. */
  .value {
    min-width: 4ch;
    text-align: right;
    color: var(--fg-dim);
  }
  input {
    appearance: none;
    width: 190px;
    min-width: 0;
    height: 20px;
    margin: 0;
    background: none;
  }
  /* --control-edge: a 1px ring just outside the track and the thumb, invisible in the dark scheme (see Switch). */
  input::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(to right, var(--accent) var(--filled), var(--well) var(--filled));
    box-shadow: 0 0 0 1px var(--control-edge);
  }
  input::-webkit-slider-thumb {
    appearance: none;
    width: 18px;
    height: 18px;
    margin-top: -7px;
    border-radius: 50%;
    background: #fff;
    box-shadow:
      0 1px 3px rgb(0 0 0 / 0.35),
      0 0 0 0.5px rgb(0 0 0 / 0.12),
      0 0 0 1px var(--control-edge);
  }
  input:focus-visible {
    outline: 2px solid var(--focus, var(--accent));
    outline-offset: 3px;
    border-radius: 6px;
  }

  /* A Windows contrast theme drops shadows: the track gets an outline, the filled part is Highlight and the thumb ButtonText. */
  @media (forced-colors: active) {
    input {
      forced-color-adjust: none;
    }
    input::-webkit-slider-runnable-track {
      background: linear-gradient(to right, Highlight var(--filled), Canvas var(--filled));
      box-shadow: none;
      outline: 1px solid ButtonText;
    }
    input::-webkit-slider-thumb {
      background: ButtonText;
      box-shadow: none;
      outline: 2px solid Canvas;
    }
    input:focus-visible {
      outline: 3px solid Highlight;
    }
  }
</style>
