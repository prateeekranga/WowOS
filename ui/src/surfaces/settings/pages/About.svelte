<script lang="ts">
  import { act } from '../../../lib/settings/act';
  import type { PageProps } from '../../../lib/settings/pages';
  import { t } from '../../../lib/strings';
  import Glyph from '../../../lib/ui/Glyph.svelte';
  import Aside from '../parts/Aside.svelte';
  import Group from '../parts/Group.svelte';
  import OpenButton from '../parts/OpenButton.svelte';

  let { info }: PageProps = $props();
  // "Beside the taskbar" is only true while the taskbar is there: a plain start hides it unless that is switched off or was refused, and a start
  // beside it does so during a trial and once the person has kept it so.
  const beside = $derived(!!info && info.mode !== 'safe' && info.taskbar !== 'hidden');
</script>

<div class="about">
  <span class="mark"><Glyph name="logo" size={54} /></span>
  <div>
    <p class="product">{t('app.name')}</p>
    <p class="version" data-at="about.version">
      {t('settings.version', { version: info?.version ?? '' })}{info?.mode === 'safe' ? ` · ${t('settings.safe')}` : beside ? ` · ${t('settings.beside')}` : ''}
    </p>
  </div>
</div>
<Aside>{t('settings.about.text')}</Aside>
<Aside>{t('settings.about.marks')}</Aside>
<Group>
  <OpenButton at="about.welcome" text="settings.welcome.show" byItself run={() => act('settings:welcome')} />
  <OpenButton at="about.logs" text="settings.open" run={() => act('open-logs')} />
</Group>

<style>
  .about {
    display: flex;
    align-items: center;
    gap: 16px;
    margin: 4px 4px 18px;
  }
  .mark {
    width: 84px;
    height: 84px;
    display: grid;
    place-items: center;
    border-radius: 20px;
    color: #fff;
    background: linear-gradient(160deg, #6f8cff, #3a55c9);
    box-shadow: 0 6px 16px rgb(0 0 0 / 0.22);
  }
  .product {
    margin: 0;
    font: 600 24px/1.2 var(--font-display);
  }
  .version {
    /* As wide as its words, with a little room for the mark that a link to it lights (`lib/settings/reveal.ts`). */
    width: fit-content;
    margin: 2px 0 0 -6px;
    padding: 2px 6px;
    border-radius: 6px;
    color: var(--fg-dim);
    transition: background-color 0.5s ease;
  }
  .version:global([data-lit]) {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }

  @media (max-width: 620px) {
    .about {
      flex-wrap: wrap;
    }
  }

  @media (forced-colors: active) {
    .mark {
      background-image: none;
      background-color: ButtonFace;
      color: ButtonText;
      outline: 1px solid ButtonText;
      box-shadow: none;
    }
  }
</style>
