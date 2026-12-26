// What a screen reader is told about a list that changes under the person's hands: Search results and
// App Grid matches. The text goes in a visually hidden `role="status"` line that is always on the page.

import { t, type StringKey } from './strings';

/** The words for one list: nothing found, one found, several found, and which one Enter would take. */
export interface ListWords {
  none: StringKey;
  one: StringKey;
  many: StringKey;
  best: StringKey;
}

/** The words of Search's list. */
export const searchWords: ListWords = { none: 'search.empty', one: 'search.count.one', many: 'search.count', best: 'search.best' };

/** The words of the App Grid's list. */
export const gridWords: ListWords = { none: 'search.empty', one: 'grid.count.one', many: 'grid.count', best: 'grid.best' };

/** "5 results. Best match: Notes": what the hidden status line says once the person has stopped typing. */
export function matchesText(count: number, best: string | undefined, words: ListWords): string {
  if (count <= 0) return t(words.none);
  const how = t(count === 1 ? words.one : words.many, { count });
  return best ? `${how}. ${t(words.best, { name: best })}` : how;
}

/** How long typing must pause before the count is said, so it does not talk over the characters being echoed. */
export const ANNOUNCE_DELAY = 350;

/** How long the line is empty before the same words are put in again, so that a screen reader takes them for new ones. */
export const SAY_AGAIN = 60;

/** What `createAnnouncer` returns. */
export interface Announcer {
  /** Says `text` once `delay` ms pass with no newer call to `later` or `now`. A newer text replaces a waiting one. */
  later(text: string): void;
  /**
   * Says `text` at once and drops whatever was waiting, so an old count cannot come after a newer message. The same words as last time are
   * said again, after a moment without any: a line that stays as it is says nothing.
   */
  now(text: string): void;
  /** Drops what is waiting. Call it when the page is torn down or hidden. */
  cancel(): void;
}

/**
 * The debouncing behind a status line. `say` stores the text where the page shows it (a `$state`).
 * Use `later` for a count that follows typing and `now` for a message about something the person just did
 * (a page turn, "Copied"). Pass an empty text to clear the line.
 */
export function createAnnouncer(say: (text: string) => void, delay: number = ANNOUNCE_DELAY): Announcer {
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** What the line has now. */
  let last = '';
  const stop = () => {
    clearTimeout(timer);
    timer = undefined;
  };
  const put = (text: string) => say((last = text));
  const after = (ms: number, text: string) => {
    timer = setTimeout(() => {
      timer = undefined;
      put(text);
    }, ms);
  };
  return {
    later(text) {
      stop();
      after(delay, text);
    },
    now(text) {
      stop();
      const again = text !== '' && text === last;
      put(again ? '' : text);
      if (again) after(SAY_AGAIN, text);
    },
    cancel: stop,
  };
}
