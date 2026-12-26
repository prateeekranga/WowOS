<script lang="ts">
  import type { HTMLAttributes } from 'svelte/elements';
  import type { Hub } from '../../../lib/hub-state.svelte';
  import { trackWords } from '../../../lib/hub';
  import { t } from '../../../lib/strings';
  import Glyph from '../../../lib/ui/Glyph.svelte';

  // What is playing: the track with its artist and app, and the three buttons that go to the one before, play or pause, and the next one. The buttons
  // that cannot do anything are disabled. Whatever else is put on the box (`{@attach piece()}`) goes on to it; how it looks is the look's, from
  // the classes `words`, `name`, `detail`, `transport` and `main` (the one button that plays and pauses, with `data-playing` while it plays). A look
  // that draws that button as a round control that is lit while it plays says `lit`, and liquid glass then puts its light on it as on the others.

  let { hub, lit = false, class: cls, ...rest }: HTMLAttributes<HTMLDivElement> & { hub: Hub; lit?: boolean } = $props();

  const media = $derived(hub.status.media);
</script>

<div {...rest} class={cls}>
  {#if media}
    {const words = $derived(trackWords(media))}
    <div class="words">
      <!-- A track, its artist and the app are what another program says, so the direction of their own text decides where the ellipsis goes. -->
      <span class="name" dir="auto">{words.title}</span>
      <span class="detail" dir="auto">{words.detail}</span>
    </div>
    <div class="transport">
      <button aria-label={t('hub.previous')} disabled={!media.canPrevious} onclick={() => hub.media('previous')}>
        <Glyph name="previous" />
      </button>
      <button
        class="main"
        data-playing={media.playing || undefined}
        data-on={(lit && media.playing) || undefined}
        data-off={(lit && !media.playing) || undefined}
        aria-label={media.playing ? t('hub.pause') : t('hub.play')}
        onclick={() => hub.media('toggle')}
      >
        <Glyph name={media.playing ? 'pause' : 'play'} size={18} />
      </button>
      <button aria-label={t('hub.next')} disabled={!media.canNext} onclick={() => hub.media('next')}>
        <Glyph name="next" />
      </button>
    </div>
  {:else}
    <div class="words"><span class="detail">{t('hub.nothingPlaying')}</span></div>
  {/if}
</div>
