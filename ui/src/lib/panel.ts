import { bridge } from './bridge';
import { EDGE } from './panel-place';
import type { Anchor, MenuModel, PanelClosed, PanelPage, PanelRequest } from './types';

// Panels (menus, the control hub, today) are drawn in a separate window that the core places next
// to whatever opened them. These helpers hide the round trip.

/**
 * Pairs each panel's "closed" report with the call that opened it, whichever arrives first.
 * The report and the answer to `open_panel` travel by different routes (an event written into the
 * page, a reply to a request), so nothing orders them: a panel that is closed again at once can
 * report before the opener has its token. Without this the opener would wait for ever.
 */
export function createLedger() {
  const waiting = new Map<number, (value: string | null) => void>();
  const early = new Map<number, string | null>();
  return {
    closed(token: number, value: string | null): void {
      const resolve = waiting.get(token);
      if (resolve) {
        waiting.delete(token);
        resolve(value);
        return;
      }
      early.set(token, value);
      // The core reports a panel once, and only to the page that opened it, so every entry is
      // claimed by one `wait`. This cap is only a guard against a report that nobody claims.
      if (early.size > 16) early.delete(early.keys().next().value!);
    },
    wait(token: number): Promise<string | null> {
      if (early.has(token)) {
        const value = early.get(token) ?? null;
        early.delete(token);
        return Promise.resolve(value);
      }
      return new Promise((resolve) => waiting.set(token, resolve));
    },
  };
}

const ledger = createLedger();
let subscribed: Promise<unknown> | undefined;

function subscribe(): Promise<unknown> {
  subscribed ??= bridge().listen<PanelClosed>('panel://closed', (closed) => ledger.closed(closed.token, closed.value));
  return subscribed;
}

/** Who wants to know that a panel of theirs shows another of its pages, by the panel's token. */
const turning = new Map<number, (page: PanelPage['page']) => void>();
let hearing: Promise<unknown> | undefined;

/** Nothing waits for this: without it the panel opens as well, and only the light of a button stays where it was. */
function hear(): void {
  hearing ??= bridge()
    .listen<PanelPage>('panel://page', (turned) => turning.get(turned.token)?.(turned.page))
    .catch((error: unknown) => console.warn('panel: no listening for its pages', error));
}

/** Describes where `element` is, so the core can place a panel beside it. */
export function anchorOf(element: Element, side: Anchor['side'], align: Anchor['align']): Anchor {
  const r = element.getBoundingClientRect();
  return { rect: { x: r.left, y: r.top, width: r.width, height: r.height }, side, align };
}

/**
 * Opens a panel and resolves when it closes: with the id of the chosen menu item, or null if it
 * was dismissed. Opening a second panel closes the first, which then resolves with null.
 *
 * `onpage` is told each time a person turns the Control Hub to its other page by a tab, and not of the page that was asked for.
 */
export async function openPanel(request: PanelRequest, anchor: Anchor, onpage?: (page: PanelPage['page']) => void): Promise<string | null> {
  await subscribe();
  if (onpage) hear();
  const token = await bridge().invoke<number>('open_panel', { request, anchor });
  if (!onpage) return ledger.wait(token);
  turning.set(token, onpage);
  try {
    return await ledger.wait(token);
  } finally {
    turning.delete(token);
  }
}

export function openMenu(menu: MenuModel, anchor: Anchor): Promise<string | null> {
  return openPanel({ kind: 'menu', menu }, anchor);
}

/** Whether something happened beside the panel, in the room for its shadow: the window is larger than the panel by that, and takes the pointer there too. */
export function besidePanel(event: Pick<Event, 'composedPath'>, panel: EventTarget | null | undefined): boolean {
  return !!panel && !event.composedPath().includes(panel);
}

/** What the panel with the newest files of a folder answers when its button was pressed, which opens the folder. */
export const OPEN_FOLDER = 'folder';

/**
 * Shows the newest files of Downloads or of a folder that is kept in the dock, named by its id there, and resolves when the panel closes:
 * with `OPEN_FOLDER`, or null. Where the core cannot say soon enough what is in the folder it opens that instead, and there is no panel to
 * wait for.
 */
export async function openNewest(id: string, anchor: Anchor): Promise<string | null> {
  await subscribe();
  const token = await bridge().invoke<number | null>('open_newest', { id, anchor });
  return token === null ? null : ledger.wait(token);
}

/** A display this short is taken for a reading that cannot be right (a window that has not been given a size yet). */
const SHORTEST_DISPLAY = 200;

/**
 * The tallest a menu may be, in CSS pixels, so that one longer than the display scrolls instead of
 * running off it: the display's height less the margin a panel keeps from each edge. The core
 * clamps a panel to the display as well, and a menu that is already short enough is never cut.
 * Undefined when the height is not a usable number: then the menu is not limited at all.
 */
export function menuRoom(displayHeight: number | undefined): number | undefined {
  if (displayHeight === undefined || !Number.isFinite(displayHeight) || displayHeight < SHORTEST_DISPLAY) return undefined;
  return Math.floor(displayHeight - 2 * EDGE);
}
