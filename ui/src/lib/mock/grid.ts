// How the App Grid is arranged, in the stand-in core. What the page sends is judged and tidied by the same rules as in the real one
// (`clean_grid` in `crates/wowos-shell/src/settings.rs`): each app once, wherever it is, and no folder without one.

import type { GridItem } from '../types';

const MAX_APPS = 2000;
const MAX_ID = 1024;
const MAX_NAME = 60;

const isText = (value: unknown): value is string => typeof value === 'string';
const isItem = (value: unknown): value is GridItem => {
  if (isText(value)) return true;
  const { name, apps } = (value ?? {}) as { name?: unknown; apps?: unknown };
  return isText(name) && Array.isArray(apps) && apps.every(isText);
};

/** What is kept of `items`, or an error when they are not of the right kind at all. */
export function tidyGrid(items: unknown): GridItem[] {
  if (!Array.isArray(items) || !items.every(isItem)) throw new Error('data did not match any variant of untagged enum GridItem');
  const seen = new Set<string>();
  const usable = (id: string) => {
    if (id === '' || id.length > MAX_ID || seen.size >= MAX_APPS || seen.has(id)) return false;
    seen.add(id);
    return true;
  };
  return items.flatMap((item): GridItem[] => {
    if (isText(item)) return usable(item) ? [item] : [];
    const apps = item.apps.filter(usable);
    const name = Array.from(item.name.replace(/\p{Cc}/gu, '')).slice(0, MAX_NAME).join('').trim();
    return apps.length > 0 ? [{ name, apps }] : [];
  });
}
