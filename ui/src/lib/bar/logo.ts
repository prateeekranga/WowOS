// The mark at the left end of the menu bar, and what a click on it opens.

import type { StringKey } from '../strings';
import type { GlyphName } from '../ui/Glyph.svelte';
import type { BarLogo, LogoOpens } from '../types';

/** The symbol of each mark. The arch is the one the bar has always had, `logo`; the other five are the bar's own (`lib/ui/shapes/bar.ts`). */
export const LOGO_GLYPH: Readonly<Record<BarLogo, GlyphName>> = {
  arch: 'logo',
  bay: 'bay',
  lantern: 'lantern',
  tide: 'tide',
  compass: 'compass',
  knot: 'knot',
};

/** The marks, in the order Settings shows them (the table's). */
export const LOGOS: readonly BarLogo[] = ['arch', 'bay', 'lantern', 'tide', 'compass', 'knot'];

/** The action of the core that a click on the mark runs, or null when it opens its menu, which the bar draws itself. A right-click opens the menu in every case. */
export const OPENS_ACTION: Readonly<Record<LogoOpens, string | null>> = {
  menu: null,
  search: 'open-search',
  apps: 'open-grid',
  allWindows: 'open-overview',
};

/** The name of the mark for a screen reader when a click does not open its menu: it says what happens. */
export const OPENS_NAME: Readonly<Record<Exclude<LogoOpens, 'menu'>, StringKey>> = {
  search: 'bar.logo.search',
  apps: 'bar.logo.apps',
  allWindows: 'bar.logo.allWindows',
};
