// What marks an open app in the dock: a dot, a dash, or a dot for each of its windows. Pure, so that it can be tried without a page.

import type { DockApp, DockItem, DockMark, DockShelf, MarkColour, Scheme } from '../types';

/** The most dots that mark one app: a fourth window is no fourth dot, and the count is for the ear (`dockLabel`). */
export const MOST_DOTS = 3;

/** How many marks an app has under its icon: none when it is not running, else one, or one for each window up to `MOST_DOTS` when the mark says so. */
export function marksOf(mark: DockMark, app: Pick<DockApp, 'running' | 'windows'>): number {
  if (!app.running) return 0;
  return mark === 'windows' ? Math.max(1, Math.min(MOST_DOTS, app.windows.length)) : 1;
}

/**
 * What the mark of an item is, for the page that draws it: how many, and whether it shows at all. Only an app that is running has one, and only where the
 * person has not switched the marks off (`dock.showRunningDots`, the setting behind the choice `None`).
 */
export function markFor(item: DockItem, shown: boolean, mark: DockMark): { count: number; running: boolean } {
  if (item.kind !== 'app') return { count: 0, running: false };
  return { count: shown ? marksOf(mark, item) : 0, running: shown && item.running };
}

/**
 * The ring that a mark of the accent colour has. The ring of the other marks is the token `--mark-ring`, which is the opposite shade of the mark's colour
 * (a dark ring round light marks, a light one round dark marks) and is tuned for them; an accent colour is neither light nor dark, and over the brightest
 * picture that the limit lets through it fell to 1.5:1 against that ring. The accent of each scheme (`settings/accent.ts`: lighter than the panel on dark
 * glass, darker on light glass) stands out from the panel by 3:1 and not much more, so the ring has to be at least as far from it as the panel is,
 * which only a nearly solid ring of the opposite shade is: black at nine tenths on dark glass (3.9:1 at the weakest), and plain white on light glass, where
 * even the palest accent, darkened to 3:1, has 3.3:1 against it (`marks.contrast.test.ts`). It is always there, on any glass, because the accent has no picture-independent ground.
 */
export const ACCENT_RING: Readonly<Record<Scheme, string>> = {
  dark: 'rgb(0 0 0 / 0.9)',
  light: 'rgb(255 255 255)',
};

/**
 * The ring of the line between the icons where there is no shelf (a mark under an icon has a stronger one of its own, `BARE_MARK_RING`): the picture of the
 * desktop is the only ground, no tint of glass holds the line, so the ring is there on any ground. It is the ring that `--mark-ring` has on the clearest
 * glass (`app.css`).
 */
export const BARE_RING: Readonly<Record<Scheme, string>> = {
  dark: 'rgb(0 0 0 / 0.45)',
  light: 'rgb(255 255 255 / 0.7)',
};

/**
 * The ring that a mark itself has where there is no shelf: one, of the opposite shade and nearly whole. The picture of the desktop is the only ground there,
 * the colour of the text is chosen for the picture as a whole and not for the few pixels under one mark, and the picture may change from light to dark right
 * under it (stripes, checks, lines). A mark that has a ring this strong all round is told from it on any ground (`marks.contrast.test.ts`), so it is seen
 * also where the ground has its own shade; and on a ground of the ring's shade, which is what the colour of the text is chosen for, the ring cannot be seen and
 * the mark is a plain dot. (A second ring outside it, of the mark's own shade, made a target of every dot on every plain wallpaper.) An accent colour is
 * neither light nor dark, so its ring is whole.
 */
export const BARE_MARK_RING: Readonly<Record<MarkColour, Readonly<Record<Scheme, string>>>> = {
  auto: { dark: 'rgb(0 0 0 / 0.72)', light: 'rgb(255 255 255 / 0.8)' },
  accent: { dark: 'rgb(0 0 0)', light: 'rgb(255 255 255)' },
};

/** What the dock puts in `--mark-ring` of its root: the ring that is always there without a shelf, and nothing (the token of the glass stands) with one. */
export const bareRing = (shelf: DockShelf, scheme: Scheme): string | undefined => (shelf === 'none' ? BARE_RING[scheme] : undefined);

/** The ring of the marks as the value of a style: the token for the usual colour, the stronger ring of its own for the accent. */
export const ringFor = (colour: MarkColour, scheme: Scheme): string => (colour === 'accent' ? ACCENT_RING[scheme] : 'var(--mark-ring)');
