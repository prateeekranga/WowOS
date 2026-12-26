<script lang="ts">
  import { tick } from 'svelte';
  import { set } from '../../../lib/settings/change.svelte';
  import { cleaned, dropped, moved, sameList, stillLines, switchedBack, switchedOff, type Still } from '../../../lib/shown-list';
  import { t, type StringKey } from '../../../lib/strings';
  import Glyph, { type GlyphName } from '../../../lib/ui/Glyph.svelte';
  import Switch from '../../../lib/ui/Switch.svelte';
  import { aboutOf, choicesOf, describe, rowId, titleOf, valueNow } from './at';
  import Row from './Row.svelte';

  // A list to switch on and off and to put in order. The ones that are on stand first, in the person's order; the others below, in the usual
  // order. A line that is switched goes to its place only when the pointer or the keyboard has left the list, so that nothing moves under the hand. The order is changed by the mouse, a finger or a pen (pull the grip at the left of a line), and by the keyboard (the grip is a
  // button: the arrow keys up and down move the line, and the line under the list says where it went).
  //
  //   <Arrange at="hub.modules" />
  //   <Arrange at="hub.switches" words={['dark', 'awake', 'lock']} />
  //
  // The setting is a list of words, which is what the core keeps: the words that are on, in order. The names come from the place of the row
  // (`choices`). `words` offers some of the table's words, in the usual order given. The rules (where a word goes when it is switched on)
  // are `lib/shown-list.ts`. The list is written whole at each change; several changes made quickly add up, as the list stays as the person
  // has made it until the core has answered them all.
  //
  // `glyphs` draws a symbol before a name. `details` says something more about a word in a small line below its name ("Not on this computer"),
  // which a screen reader reads with the grip and the switch of the line; null for a word that needs none.

  type Props = {
    at: string;
    words?: readonly string[];
    describedby?: string;
    glyphs?: Readonly<Record<string, GlyphName>>;
    details?: (word: string) => StringKey | null;
  };
  let { at, words, describedby, glyphs, details }: Props = $props();

  const choices = $derived(choicesOf(at, words));
  const usual = $derived(choices.map((choice) => choice.value));
  const names = $derived(new Map(choices.map((choice) => [choice.value, choice.text])));
  const stored = $derived.by(() => {
    const value = valueNow(at);
    return Array.isArray(value) ? value.filter((word): word is string => typeof word === 'string') : [];
  });

  // What the person has made, until the core has answered: so that a second key press builds on the first.
  let pending = $state<string[] | null>(null);
  let inflight = 0;
  const shown = $derived(cleaned(pending ?? stored, usual));
  /** The list as it was drawn when the first line was switched, until the hand has left it. */
  let still = $state.raw<Still | null>(null);
  const rows = $derived(stillLines(still, shown, usual));

  let status = $state('');
  let drag = $state<{ word: string; to: number } | null>(null);
  let list: HTMLElement | undefined = $state();

  const nameOf = (word: string) => names.get(word) ?? word;
  const hintId = $derived(`${rowId(at)}-hint`);
  /** The id of the small line below a name, for what is described by it: undefined where there is none. */
  const detailId = (word: string) => (details?.(word) ? `${rowId(at)}-${word}` : undefined);

  async function write(next: string[]): Promise<void> {
    pending = next;
    inflight++;
    const made = await set(at, next);
    inflight--;
    if (inflight === 0) pending = null;
    // The line says where a word went before the core has answered; the frame says the core refused, and the list is back as it was.
    if (!made) status = '';
  }

  function say(word: string, next: string[]): void {
    const place = next.indexOf(word);
    status =
      place < 0
        ? t('settings.arrange.hidden', { name: nameOf(word) })
        : t('settings.arrange.moved', { name: nameOf(word), place: place + 1, count: next.length });
  }

  function grips(): HTMLElement[] {
    return [...(list?.querySelectorAll<HTMLElement>('[data-grip]') ?? [])];
  }

  async function keep(word: string): Promise<void> {
    // The line moves in the page, which takes the focus off its grip: put it back.
    await tick();
    grips()
      .find((grip) => grip.dataset.grip === word)
      ?.focus();
  }

  function press(e: KeyboardEvent, word: string): void {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const by = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0;
    if (by === 0) return;
    e.preventDefault();
    const next = moved(shown, usual, word, by);
    if (sameList(next, shown)) {
      // At an end: say so, since nothing else tells a person who cannot see the list.
      status = t('settings.arrange.shown', { name: nameOf(word), place: shown.indexOf(word) + 1, count: shown.length });
      return;
    }
    say(word, next);
    still = null;
    void write(next);
    void keep(word);
  }

  function toggle(word: string, on: boolean): void {
    still ??= { order: rows.map((line) => line.word), on: shown };
    const next = on ? switchedBack(still, shown, usual, word) : switchedOff(shown, usual, word);
    if (on) status = t('settings.arrange.shown', { name: nameOf(word), place: next.indexOf(word) + 1, count: next.length });
    else status = t('settings.arrange.hidden', { name: nameOf(word) });
    void write(next);
  }

  // The place a line pulled to height `y` would go to: how many of the other shown lines have their middle above it.
  function placeAt(y: number, word: string): number {
    let to = 0;
    for (const line of list?.querySelectorAll<HTMLElement>('[data-on="true"]') ?? []) {
      if (line.dataset.word === word) continue;
      const box = line.getBoundingClientRect();
      if (box.top + box.height / 2 < y) to++;
    }
    return to;
  }

  function grab(e: PointerEvent, word: string): void {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { word, to: shown.indexOf(word) };
  }

  function pull(e: PointerEvent): void {
    if (drag) drag.to = placeAt(e.clientY, drag.word);
  }

  function release(commit: boolean): void {
    if (!drag) return;
    const { word, to } = drag;
    drag = null;
    if (!commit) return;
    const next = dropped(shown, usual, word, to);
    if (sameList(next, shown)) return;
    say(word, next);
    still = null;
    void write(next);
  }

  // The lines the pulled one is pulled between, for the mark that shows where it will land.
  const others = $derived(drag ? shown.filter((word) => word !== drag?.word) : []);
  const markBefore = $derived(drag ? others[drag.to] : undefined);
  const markAfter = $derived(drag && drag.to >= others.length ? others.at(-1) : undefined);
</script>

<!-- Escape puts a line that is being pulled back, and is used up by it: the window does not close with it (the frame looks at `defaultPrevented`).
     It is heard in the capture phase, so that it comes first whatever the order of the two listeners. -->
<svelte:window
  onkeydowncapture={(e) => {
    if (!drag || e.key !== 'Escape') return;
    e.preventDefault();
    release(false);
  }}
/>

<Row {at} wide>
  <div class="arrange">
    <span class="sr-only" id={hintId}>{t('settings.arrange.hint')}</span>
    <ul
      role="list"
      class={{ lines: true, pulling: drag !== null }}
      bind:this={list}
      onpointerleave={() => (still = drag ? still : null)}
      onfocusout={(e) => {
        if (!drag && !list?.contains(e.relatedTarget as Node | null)) still = null;
      }}
      aria-label={titleOf(at)}
      aria-describedby={describe(aboutOf(at), describedby)}
    >
      {#each rows as line (line.word)}
        <li
          class={{ line: true, off: !line.on, lifted: drag?.word === line.word, before: markBefore === line.word, after: markAfter === line.word }}
          data-word={line.word}
          data-on={line.on}
        >
          <button
            class="grip"
            data-grip={line.word}
            disabled={!line.on}
            aria-label={t('settings.arrange.move', { name: nameOf(line.word) })}
            aria-describedby={describe(detailId(line.word), hintId)}
            onkeydown={(e) => press(e, line.word)}
            onpointerdown={(e) => grab(e, line.word)}
            onpointermove={pull}
            onpointerup={() => release(true)}
            onpointercancel={() => release(false)}
          >
            <svg viewBox="0 0 12 16" width="12" height="16" aria-hidden="true">
              <circle cx="3.5" cy="3" r="1.3" /><circle cx="8.5" cy="3" r="1.3" />
              <circle cx="3.5" cy="8" r="1.3" /><circle cx="8.5" cy="8" r="1.3" />
              <circle cx="3.5" cy="13" r="1.3" /><circle cx="8.5" cy="13" r="1.3" />
            </svg>
          </button>
          {#if glyphs?.[line.word]}<span class="glyph"><Glyph name={glyphs[line.word]!} /></span>{/if}
          <span class="name">
            {nameOf(line.word)}
            {#if details?.(line.word)}<span class="detail" id={detailId(line.word)}>{t(details(line.word)!)}</span>{/if}
          </span>
          <Switch
            checked={line.on}
            label={nameOf(line.word)}
            describedby={detailId(line.word)}
            onchange={(on) => toggle(line.word, on)}
          />
        </li>
      {/each}
    </ul>
    <p class="status" role="status">{status}</p>
  </div>
</Row>

<style>
  .arrange {
    min-width: 0;
  }
  .lines {
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
    border-radius: 8px;
    box-shadow: 0 0 0 0.5px var(--card-edge);
  }
  .lines.pulling {
    user-select: none;
    cursor: grabbing;
  }
  .line {
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 40px;
    padding: 4px 10px 4px 4px;
  }
  .line + .line {
    box-shadow: inset 0 0.5px 0 var(--separator);
  }
  .line.off .name {
    color: var(--fg-dim);
  }
  .line.lifted {
    background: var(--well);
  }
  .name {
    flex: 1;
    min-width: 0;
  }
  .glyph {
    flex: none;
    margin-right: 2px;
  }
  .line.off .glyph {
    color: var(--fg-dim);
  }
  .detail {
    display: block;
    font-size: 12px;
    line-height: 1.35;
    color: var(--fg-dim);
  }

  /* The grip is 28 px square for a finger, and does not scroll the page when pulled (the arrows of the keyboard do the same without it). */
  .grip {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 32px;
    border-radius: 6px;
    color: var(--fg-dim);
    cursor: grab;
    touch-action: none;
  }
  .grip:disabled {
    cursor: default;
    opacity: 0.4;
  }
  .grip circle {
    fill: currentColor;
  }

  /* Where the pulled line will land: a line of the accent above or below the line it is dropped beside. */
  .before::before,
  .after::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    height: 2px;
    border-radius: 1px;
    background: var(--accent);
  }
  .before::before {
    top: -1px;
  }
  .after::after {
    bottom: -1px;
  }

  .status {
    margin: 0;
    font-size: 12px;
    line-height: 1.35;
    color: var(--fg-dim);
  }
  .status:not(:empty) {
    margin-top: 8px;
  }

  @media (forced-colors: active) {
    .lines {
      box-shadow: none;
      outline: 1px solid CanvasText;
      outline-offset: -1px;
    }
    .line + .line {
      box-shadow: none;
      border-top: 1px solid CanvasText;
    }
    .line.off .name,
    .line.off .glyph,
    .detail,
    .grip,
    .status {
      color: CanvasText;
    }
    .line.lifted {
      background: Canvas;
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
    .before::before,
    .after::after {
      forced-color-adjust: none;
      background: Highlight;
    }
    .grip:disabled {
      opacity: 1;
      color: GrayText;
    }
  }
</style>
