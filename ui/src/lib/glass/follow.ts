// The light on the RIM of a sheet that follows the pointer. Never on the glass itself: text there would lose contrast. It costs no layout (the box is
// measured when the pointer comes and again every so often, not on every move), and at most one write a frame, which moves a lamp by `transform`.
// With fewer animations it is off.

/** How far outside a sheet the pointer still lights it, in pixels. */
export const REACH = 40;
/** How old the measured box may be before it is measured again while the pointer moves, in milliseconds. A sheet that moves is followed this closely. */
export const STALE_MS = 120;

export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Where the lamp goes for a pointer at (x, y) of the window, and whether it is close enough to light the sheet at all. */
export function lampAt(box: Box, x: number, y: number, reach = REACH): { near: boolean; x: number; y: number } {
  const near = x > box.left - reach && x < box.left + box.width + reach && y > box.top - reach && y < box.top + box.height + reach;
  return { near, x: x - box.left, y: y - box.top };
}

/**
 * Whether animations are off, as the root element says (`data-still`, which `startTaste` of `lib/taste.svelte.ts` keeps as `still()` says: Windows, or the
 * person's own choice). A surface passes `still` itself to `follow`, which asks it directly; this is what a plain caller has.
 */
export function stillNow(): boolean {
  return typeof document === 'undefined' || document.documentElement.hasAttribute('data-still');
}

export interface Follow {
  /** Tells it that the sheet moved or changed size, so the box is measured at the next move. */
  dirty(): void;
  stop(): void;
}

/**
 * Makes `lamp` follow the pointer and `host` say `data-lit` while the pointer is near it. `box` is the sheet. `scope` is what the pointer is heard on
 * (the window, for a bar or a dock, whose pointer is over the whole page). `still` says whether animations are off, asked at every move.
 */
export function follow(host: HTMLElement, lamp: HTMLElement, scope: Document | HTMLElement = document, still: () => boolean = stillNow): Follow {
  let box: Box | null = null;
  let measuredAt = -Infinity;
  let x = 0;
  let y = 0;
  let wanted = 0;
  let lit = false;
  let last = '';

  const measure = (now: number) => {
    if (box && now - measuredAt < STALE_MS) return box;
    const r = host.getBoundingClientRect();
    measuredAt = now;
    return (box = { left: r.left, top: r.top, width: r.width, height: r.height });
  };

  const frame = (now: number) => {
    wanted = 0;
    if (still()) return void off();
    const at = lampAt(measure(now), x, y);
    if (at.near !== lit) {
      lit = at.near;
      host.toggleAttribute('data-lit', lit);
    }
    if (at.near) {
      const move = `translate3d(${at.x.toFixed(1)}px, ${at.y.toFixed(1)}px, 0)`;
      if (move !== last) lamp.style.transform = last = move;
    }
  };
  const off = () => {
    if (lit) host.removeAttribute('data-lit');
    lit = false;
  };
  const onMove = (e: Event) => {
    const p = e as PointerEvent;
    // Animations were turned off while the light was on: it goes out at the next move.
    if (still()) return void off();
    x = p.clientX;
    y = p.clientY;
    if (!wanted) wanted = requestAnimationFrame(frame);
  };
  const onLeave = (e: Event) => {
    // Out of the page altogether, not into one of its elements.
    if ((e as MouseEvent).relatedTarget) return;
    cancelAnimationFrame(wanted);
    wanted = 0;
    off();
  };
  scope.addEventListener('pointermove', onMove, { passive: true });
  scope.addEventListener('pointerout', onLeave, { passive: true });
  return {
    dirty: () => (measuredAt = -Infinity),
    stop() {
      scope.removeEventListener('pointermove', onMove);
      scope.removeEventListener('pointerout', onLeave);
      cancelAnimationFrame(wanted);
      off();
    },
  };
}
