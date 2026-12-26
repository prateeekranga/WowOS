<script lang="ts">
  // An on/off switch.

  let {
    checked,
    label,
    describedby,
    disabled = false,
    onchange,
  }: {
    checked: boolean;
    /** Read by assistive tools; the visible text sits beside the switch. */
    label: string;
    /** The id of the text that explains the switch (its note, a warning), read after the name. */
    describedby?: string;
    disabled?: boolean;
    onchange: (checked: boolean) => void;
  } = $props();
</script>

<button
  class={['switch', { on: checked }]}
  role="switch"
  aria-checked={checked}
  aria-label={label}
  aria-describedby={describedby}
  {disabled}
  onclick={() => onchange(!checked)}
>
  <span class="knob"></span>
</button>

<style>
  /* --control-edge is a 1px ring just outside the shape: invisible in the dark scheme, where the fills
     already stand out, and in the light one what makes a white knob on a pale track, or a pale
     accent on a white card, reach 3:1. It is outside so that nothing inside moves. */
  .switch {
    flex: none;
    width: 38px;
    height: 22px;
    padding: 2px;
    border-radius: 11px;
    background: var(--well);
    box-shadow:
      inset 0 0 0 0.5px var(--separator),
      0 0 0 1px var(--control-edge);
    transition: background-color 0.16s var(--ease-press);
  }
  .switch.on {
    background: var(--accent);
    box-shadow: 0 0 0 1px var(--control-edge);
  }
  .switch:disabled {
    opacity: 0.45;
  }
  .knob {
    display: block;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: #fff;
    box-shadow:
      0 1px 2px rgb(0 0 0 / 0.3),
      0 0 0 0.5px rgb(0 0 0 / 0.08);
    transition: transform 0.18s var(--ease-out);
  }
  .switch:not(.on) .knob {
    box-shadow:
      0 1px 2px rgb(0 0 0 / 0.3),
      0 0 0 0.5px rgb(0 0 0 / 0.08),
      0 0 0 1px var(--control-edge);
  }
  /* The knob is the foreground of the accent, which is black on a pale accent such as gold. */
  .switch.on .knob {
    transform: translateX(16px);
    background: var(--accent-fg);
  }

  /* A Windows contrast theme drops shadows and swaps colours. On is a Highlight track with a
     HighlightText knob on the right; off is an empty track with a knob on the left, both ringed. */
  @media (forced-colors: active) {
    .switch,
    .switch.on {
      forced-color-adjust: none;
      background: Canvas;
      box-shadow: none;
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    .switch .knob,
    .switch:not(.on) .knob {
      background: ButtonText;
      box-shadow: none;
    }
    .switch.on {
      background: Highlight;
    }
    .switch.on .knob {
      background: HighlightText;
    }
    .switch:disabled {
      outline-color: GrayText;
    }
    /* The outline above is the switch's edge, so the keyboard ring has to be written out again to beat it. */
    .switch:focus-visible {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
    .switch:disabled .knob {
      background: GrayText;
    }
  }
</style>
