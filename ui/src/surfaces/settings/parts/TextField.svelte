<script lang="ts">
  import { set } from '../../../lib/settings/change.svelte';
  import { entryOf } from '../../../lib/settings/table';
  import { t, type StringKey } from '../../../lib/strings';
  import { aboutOf, describe, titleOf, valueNow } from './at';
  import Row from './Row.svelte';

  // A row with a line of text for a setting that is a short text of the person's own (the address of a search engine). The text is written
  // when the person leaves the field or presses Enter (the field reports both as a change), not at every key, and it is the core that says
  // whether it will do: a refusal is shown in the line that every page has for what went wrong, and the field keeps what was typed (marked as
  // wrong) so that it can be mended and not typed again.
  //
  //   <TextField at="search.webAddress" example="settings.webAddress.example" />
  //
  // `example` is the key of a text that shows what to type while the field is empty (the field's placeholder). The longest length is the table's (`max`).

  let { at, example, describedby }: { at: string; example?: StringKey; describedby?: string } = $props();

  const stored = $derived(String(valueNow(at) ?? ''));
  /** What was typed and has not been taken yet; null while the field shows what is set. */
  let draft = $state<string | null>(null);
  let refused = $state(false);

  async function take(): Promise<void> {
    if (draft === null) return;
    const text = draft.trim();
    if (text === stored) {
      draft = null;
      refused = false;
      return;
    }
    const made = await set(at, text);
    refused = !made;
    if (made) draft = null;
  }
</script>

<Row {at}>
  <input
    type="text"
    inputmode="url"
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    maxlength={entryOf(at)?.max}
    aria-label={titleOf(at)}
    aria-describedby={describe(aboutOf(at), describedby)}
    aria-invalid={refused}
    placeholder={example ? t(example) : undefined}
    value={draft ?? stored}
    oninput={(e) => {
      draft = e.currentTarget.value;
      refused = false;
    }}
    onchange={() => void take()}
  />
</Row>

<style>
  input {
    width: 280px;
    min-width: 0;
    max-width: 100%;
    height: 28px;
    padding: 0 10px;
    border: 0;
    border-radius: 7px;
    font: inherit;
    color: var(--fg);
    background: var(--well);
    box-shadow: 0 0 0 1px var(--control-edge);
  }
  input::placeholder {
    color: var(--fg-dim);
  }
  input:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 1px;
  }
  /* A refused text is marked by more than a colour: a ring that is as thick as the one of focus, and the line that says why. */
  input[aria-invalid='true'] {
    box-shadow: 0 0 0 2px var(--warn, #e0a030);
  }

  @media (forced-colors: active) {
    input {
      outline: 1px solid ButtonText;
      outline-offset: -1px;
    }
    input:focus-visible,
    input[aria-invalid='true'] {
      outline: 3px solid Highlight;
      outline-offset: 2px;
    }
  }
</style>
