// A throttle for things a person can do faster than the core should hear about them: dragging a
// slider, holding an arrow key. Every send is a command to the core, and some of them (a setting is
// written to disk, brightness goes to the panel driver) are work.

/** What `pace` returns. */
export interface Pace<T> {
  /** Sends `value` now if the last send was `gap` or more ago, otherwise holds it (the newest only) for the rest of the gap. */
  push(value: T): void;
  /** Sends the value that is waiting, if there is one, now. Call it when the thumb is let go and when the control goes away. */
  flush(): void;
  /** Drops the value that is waiting. */
  cancel(): void;
}

/**
 * Lets a value through at most once every `gap` milliseconds: the first goes at once, later ones wait,
 * and the newest one always gets through in the end (a leading and trailing throttle).
 * `now` is the clock; tests with fake timers pass `Date.now` because those move `Date`.
 */
export function pace<T>(send: (value: T) => void, gap: number, now: () => number = () => performance.now()): Pace<T> {
  let last = Number.NEGATIVE_INFINITY;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let waiting: { value: T } | null = null;

  function go(value: T) {
    waiting = null;
    last = now();
    send(value);
  }

  return {
    push(value) {
      clearTimeout(timer);
      const wait = last + gap - now();
      if (wait <= 0) go(value);
      else {
        waiting = { value };
        timer = setTimeout(() => go(value), wait);
      }
    },
    flush() {
      clearTimeout(timer);
      if (waiting) go(waiting.value);
    },
    cancel() {
      clearTimeout(timer);
      waiting = null;
    },
  };
}
