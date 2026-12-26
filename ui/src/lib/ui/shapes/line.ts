// What every symbol is drawn with, so that the ones an area adds (`hub.ts`, `bar.ts`) look like the ones in Glyph.svelte.

/** The attributes of a stroked line on the 16 by 16 grid; a symbol that needs another width writes its own `stroke-width` after it. */
export const line = 'fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"';

/** A table of symbols: the name of each, and its drawing as the inside of an `<svg viewBox="0 0 16 16">`. */
export type Shapes = Readonly<Record<string, string>>;
