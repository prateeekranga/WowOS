import { describe, expect, it } from 'vitest';
import { besidePanel, createLedger, menuRoom } from './panel';
import { component } from './settings/source';

const settled = (promise: Promise<unknown>) => Promise.race([promise.then(() => true), new Promise<boolean>((r) => setTimeout(() => r(false), 10))]);

describe('createLedger', () => {
  it('resolves a wait with the report that comes after it', async () => {
    const ledger = createLedger();
    const result = ledger.wait(1);
    ledger.closed(1, 'file:open');
    expect(await result).toBe('file:open');
  });

  it('resolves with null for a panel that was dismissed', async () => {
    const ledger = createLedger();
    const result = ledger.wait(1);
    ledger.closed(1, null);
    expect(await result).toBeNull();
  });

  it('keeps a report that arrives before the wait, so the opener is not left waiting for ever', async () => {
    const ledger = createLedger();
    ledger.closed(7, 'quit');
    expect(await ledger.wait(7)).toBe('quit');
  });

  it('keeps an early report of a dismissed panel as null, not as nothing', async () => {
    const ledger = createLedger();
    ledger.closed(7, null);
    expect(await ledger.wait(7)).toBeNull();
  });

  it('hands an early report to one wait only', async () => {
    const ledger = createLedger();
    ledger.closed(7, 'quit');
    await ledger.wait(7);
    // The entry is gone: asking again for the same token has to stay pending.
    expect(await settled(ledger.wait(7))).toBe(false);
  });

  it('does not mix up two tokens', async () => {
    const ledger = createLedger();
    const first = ledger.wait(1);
    const second = ledger.wait(2);
    ledger.closed(2, 'b');
    ledger.closed(1, 'a');
    expect(await first).toBe('a');
    expect(await second).toBe('b');
  });

  it('answers each token from its own report when some arrived early and some late', async () => {
    const ledger = createLedger();
    ledger.closed(1, 'early');
    const late = ledger.wait(2);
    expect(await ledger.wait(1)).toBe('early');
    ledger.closed(2, 'late');
    expect(await late).toBe('late');
  });

  it('never keeps more than 16 unclaimed reports, dropping the oldest', async () => {
    const ledger = createLedger();
    for (let token = 1; token <= 20; token++) ledger.closed(token, `v${token}`);
    // The oldest four are gone; the newest sixteen are all still there.
    expect(await settled(ledger.wait(1))).toBe(false);
    expect(await settled(ledger.wait(4))).toBe(false);
    expect(await ledger.wait(5)).toBe('v5');
    expect(await ledger.wait(20)).toBe('v20');
  });
});

describe('menuRoom', () => {
  it('leaves the margin a panel keeps from each edge of the display', () => {
    expect(menuRoom(960)).toBe(948);
    expect(menuRoom(1080)).toBe(1068);
  });

  it('is a whole number of pixels', () => {
    expect(menuRoom(960.7)).toBe(948);
  });

  it('does not limit a menu when the display height cannot be believed', () => {
    expect(menuRoom(undefined)).toBeUndefined();
    expect(menuRoom(0)).toBeUndefined();
    expect(menuRoom(-5)).toBeUndefined();
    expect(menuRoom(Number.NaN)).toBeUndefined();
    expect(menuRoom(Number.POSITIVE_INFINITY)).toBeUndefined();
    expect(menuRoom(120)).toBeUndefined();
  });

  it('still limits on a very small display', () => {
    expect(menuRoom(200)).toBe(188);
  });
});

describe('besidePanel', () => {
  const [panel, row, page] = [new EventTarget(), new EventTarget(), new EventTarget()];
  const on = (...path: EventTarget[]) => ({ composedPath: () => path });

  it('is so for a press in the room for the shadow, and not for one in the panel or on something in it', () => {
    expect(besidePanel(on(page), panel)).toBe(true);
    expect(besidePanel(on(panel, page), panel)).toBe(false);
    expect(besidePanel(on(row, panel, page), panel)).toBe(false);
  });

  it('is not so while no panel is drawn', () => {
    expect(besidePanel(on(page), undefined)).toBe(false);
    expect(besidePanel(on(page), null)).toBe(false);
  });

  it('is asked at every press in the window of the panels, and puts the panel away', () => {
    const { script, markup } = component('surfaces/panel/Panel.svelte');
    expect(markup).toMatch(/<svelte:window [^>]*onpointerdown=\{onPress\}/);
    expect(script).toMatch(/function onPress\(e: PointerEvent\) \{\s*if \(besidePanel\(e, box\)\) close\(null\);\s*\}/);
  });
});
