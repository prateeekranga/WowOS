// What each card of the page Appearance draws: the small desktop (`art/Mini.svelte`) with the choice of the card in it, and the rest as the page
// has it now, so that a person sees what one choice does to what they have. Pure, so that it can be tried without a screen.

import type { BarLook, DockShelf, GlassStep, Material, Scheme, Settings } from '../types';
import { accentsFor, type Accents } from './accent';
import { STYLES, valuesOf, type StyleName } from './styles';
import { entryOf } from './table';

type Chosen = Settings['appearance'];

/** The three pieces of the small desktop, each in dark glass (light text) or in light glass. */
export type Schemes = Record<'bar' | 'menu' | 'shelf', Scheme>;

export interface MiniProps {
  material: Material;
  step: GlassStep;
  schemes: Schemes;
  theme: Scheme;
  /** A card for a whole style says more: a strength of its own for the bar and the dock, their shape, and the accent colour. */
  steps?: Partial<Record<keyof Schemes, GlassStep>>;
  bar?: { look: BarLook; height: number };
  dock?: { size: number; shelf: DockShelf; edgeGap: number; roundness: number; spacing: number };
  accents?: Accents;
}

/** Which card is asked for: the kind of glass, its strength, or the colour of the text. */
export type Card = 'material' | 'glass' | 'text';

const all = (scheme: Scheme): Schemes => ({ bar: scheme, menu: scheme, shelf: scheme });
const other = (scheme: Scheme): Scheme => (scheme === 'dark' ? 'light' : 'dark');

/**
 * The glass that the text colour asks for: light text goes on dark glass, dark text on light glass, and automatic is the theme of Windows (it is
 * the wallpaper that decides for the bar and the dock, but a card cannot know the wallpaper, and one scheme is what most people see).
 */
export function schemeOfText(text: Chosen['text'], theme: Scheme): Scheme {
  return text === 'light' ? 'dark' : text === 'dark' ? 'light' : theme;
}

/**
 * The strength a card of the kind of glass is drawn at. Solid glass has no kind to show (liquid and frosted are the same flat panel), so a person
 * who has chosen it still sees the difference between the two cards, at the usual strength.
 */
export function strengthForKind(step: GlassStep): GlassStep {
  return step === 'solid' ? 'standard' : step;
}

/**
 * The props of the small desktop for one card. The card's own choice is the word; the other two are what is chosen now. The card for `Automatic`
 * text shows the two kinds of glass side by side, the dock in the one the menus are not in, because it is the wallpaper that decides for the dock
 * and Windows for the menus.
 */
export function miniOf(card: Card, word: string, chosen: Chosen, theme: Scheme): MiniProps {
  const now = schemeOfText(chosen.text, theme);
  switch (card) {
    case 'material':
      return { material: word as Material, step: strengthForKind(chosen.glass), schemes: all(now), theme };
    case 'glass':
      return { material: chosen.material, step: word as GlassStep, schemes: all(now), theme };
    case 'text': {
      const step = strengthForKind(chosen.glass);
      if (word === 'auto') return { material: chosen.material, step, schemes: { bar: theme, menu: theme, shelf: other(theme) }, theme };
      return { material: chosen.material, step, schemes: all(schemeOfText(word as Chosen['text'], theme)), theme };
    }
  }
}

/** The small desktop as the person has it now, in the strength they have chosen, solid included: the picture of the first step of the welcome. */
export function miniNow(chosen: Chosen, theme: Scheme): MiniProps {
  return { material: chosen.material, step: chosen.glass, schemes: all(schemeOfText(chosen.text, theme)), theme };
}

/**
 * The props of the small desktop for the card of a ready-made style: the style's own glass, text, accent, menu bar and dock, from the list it sets
 * (`styles.ts`). `theme` is the scheme of the page. The scene behind is the one the style is made for, whether or not the tick `Also change the
 * wallpaper` is set: a day for Clear Day and Paper, a night for Ink, the page's own for the rest, so that the six cards are six pictures and not one
 * night six times. Text that follows the wallpaper follows that one.
 */
export function styleMini(style: StyleName, theme: Scheme): MiniProps {
  const values = valuesOf(style);
  const own = STYLES[style].picture;
  const behind: Scheme = own !== null && own.scheme !== 'theme' ? own.scheme : theme;
  const text = values['appearance.text'] as Chosen['text'];
  const scheme = schemeOfText(text, behind);
  const colour = entryOf('appearance.accent')?.colours?.[values['appearance.accent'] as string];
  const strength = (word: unknown): GlassStep | undefined => (word === 'same' ? undefined : (word as GlassStep));
  const steps: MiniProps['steps'] = {};
  const barStep = strength(values['bar.glass']);
  const shelfStep = strength(values['dock.glass']);
  if (barStep) steps.bar = barStep;
  if (shelfStep) steps.shelf = shelfStep;
  return {
    material: values['appearance.material'] as Material,
    step: values['appearance.glass'] as GlassStep,
    schemes: all(scheme),
    theme: behind,
    ...(Object.keys(steps).length > 0 ? { steps } : {}),
    bar: { look: values['bar.look'] as BarLook, height: values['bar.height'] as number },
    dock: {
      size: values['dock.size'] as number,
      shelf: values['dock.shelf'] as DockShelf,
      edgeGap: values['dock.edgeGap'] as number,
      roundness: values['dock.roundness'] as number,
      spacing: values['dock.spacing'] as number,
    },
    ...(colour ? { accents: accentsFor(colour) } : {}),
  };
}
