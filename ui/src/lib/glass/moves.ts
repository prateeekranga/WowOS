// A sheet that lies in the picture of a window (the shelf of the dock) is moved by the transitions of what carries it: the dock slides away, the shelf
// slides along when an icon comes. Nothing calls the loop that moves the shelf then, so the sheet is measured on every frame of such a transition, and
// not otherwise: when nothing moves, nothing is asked for, not even a frame.

/** The properties of a transition that can move or resize a box. Of the others (a colour, an opacity) the sheet is no wiser. */
const MOVES = /^(inset|top|left|right|bottom|width|height|margin|padding|translate|scale|transform)/;

const CAPTURE = { capture: true };

type Scope = Pick<Document, 'addEventListener' | 'removeEventListener'>;

/**
 * Calls `measure` on every frame while a transition that can move `host` runs on `host` or on anything that holds it, and once in the frame where the
 * last of them ends. The events are heard in the capture phase on the page, so a transition of any element above the host is heard.
 * Returns the function that stops it.
 */
export function followMoves(host: Node, measure: () => void, scope: Scope = document): () => void {
  let running = 0;
  let loop = 0;
  const step = () => {
    measure();
    // A transition of an element that went from the page ends without a word: do not measure for ever.
    if (host.isConnected === false) running = 0;
    loop = running > 0 ? requestAnimationFrame(step) : 0;
  };
  const mine = (e: Event) => {
    const { target, propertyName } = e as Event & { propertyName?: string };
    return typeof propertyName === 'string' && MOVES.test(propertyName) && !!(target as Node | null)?.contains?.(host);
  };
  const start = (e: Event) => {
    if (!mine(e)) return;
    running++;
    if (!loop) loop = requestAnimationFrame(step);
  };
  const end = (e: Event) => {
    if (mine(e) && running > 0) running--;
  };
  scope.addEventListener('transitionrun', start, CAPTURE);
  scope.addEventListener('transitionend', end, CAPTURE);
  scope.addEventListener('transitioncancel', end, CAPTURE);
  return () => {
    scope.removeEventListener('transitionrun', start, CAPTURE);
    scope.removeEventListener('transitionend', end, CAPTURE);
    scope.removeEventListener('transitioncancel', end, CAPTURE);
    cancelAnimationFrame(loop);
    loop = 0;
    running = 0;
  };
}
