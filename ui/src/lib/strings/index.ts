import { en } from './en';
import type { appearanceEn } from './en/appearance';
import type { barEn } from './en/bar';
import type { dockEn } from './en/dock';
import type { gridEn } from './en/grid';
import type { searchEn } from './en/search';
import type { settingsEn } from './en/settings';
import type { stylesEn } from './en/styles';
import type { wallpaperEn } from './en/wallpaper';

/**
 * Every key there is. `en` is the table every surface has; the Settings window has eight more (`en/settings.ts`, `appearance.ts`, `wallpaper.ts`,
 * `dock.ts`, `bar.ts`, `grid.ts`, `search.ts`, `styles.ts`) that only it loads (`strings/settings.ts` adds them with `addStrings`). They are only
 * types here: nothing of them is bundled into a surface that does not import them.
 */
export type StringKey =
  | keyof typeof en
  | keyof typeof settingsEn
  | keyof typeof appearanceEn
  | keyof typeof wallpaperEn
  | keyof typeof dockEn
  | keyof typeof barEn
  | keyof typeof gridEn
  | keyof typeof searchEn
  | keyof typeof stylesEn;

// One table per language. English is complete; others fall back to it key by key.
const tables: Record<string, Partial<Record<StringKey, string>>> = { en };

let active: Partial<Record<StringKey, string>> = en;

/** The tables that a window adds to the common one, English: what `t` finds when neither the chosen language nor `en` has the key. */
const added: Partial<Record<string, string>> = {};

export function setLanguage(tag: string): void {
  active = tables[tag] ?? tables[tag.split('-')[0] ?? ''] ?? en;
}

/** Makes the words of a table that only one window loads known to `t`. A key that `en` has is not replaced. */
export function addStrings(table: Readonly<Record<string, string>>): void {
  Object.assign(added, table);
}

/**
 * Looks up interface text. `{name}` placeholders are filled from `values`; one that has no value
 * stays as it is (`forceQuit.shared` keeps `{others}` for the core to fill).
 *
 * The text is read once, left to right, and the value goes in through a function. Two things
 * depend on that, because values are often what a person typed or what another program calls
 * itself: a `$` in a value is not a replacement pattern (`$&` or `$$` would be rewritten by
 * `replace`), and a value that looks like a placeholder, such as an app named "{count}", is not
 * filled a second time.
 *
 * A key of a table that was not added (a window asking for words it did not load) answers the key itself, so that the mistake can be seen and
 * heard; a test keeps the other windows from asking for such a key.
 */
export function t(key: StringKey, values?: Record<string, string | number>): string {
  const text: string = (active as Partial<Record<string, string>>)[key] ?? (en as Record<string, string>)[key] ?? added[key] ?? key;
  if (!values) return text;
  return text.replace(/\{(\w+)\}/g, (whole, name: string) =>
    Object.prototype.hasOwnProperty.call(values, name) ? String(values[name]) : whole,
  );
}
