import type { Peek } from '../types';
import { openProblem } from './files';

// The look at what is chosen, for the pane beside Search's list. The core reads the file (`peek_file`, `src-tauri/src/peek.rs`); this decides when
// to ask, and which answer to believe. The pane never makes typing wait: nothing is asked while the choice is still moving, one question is
// asked at a time (the core reads two files at most), and an answer for a row that is not the chosen one any more is dropped without a word.

/** How long a row must stay chosen before a look at it is asked for, in milliseconds: an arrow key held down passes over rows and asks for none. */
export const REST = 120;

/** How many answers are kept, so that going back over rows does not read the same file again. */
const KEPT = 24;

/** The file that is chosen: the key of its row, and the list and place in it that `peek_file` names it by. */
export interface Chosen {
  key: string;
  set: number;
  row: number;
}

/** What the pane knows of the chosen file besides what its row says. */
export type Look =
  /** Nothing is chosen that has a look, or the look has not been asked for yet and the pane shows what the row says. */
  | { is: 'none' }
  /** The answer. */
  | { is: 'here'; peek: Peek }
  /** The file is not there any more. */
  | { is: 'gone' };

/** Whether an error of `peek_file` is the file being gone; the others (a list that has moved on, finding files switched off, a failure) mean no look. */
export const wasGone = (error: unknown): boolean => openProblem(error) === 'gone';

export class Peeker {
  /** The look for the chosen row: always for `#for`, and `none` until the answer comes. */
  look = $state.raw<Look>({ is: 'none' });

  /** The key of the row the look is for. State, so that a pane that draws the look is told when it is for another row. */
  #for = $state<string | null>(null);
  /** The number of what was asked for last; an answer with another number is for a row that was passed. */
  #ask = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;
  readonly #kept = new Map<string, Peek>();
  readonly #send: (set: number, row: number) => Promise<Peek>;
  readonly #rest: number;

  constructor(send: (set: number, row: number) => Promise<Peek>, rest = REST) {
    this.#send = send;
    this.#rest = rest;
  }

  /** The key of the row that the look is for. */
  get at(): string | null {
    return this.#for;
  }

  /**
   * The chosen row is this file, or none (null): the look follows. A row that has stayed chosen for the rest is asked about, and the one before it
   * is not any more. The same row again changes nothing.
   */
  follow(chosen: Chosen | null): void {
    if ((chosen?.key ?? null) === this.#for) return;
    clearTimeout(this.#timer);
    this.#ask++;
    this.#for = chosen?.key ?? null;
    const known = chosen ? this.#kept.get(chosen.key) : undefined;
    this.look = known ? { is: 'here', peek: known } : { is: 'none' };
    if (!chosen || known) return;
    this.#timer = setTimeout(() => this.#asked(chosen), this.#rest);
  }

  /** Forgets everything, for a Search that is put away: nothing of the files stays for the next time. */
  clear(): void {
    clearTimeout(this.#timer);
    this.#ask++;
    this.#for = null;
    this.#kept.clear();
    this.look = { is: 'none' };
  }

  #asked(chosen: Chosen): void {
    const ask = ++this.#ask;
    this.#send(chosen.set, chosen.row).then(
      (peek) => {
        if (ask !== this.#ask) return;
        this.#keep(chosen.key, peek);
        this.look = { is: 'here', peek };
      },
      (error: unknown) => {
        if (ask !== this.#ask) return;
        this.look = wasGone(error) ? { is: 'gone' } : { is: 'none' };
      },
    );
  }

  #keep(key: string, peek: Peek): void {
    this.#kept.set(key, peek);
    if (this.#kept.size > KEPT) this.#kept.delete(this.#kept.keys().next().value!);
  }
}
