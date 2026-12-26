<script lang="ts">
  import { onMount } from 'svelte';
  import { bridge } from '../../../lib/bridge';
  import { pace } from '../../../lib/pace';
  import type { PageProps } from '../../../lib/settings/pages';
  import { here } from '../../../lib/settings/places';
  import { wordsOf } from '../../../lib/settings/table';
  import { t, type StringKey } from '../../../lib/strings';
  import type { WallpaperPalette } from '../../../lib/types';
  import {
    coloursOf,
    desktopMark,
    isDark,
    offered,
    paletteFor,
    pictureWidth,
    pieOf,
    pixelsOf,
    setsOf,
    shapeOf,
    sizesFor,
    withAny,
    type Statement,
  } from '../../../lib/wallpaper';
  import { WallpaperPage } from '../../../lib/wallpaper.svelte';
  import WallNow, { type Shown } from '../art/WallNow.svelte';
  import WallPicture from '../art/WallPicture.svelte';
  import WallSave from '../art/WallSave.svelte';
  import { labelOf, noteId } from '../parts/at';
  import Aside from '../parts/Aside.svelte';
  import Cards from '../parts/Cards.svelte';
  import Group from '../parts/Group.svelte';
  import OpenButton from '../parts/OpenButton.svelte';
  import Row from '../parts/Row.svelte';
  import Segments from '../parts/Segments.svelte';
  import Select from '../parts/Select.svelte';
  import Slide from '../parts/Slide.svelte';
  import Swatches from '../parts/Swatches.svelte';
  import Toggle from '../parts/Toggle.svelte';

  // The pictures are the page: the designs as the settings would draw them, large and at once, in the colours, the hue and the light or dark that are
  // chosen, and a click on one puts it on the desktop; `Any` leaves the design to chance. Everything a design needs is the core's to say
  // (`wallpaper_info`: which designs and sets of colours it has, which displays, what the desktop shows, the last pictures, the folder of the person's own
  // pictures, a copy that is being saved); what the person chose is in the settings.
  //
  // A click has to feel answered at once although drawing and Windows take a second: the ring moves to the card that was clicked in that moment, the
  // first row says that a picture is being drawn (the core says so only when it is asked or when it is done), and when five designs are clicked in a
  // row the core draws only the last. That is what `WallpaperPage` (lib/wallpaper.svelte.ts) keeps; this file draws it. The pictures of the cards are
  // asked for by address and come one after another; each card stands in its shape with the colours of its set until its picture is there
  // (`WallPicture`).

  let { s, info: app }: PageProps = $props();

  const page = new WallpaperPage(() => s.settings.wallpaper);
  onMount(() => page.start());
  // The ring stays on the card that was clicked until the settings have it.
  $effect(() => page.settled());

  const w = $derived(s.settings.wallpaper);
  const dark = $derived(isDark(w.scheme, s.appearance.theme));
  const info = $derived(page.info);
  let ratio = $state(typeof window === 'undefined' ? 1 : window.devicePixelRatio);

  // What the cards and the rows show -------------------------------------------------------------------------------------------------

  /** The designs that have a picture of their own, and with them `Any`, which has four of them side by side. */
  const drawn = $derived(offered(info, wordsOf('wallpaper.design')));
  const designs = $derived(withAny(drawn, wordsOf('wallpaper.design')));
  /** Cards in rows that are full: nine (eight designs and Any) stand three and three and three, and an even number in pairs; Any is never alone on a line. */
  const across = $derived(designs.length % 3 === 0 ? 3 : designs.length % 2 === 0 ? 2 : 3);
  /** The four that `Any` shows, spread over the list so that the later designs are in it as well as the first. */
  const mixed = $derived(drawn.length <= 4 ? drawn : [0, 1, 2, 3].map((i) => drawn[Math.round((i * (drawn.length - 1)) / 3)]!));

  // The hue that the cards show is the thumb's while it moves, and then the setting's: the cards follow a drag at a few pictures a second, because each
  // is a picture that the core draws. In the stand-in the pictures are of hue 0 and are turned here (`WallPicture`); the program's are drawn turned.
  let moving = $state<number | null>(null);
  const follow = pace((value: number) => (moving = value), 160);
  const hue = $derived(moving ?? w.hue);
  const turn = $derived(info !== null && bridge().mock ? hue : 0);
  const onmove = (value: number | null) => {
    if (value === null) {
      follow.cancel();
      moving = null;
    } else follow.push(value);
  };
  /** The hue as the slider's text: the degrees, with their sign on either side of the middle, which is the picture as it was drawn. */
  const hueText = (value: number): string => t('wallpaper.hue.turned', { degrees: value === 0 ? '0' : `${value > 0 ? '+' : '−'}${Math.abs(value)}` });
  $effect(() => () => follow.cancel());
  const display = $derived(info?.displays[0] ?? s.displays[0]?.bounds);
  const shape = $derived(shapeOf(display));
  const statement = $derived(page.statement);

  /** What each card draws: the set it is in (the stored one, or the design's first), the colours of that set, and where its picture is. */
  const cards = $derived(
    Object.fromEntries(
      drawn.map((design) => {
        const palette = paletteFor(info, design, w.palette);
        const colours = coloursOf(info, design, palette, dark);
        const src = info ? bridge().paintUrl({ design, palette, dark, seed: w.seed, hue, ...pixelsOf(pictureWidth(300, ratio), shape) }) : '';
        return [design, { palette, colours, src }];
      }),
    ) as Record<string, { palette: WallpaperPalette; colours: readonly string[]; src: string }>,
  );

  /** `Ridges, rose, dark`: the whole name of a picture, for the card and for the line that says what is on the desktop. */
  const nameOf = (design: string, palette: string, isDarkOne: boolean): string =>
    t('wallpaper.say', {
      design: labelOf('wallpaper.design', design),
      colors: labelOf('wallpaper.palette', palette).toLowerCase(),
      scheme: t(isDarkOne ? 'wallpaper.dark' : 'wallpaper.light'),
    });
  const say = (design: string): string => nameOf(design, cards[design]?.palette ?? w.palette, dark);

  const sets = $derived(setsOf(info, w.design).map((set) => set.id as string));
  const paletteWords = $derived(sets.length > 0 ? sets.filter((word) => wordsOf('wallpaper.palette').includes(word)) : undefined);
  const paletteOn = $derived(paletteFor(info, w.design, w.palette));

  // On your desktop now ------------------------------------------------------------------------------------------------------------------

  const SAYS: Record<Exclude<Statement, 'ours' | 'unknown' | 'folder'>, [StringKey, StringKey]> = {
    alone: ['wallpaper.state.alone', 'wallpaper.state.alone.more'],
    drawing: ['wallpaper.state.drawing', 'wallpaper.state.drawing.more'],
    back: ['wallpaper.state.back', 'wallpaper.state.back.more'],
    other: ['wallpaper.state.other', 'wallpaper.state.other.more'],
    refused: ['wallpaper.state.refused', 'wallpaper.state.refused.more'],
    partly: ['wallpaper.state.partly', 'wallpaper.state.partly.more'],
    unchecked: ['wallpaper.state.unchecked', 'wallpaper.state.unchecked.more'],
    safe: ['wallpaper.state.safe', 'wallpaper.state.safe.more'],
    starting: ['wallpaper.state.starting', 'wallpaper.state.starting.more'],
    folderOther: ['wallpaper.state.folderOther', 'wallpaper.state.folderOther.more'],
    folderGone: ['wallpaper.state.folderGone', 'wallpaper.state.folderGone.more'],
    folderEmpty: ['wallpaper.state.folderEmpty', 'wallpaper.state.folderEmpty.more'],
    folderRefused: ['wallpaper.state.folderRefused', 'wallpaper.state.folderRefused.more'],
  };
  const MOST_SHOWN = 4;

  const up = $derived(info?.last[0]);
  const words = $derived.by((): [string, string] => {
    if (statement === 'unknown') return ['', ''];
    // A set the design lacks is drawn in its first (`paletteFor`), and the line says the set that is on the desktop.
    if (statement === 'ours') {
      return [up ? nameOf(up.design, paletteFor(info, up.design, up.palette), dark) : nameOf(w.design, paletteOn, dark), t('wallpaper.state.ours')];
    }
    // The name of the folder, and never the place of it: the core does not tell the page where it is.
    if (statement === 'folder') return [t('wallpaper.state.folder', { name: info?.folder ?? '' }), t('wallpaper.state.folder.more')];
    const [head, more] = SAYS[statement];
    return [t(head), t(more)];
  });

  /** A small picture of what each display shows, while it is WowOS's; while one is being drawn, the colours of what is coming stand in for it. */
  const pictures = $derived.by((): Shown[] => {
    if (!info || (statement !== 'ours' && statement !== 'drawing')) return [];
    const mark = desktopMark(info);
    const colours = cards[w.design]?.colours ?? coloursOf(info, w.design, paletteOn, dark);
    return info.displays.slice(0, MOST_SHOWN).flatMap((one, i) => {
      if (!one.ours && statement !== 'drawing') return [];
      const shapeOfOne = shapeOf(one);
      const px = pixelsOf(pictureWidth(176, ratio), shapeOfOne);
      const likeness = up ? { design: up.design, palette: up.palette, dark, seed: up.seed, ...px } : undefined;
      return [
        {
          key: String(i),
          // The core answers for a display only while it shows WowOS's picture, so this does not ask for any other.
          src: one.ours ? bridge().paintUrl({ now: i, ...px, likeness }, mark) : '',
          colours,
          shape: shapeOfOne,
          caption: info!.displays.length > 1 ? t('wallpaper.display', { number: i + 1 }) : '',
          busy: statement === 'drawing',
          // The stand-in's small picture is of hue 0, as its cards are; the program's is the desktop itself.
          turn: bridge().mock ? (up?.hue ?? 0) : 0,
        },
      ];
    });
  });

  const older = $derived(page.older);
  const restoreSays = $derived(
    page.restoreProblem === 'safe'
      ? 'wallpaper.restore.safe'
      : page.restoreProblem === 'nothing'
        ? 'wallpaper.row.restore.off'
        : page.restoreProblem
          ? 'wallpaper.restore.failed'
          : info !== null && !info.canRestore
            ? 'wallpaper.row.restore.off'
            : page.ownIsUp
              ? 'wallpaper.row.restore.own'
              : null,
  );
  /** What stands beside the button for the folder: why the last try did not end in one, else which folder is kept (by its name). */
  const folderSays = $derived(
    page.folderOutcome === 'busy'
      ? t('wallpaper.folder.busy')
      : page.folderOutcome === 'failed'
        ? t('wallpaper.folder.failed')
        : info?.folder
          ? t('wallpaper.folder.is', { name: info.folder })
          : '',
  );
</script>

<svelte:window onresize={() => (ratio = window.devicePixelRatio)} />

<!-- The picture of a card, and the sample of a set of colours: each fills the box that its part gives it. -->
{#snippet artOf(word: string)}
  {#if word === 'any'}
    <span class="mix">
      {#each mixed as design (design)}
        <span class="part"><WallPicture src={cards[design]?.src ?? ''} colours={cards[design]?.colours ?? []} {turn} /></span>
      {/each}
    </span>
  {:else}
    <WallPicture src={cards[word]?.src ?? ''} colours={cards[word]?.colours ?? []} {turn} />
  {/if}
{/snippet}
{#snippet sample(word: string)}
  <span class="pie" style:background={pieOf(coloursOf(info, w.design, word, dark)) || undefined}></span>
{/snippet}

<Group>
  <Row at="wallpaper.source" wide>
    <WallNow head={words[0]} more={words[1]} {pictures} />
  </Row>
</Group>

<Group>
  <Cards at="wallpaper.design" words={designs} {across} shape={String(shape)} {say} on={page.ring} onpick={(word) => page.putUp(word)} picture={artOf} />
  <Swatches at="wallpaper.palette" words={paletteWords} on={paletteOn} onpick={(word) => void page.choose([{ path: 'wallpaper.palette', value: word }])} {sample} />

  <Segments at="wallpaper.scheme" onpick={(word) => void page.choose([{ path: 'wallpaper.scheme', value: word }])} />
  <!-- The picture on the desktop is drawn again when the thumb is let go; the cards follow it on the way. -->
  <Slide at="wallpaper.hue" live={false} readout={hueText} {onmove} />
</Group>

<!-- The person's own pictures come right after the designs, as the other source of the wallpaper. How often, in what order and how they fit are drawn
     only while the folder is on the desktop: before that they would be three dimmed rows that give one reason. -->
<Group>
  <OpenButton at="wallpaper.folder" text="wallpaper.button.folder" disabled={page.choosing} run={() => void page.chooseFolder()}>
    {#snippet before()}
      <span class="reason" role="status">{folderSays}</span>
    {/snippet}
  </OpenButton>
  {#if here('wallpaper.every', s, app)}<Select at="wallpaper.every" />{/if}
  {#if here('wallpaper.shuffle', s, app)}<Toggle at="wallpaper.shuffle" />{/if}
  {#if here('wallpaper.fit', s, app)}<Segments at="wallpaper.fit" />{/if}
</Group>

<Group>
  <Segments at="wallpaper.change" />
  {#if here('wallpaper.displays', s, app)}<Segments at="wallpaper.displays" />{/if}
  {#if here('wallpaper.another', s, app)}
    <OpenButton at="wallpaper.another" text="wallpaper.button.another" byItself run={() => page.another()} />
  {/if}
  {#if here('wallpaper.previous', s, app)}
    <OpenButton at="wallpaper.previous" text="wallpaper.button.previous" byItself disabled={older === null} run={() => page.previous()}>
      {#snippet before()}
        <span class="reason">{info !== null && older === null ? t(w.change === 'day' ? 'wallpaper.row.previous.day' : 'wallpaper.row.previous.off') : ''}</span>
      {/snippet}
    </OpenButton>
  {/if}
</Group>

<Group>
  <Row at="wallpaper.save" wide>
    <WallSave
      ready={info !== null}
      what={nameOf(w.design, paletteOn, dark)}
      sizes={sizesFor(display)}
      size={page.size}
      onsize={(next) => (page.size = next)}
      saving={info?.saving ?? null}
      saved={info?.saved ?? null}
      outcome={page.outcome}
      onsave={() => void page.save()}
      onstop={() => void page.stop()}
      onshow={() => page.show()}
      describedby={noteId('wallpaper.save')}
    />
  </Row>
</Group>
<Aside>{t('wallpaper.save.about')}</Aside>

<Group>
  <OpenButton at="wallpaper.restore" text="wallpaper.button.restore" byItself disabled={!page.canRestore} run={() => void page.restore()}>
    {#snippet before()}
      <span class="reason" role="status">{restoreSays ? t(restoreSays) : ''}</span>
    {/snippet}
  </OpenButton>
</Group>
<!-- Under its row and in front of the page's closing note, and only while it is true: it stays after the putting back, which is when it is needed most. -->
{#if info?.spotlight}<Aside>{t('wallpaper.restore.spotlight')}</Aside>{/if}
<Aside>{t('wallpaper.restore.about')}</Aside>

<style>
  /* The card for `Any`: the first designs side by side in four parts, as if one of them were to be drawn. */
  .mix {
    display: grid;
    grid-template-columns: 1fr 1fr;
    grid-template-rows: 1fr 1fr;
    gap: 2px;
    width: 100%;
    height: 100%;
  }
  .part {
    display: block;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .pie {
    position: absolute;
    inset: 0;
    border-radius: 50%;
  }
  /* What the button beside it cannot do, or why it did not: short, and never so wide that it takes the room of the words of the row. */
  .reason {
    min-width: 0;
    max-width: 14em;
    overflow-wrap: anywhere;
    font-size: 12px;
    line-height: 1.35;
    text-align: right;
    color: var(--fg-dim);
  }

  /* In a narrow window a row lets its button drop below its words (see Row). What the button cannot do then stands on a line of its own after
     the button, and not squeezed between the words and the button. */
  @media (max-width: 620px) {
    .reason {
      order: 1;
      flex: 1 0 100%;
      max-width: none;
      text-align: left;
    }
    /* Out of the line, not out of the page: a place where something is said later must be there for it to be heard. */
    .reason:empty {
      position: absolute;
    }
  }

  @media (forced-colors: active) {
    /* A sample of the real colours of a set: the one place a contrast theme must not replace them. */
    .pie {
      forced-color-adjust: none;
    }
    .reason {
      color: CanvasText;
    }
  }
</style>
