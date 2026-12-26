<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import type { Hub } from '../../../lib/hub-state.svelte';
  import type { Quick } from '../../../lib/hub';
  import Glyph from '../../../lib/ui/Glyph.svelte';

  // One quick switch: Dark Mode, Keep Awake, Lock, Show Desktop, Night Light, Do Not Disturb, Mobile Hotspot. A `switch` has a state and says it
  // (`aria-pressed`); a `button` does something once; a `page` only opens a page of Windows Settings and is described as that. A right-click, or the
  // Menu key, opens the page that goes with any of them. What the control does and what a screen reader hears are here; how it looks is the look's:
  // it gives the class of the button, and, if the usual inside (a round symbol, then the name and, for a switch, On or Off) does not suit, its own.
  // Whatever else is put on it (`{@attach piece()}`, `data-*`) goes on to the button.

  let {
    quick,
    hub,
    class: cls,
    children,
    ...rest
  }: HTMLButtonAttributes & {
    quick: Quick;
    hub: Hub;
    children?: Snippet<[Quick]>;
  } = $props();
</script>

<button
  {...rest}
  class={cls}
  data-quick={quick.id}
  aria-pressed={quick.kind === 'switch' ? quick.on : undefined}
  aria-describedby={quick.kind === 'page' ? 'hub-opens-settings' : undefined}
  onclick={() => hub.press(quick.id)}
  oncontextmenu={(e) => {
    e.preventDefault();
    void hub.openPage(quick.id);
  }}
>
  {#if children}
    {@render children(quick)}
  {:else}
    <span class={['badge', { on: quick.on }]} data-on={quick.on || undefined} data-off={!quick.on || undefined}><Glyph name={quick.glyph} /></span>
    <span class="words">
      <span class="name">{quick.name}</span>
      <!-- The pressed state says it; the words would make it "Dark Mode On, pressed". -->
      {#if quick.detail}<span class="detail" aria-hidden="true">{quick.detail}</span>{/if}
    </span>
  {/if}
</button>
