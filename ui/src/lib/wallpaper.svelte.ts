// What the Wallpaper page keeps and does, apart from drawing it: what the core last said, what the page has asked for and is waiting on, the walk
// back through the pictures, the copy that is being saved. It is a class of its own so that the click can be tried in a test without a screen:
// five designs clicked in a row, a refusal, an answer that was already on its way, a core that never answers.
//
// A click has to feel answered at once although drawing and Windows take a second. The core says `drawing` only when it is asked or when a job
// ends, so the page knows for itself that it has asked (`waiting`) and which card it was (`asked`), and says so until the core's own word is there.

import { act } from './settings/act';
import { change as writeChanges, type Change } from './settings/change.svelte';
import { entryOf, wordsOf } from './settings/table';
import type { Settings, WallpaperInfo, WallpaperMade, WallpaperSaveSize } from './types';
import {
  askWallpaper,
  changesFor,
  choosePictures,
  learnWallpaper,
  olderOne,
  ownIsUp,
  putBack,
  ringOn,
  saveCopy,
  showSaved,
  statementOf,
  stopSaving,
  type Chosen,
  type Refusal,
  type Statement,
  type Walk,
} from './wallpaper';

/**
 * An answer that was on its way when the click was made can say `idle` a moment after it, which does not mean the picture is done: it counts only
 * after this long. It can also be the only answer there is, since putting a picture back can take less than that: the core is asked once more then.
 */
export const GRACE_MS = 300;
/** After this long without an answer the page asks the core what is so, once, and goes by that. */
export const GIVE_UP_MS = 12_000;
/** How long the ring is kept on the card that was clicked after the core has taken the change: the settings come with a message of their own, and the ring must not jump back if it is late. */
export const RING_HOLD_MS = 1500;

/** What the page needs from outside: the settings it sits on, and the ways to write and to ask. The defaults are the real ones; a test gives its own. */
export interface Deps {
  wallpaper(): Settings['wallpaper'];
  write(changes: Change[]): Promise<boolean>;
  /** Another One: a new seed (the core does nothing unless the source is drawn). */
  another(): void;
  ask(): Promise<WallpaperInfo | null>;
  learn(told: (info: WallpaperInfo) => void): () => void;
  save(size: WallpaperSaveSize): Promise<Refusal | null>;
  stopSaving(): Promise<Refusal | null>;
  putBack(): Promise<Refusal | null>;
  showSaved(): Promise<Refusal | null>;
  /** Has the person choose a folder of their own pictures, in Windows' own window. */
  chooseFolder(): Promise<Chosen>;
  now(): number;
}

const real = (wallpaper: () => Settings['wallpaper']): Deps => ({
  wallpaper,
  write: writeChanges,
  another: () => act('next-wallpaper'),
  ask: askWallpaper,
  learn: learnWallpaper,
  save: saveCopy,
  stopSaving,
  putBack,
  showSaved,
  chooseFolder: choosePictures,
  now: () => Date.now(),
});

/**
 * Whether the settings could take a picture of the core's list: its words are known, its seed is in range and its hue is one that the table has
 * (otherwise the core would refuse the whole change).
 */
export const usable = (made: WallpaperMade): boolean => {
  const turn = entryOf('wallpaper.hue');
  const step = turn?.step ?? 1;
  const turned = Number.isInteger(made.hue) && made.hue >= (turn?.min ?? 0) && made.hue <= (turn?.max ?? 0) && made.hue % step === 0;
  return (
    wordsOf('wallpaper.design').includes(made.design) &&
    wordsOf('wallpaper.palette').includes(made.palette) &&
    made.seed >= 1 &&
    made.seed <= 1_000_000 &&
    turned
  );
};

export class WallpaperPage {
  #deps: Deps;
  #since = 0;
  #giveUp: ReturnType<typeof setTimeout> | undefined;
  #stopAsked = false;
  /** The settings of this page as they were the last time they were looked at, to see that somebody else changed them (Undo, Reset). */
  #seen: string | undefined;
  #backSince = 0;
  #backGiveUp: ReturnType<typeof setTimeout> | undefined;
  #tooEarly: ReturnType<typeof setTimeout> | undefined;
  /** Counts the waits, so that a click that is refused late does not end the wait of a click after it. */
  #turn = 0;

  /** What the core last said. Null until it has said anything. */
  info = $state<WallpaperInfo | null>(null);
  /** A picture has been asked for and the core has not said that it is done. */
  waiting = $state(false);
  /** The old picture has been asked for and the core has not said that it is back. */
  backing = $state(false);
  /** The design that was clicked, until the settings say it (or the core refuses it). */
  asked = $state<string | null>(null);
  /** The size of the copy that the next Save a Copy writes. It is no setting. */
  size = $state<WallpaperSaveSize>('display');
  /** What came of the last try to save, when it did not end in a file. */
  outcome = $state<'stopped' | 'failed' | 'busy' | null>(null);
  restoreProblem = $state<Refusal | null>(null);
  /** Where Previous One has got to. */
  walk = $state<Walk | null>(null);
  /** Windows' own window for choosing a folder is open. The button waits for it, since the core would refuse a second one as busy. */
  choosing = $state(false);
  /** What came of the last try to choose a folder, when the window did not end in one: another is open already, or the folder could not be used. */
  folderOutcome = $state<'busy' | 'failed' | null>(null);

  constructor(wallpaper: () => Settings['wallpaper'], deps: Partial<Deps> = {}) {
    this.#deps = { ...real(wallpaper), ...deps };
  }

  /** Starts listening to the core; returns what stops it (and any wait that is still running). */
  start(): () => void {
    const stop = this.#deps.learn((info) => this.told(info));
    return () => {
      stop();
      clearTimeout(this.#giveUp);
      clearTimeout(this.#backGiveUp);
      clearTimeout(this.#tooEarly);
    };
  }

  get statement(): Statement {
    return statementOf(this.#deps.wallpaper(), this.info, this.waiting, this.backing);
  }

  get ring(): string | null {
    return ringOn(this.#deps.wallpaper(), this.info, this.waiting, this.asked);
  }

  /**
   * The picture that Previous One goes to, with where the walk will be then; null while there is none, and while a new picture is drawn every day: the
   * picture of a day is made from the number of the picture and the day, so the number that is kept would not bring back what was up.
   */
  get older(): ReturnType<typeof olderOne> {
    return this.info && this.#deps.wallpaper().change !== 'day' ? olderOne(this.info.last, this.walk, usable) : null;
  }

  /** Whether the button that puts the old picture back can be used: the core has one, and it would change what a display shows. */
  get canRestore(): boolean {
    return this.info !== null && this.info.canRestore && !this.ownIsUp;
  }

  /** The core keeps an old picture, and the person's own is up (see `ownIsUp`), which the row says beside its button. */
  get ownIsUp(): boolean {
    return ownIsUp(this.#deps.wallpaper(), this.info, this.waiting);
  }

  // What the core says --------------------------------------------------------------------------------------------------------------------

  told(next: WallpaperInfo): void {
    const before = this.info;
    this.info = next;
    if (this.waiting && next.state !== 'drawing' && this.#counts(this.#since)) this.#stopWaiting();
    // Put back: there is nothing left to put back (or it went wrong, and the page says so).
    if (this.backing && (!next.canRestore || next.state === 'refused') && this.#counts(this.#backSince)) this.#stopBacking();
    // A copy was being written and is not any more: it ended in a file (the name is new), or it was stopped, or it did not work.
    if (before?.saving && !next.saving) this.outcome = next.saved !== null && next.saved !== before.saved ? null : this.#stopAsked ? 'stopped' : 'failed';
  }

  /** Whether an answer that comes now is one to what was asked at `since`. One that is too early is not lost: the core is asked again when it would count. */
  #counts(since: number): boolean {
    const left = since + GRACE_MS - this.#deps.now();
    if (left <= 0) return true;
    clearTimeout(this.#tooEarly);
    this.#tooEarly = setTimeout(() => void this.#deps.ask().then((next) => next && this.told(next)), left);
    return false;
  }

  /**
   * The settings changed (or this is the first look at them). The ring is theirs again once they say what was clicked. And a change that the page
   * did not make, which a reset or an undo of the window does, that leaves the wallpaper to WowOS's drawing, is a picture to be drawn: the page says so.
   */
  settled(): void {
    const wallpaper = this.#deps.wallpaper();
    if (this.asked !== null && wallpaper.source === 'drawn' && wallpaper.design === this.asked) this.asked = null;
    const now = JSON.stringify(wallpaper);
    const elsewhere = this.#seen !== undefined && now !== this.#seen;
    this.#seen = now;
    if (elsewhere && wallpaper.source === 'drawn' && this.info?.state !== 'safe' && !this.waiting) this.#wait();
  }

  #wait(): number {
    this.waiting = true;
    this.#since = this.#deps.now();
    clearTimeout(this.#giveUp);
    this.#giveUp = setTimeout(() => {
      void this.#deps.ask().then((next) => {
        if (next) this.info = next;
        this.#stopWaiting();
      });
    }, GIVE_UP_MS);
    return ++this.#turn;
  }

  /** Ends the wait; given the number of a wait, only if no later one has begun. */
  #stopWaiting(turn?: number): void {
    if (turn !== undefined && turn !== this.#turn) return;
    this.waiting = false;
    clearTimeout(this.#giveUp);
  }

  // What the person does ----------------------------------------------------------------------------------------------------------------

  /**
   * Writes settings of this page as one change. Nothing is asked of the core when nothing would change. `ring` is the card to ring at once. While
   * the wallpaper is WowOS's after the change, the page says that it is drawing (except in the mode that sets nothing).
   */
  async choose(changes: Change[], ring: string | null = null): Promise<void> {
    const now = this.#deps.wallpaper() as Record<string, unknown>;
    const next: Record<string, unknown> = { ...now };
    for (const one of changes) next[one.path.slice('wallpaper.'.length)] = one.value;
    if (Object.keys(next).every((key) => next[key] === now[key])) return;
    await this.#write(changes, ring, next.source === 'drawn');
  }

  /** Writes, and waits for the picture when one is to come. */
  async #write(changes: Change[], ring: string | null, drawn: boolean): Promise<void> {
    const turn = drawn && this.info?.state !== 'safe' ? this.#wait() : undefined;
    if (ring !== null) this.asked = ring;
    const made = await this.#deps.write(changes);
    if (!made) {
      if (turn !== undefined) this.#stopWaiting(turn);
      if (this.asked === ring) this.asked = null;
    } else if (ring !== null) {
      setTimeout(() => {
        if (this.asked === ring) this.asked = null;
      }, RING_HOLD_MS);
    }
  }

  /** A click on a card: the design and the source in one change, so that it is on the desktop. */
  putUp(design: string): void {
    const now = this.#deps.wallpaper();
    if (now.source === 'drawn' && now.design === design) {
      // Nothing would change. While the picture on the desktop is not WowOS's (another one was chosen in Windows, or the last change failed) a click
      // on the design that is chosen already is a wish for that very picture all the same: the core takes the source written once more as that, in
      // these two states only (`Engine::chosen_again` of `src-tauri/src/wallpapers.rs`).
      if (this.info?.state === 'other' || this.info?.state === 'refused') void this.#write([{ path: 'wallpaper.source', value: 'drawn' }], design, true);
      return;
    }
    void this.choose(
      [
        { path: 'wallpaper.design', value: design },
        { path: 'wallpaper.source', value: 'drawn' },
      ],
      design,
    );
  }

  another(): void {
    if (this.#deps.wallpaper().source !== 'drawn') return;
    if (this.info?.state !== 'safe') this.#wait();
    this.#deps.another();
  }

  previous(): void {
    const older = this.older;
    if (!older) return;
    this.walk = older.walk;
    void this.choose(changesFor(older.target));
  }

  async restore(): Promise<void> {
    this.restoreProblem = null;
    this.backing = true;
    this.#backSince = this.#deps.now();
    clearTimeout(this.#backGiveUp);
    this.#backGiveUp = setTimeout(() => {
      void this.#deps.ask().then((next) => {
        if (next) this.info = next;
        this.#stopBacking();
      });
    }, GIVE_UP_MS);
    this.restoreProblem = await this.#deps.putBack();
    if (this.restoreProblem) this.#stopBacking();
  }

  #stopBacking(): void {
    this.backing = false;
    clearTimeout(this.#backGiveUp);
  }

  async save(): Promise<void> {
    this.outcome = null;
    this.#stopAsked = false;
    const why = await this.#deps.save(this.size);
    if (why) this.outcome = why === 'busy' ? 'busy' : 'failed';
  }

  async stop(): Promise<void> {
    this.#stopAsked = true;
    await this.#deps.stopSaving();
  }

  show(): void {
    void this.#deps.showSaved();
  }

  /** The button that has the person choose a folder of their own pictures; the core keeps it and puts the pictures on the desktop. */
  async chooseFolder(): Promise<void> {
    if (this.choosing) return;
    this.folderOutcome = null;
    this.choosing = true;
    const done = await this.#deps.chooseFolder();
    this.choosing = false;
    this.folderOutcome = done === 'busy' || done === 'failed' ? done : null;
  }
}
