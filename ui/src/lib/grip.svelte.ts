import { pace } from './pace';
import { echoes } from './slider';

// What a slider does with a hand and with the keys, apart from the component so that tests can run it: who holds the knob, what the slider shows
// meanwhile, what the core is told and when, and how long the knob waits for the core to agree. Where a pointer is on the travel is the
// component's business (`Slider.svelte`, `slider.ts`).

/** How long the knob keeps what it was asked for while it waits for the core to agree, if the core never does. */
export const HOLD = 600;
/** Each report is work for the core (brightness goes to the panel driver), so twenty a second at most. */
export const GAP = 50;

export class Grip {
  /** What the slider was last asked for. It is shown at once, and until the core says the same, instead of the core's older level. */
  asked = $state<number | null>(null);
  /** A pointer holds the knob. */
  held = $state(false);
  /** The pointer that holds the knob, if one does. Only that one moves it, and only until it is let go. */
  #pointer: number | null = null;
  #wait: ReturnType<typeof setTimeout> | undefined;
  // The newest always goes out in the end, and the last one the moment the knob is let go.
  readonly #reports;

  constructor(report: (level: number) => void, now?: () => number) {
    this.#reports = pace(report, GAP, now);
  }

  owns(pointer: number): boolean {
    return this.#pointer === pointer;
  }

  /** A pointer takes the knob. Beside the knob the level goes to `level`, where it was pressed; `on` the knob it stays as it is (`level`), and nothing is told. */
  take(pointer: number, level: number, on: boolean): void {
    // A new grab ends the wait on the last one, or its timer would let go of this drag halfway.
    clearTimeout(this.#wait);
    this.#pointer = pointer;
    this.held = true;
    if (on) this.asked = level;
    else this.#ask(level);
  }

  drag(pointer: number, level: number): void {
    // A hand that rests on the knob trembles without going anywhere: the same level is told once.
    if (this.owns(pointer) && level !== this.asked) this.#ask(level);
  }

  /** The pointer lets go. `value` is the core's level at that moment. */
  drop(pointer: number, value: number): void {
    if (!this.owns(pointer)) return;
    this.#pointer = null;
    this.held = false;
    // The last position always reaches the core.
    this.#reports.flush();
    // Let the confirmed level arrive before letting go, so the knob does not jump back.
    if (this.asked !== null && echoes(value, this.asked)) this.#release();
    else this.#wait = setTimeout(() => this.#release(), HOLD);
  }

  /** A key asks for a level. */
  step(level: number): void {
    clearTimeout(this.#wait);
    this.#ask(level);
    // Not while a pointer still holds the knob: its drag is what the knob shows, and letting go here would put it back at the core's level until
    // the pointer next moved.
    this.#wait = setTimeout(() => {
      if (this.#pointer === null) this.#release();
    }, HOLD);
  }

  /** The core says its level: once that is what was asked for it is the truth again. Not while a pointer still holds the knob. */
  heard(value: number): void {
    if (this.asked !== null && this.#pointer === null && echoes(value, this.asked)) this.#release();
  }

  /** The slider goes away: what still waits is told. */
  end(): void {
    clearTimeout(this.#wait);
    this.#reports.flush();
  }

  #ask(level: number): void {
    this.asked = level;
    this.#reports.push(level);
  }

  #release(): void {
    clearTimeout(this.#wait);
    this.asked = null;
  }
}
