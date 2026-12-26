import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { followMoves } from './moves';

// A page of a few lines: a scope that hears events, frames that come when told, and elements that know what they hold.
class Holder {
  constructor(private readonly inside: unknown[] = []) {}
  contains(node: unknown) {
    return node === this || this.inside.includes(node);
  }
}

describe('followMoves', () => {
  const host = { isConnected: true };
  const shelf = new Holder([host]);
  const dock = new Holder([host, shelf]);
  const sibling = new Holder();
  let scope: EventTarget;
  let measured: number;
  let frames: Map<number, () => void>;
  let next: number;

  const send = (type: string, target: unknown, propertyName: string) => {
    const e = new Event(type);
    Object.defineProperty(e, 'target', { value: target });
    Object.defineProperty(e, 'propertyName', { value: propertyName });
    scope.dispatchEvent(e);
  };
  const frame = () => {
    const due = [...frames.values()];
    frames.clear();
    for (const f of due) f();
  };
  const start = () => followMoves(host as unknown as Node, () => measured++, scope as unknown as Document);

  beforeEach(() => {
    scope = new EventTarget();
    measured = 0;
    frames = new Map();
    next = 0;
    host.isConnected = true;
    vi.stubGlobal('requestAnimationFrame', (f: () => void) => (frames.set(++next, f), next));
    vi.stubGlobal('cancelAnimationFrame', (id: number) => void frames.delete(id));
  });
  afterEach(() => vi.unstubAllGlobals());

  it('asks for no frame and measures nothing while nothing moves', () => {
    start();
    expect(frames.size).toBe(0);
    expect(measured).toBe(0);
  });

  it('measures on every frame of a transition of what holds the host, and once more in the frame where it ends', () => {
    start();
    send('transitionrun', dock, 'inset');
    expect(frames.size).toBe(1);
    frame();
    frame();
    expect(measured).toBe(2);
    send('transitionend', dock, 'inset');
    frame();
    expect(measured).toBe(3);
    expect(frames.size).toBe(0);
    frame();
    expect(measured).toBe(3);
  });

  it('hears the transition of the host itself and of the one that carries it, and stays on while any of them runs', () => {
    start();
    send('transitionrun', shelf, 'left');
    send('transitionrun', shelf, 'width');
    send('transitionrun', dock, 'inset');
    send('transitionend', shelf, 'left');
    send('transitionend', shelf, 'width');
    frame();
    expect(frames.size).toBe(1);
    send('transitioncancel', dock, 'inset');
    frame();
    expect(measured).toBe(2);
    expect(frames.size).toBe(0);
  });

  it('is deaf to a transition of something that does not hold the host, and to one that cannot move a box', () => {
    start();
    send('transitionrun', sibling, 'left');
    send('transitionrun', dock, 'opacity');
    send('transitionrun', dock, 'background-color');
    send('transitionrun', dock, 'visibility');
    expect(frames.size).toBe(0);
    send('transitionrun', dock, 'translate');
    expect(frames.size).toBe(1);
  });

  it('does not go below nothing when an end comes that it did not see begin', () => {
    start();
    send('transitionend', dock, 'inset');
    send('transitioncancel', dock, 'inset');
    send('transitionrun', dock, 'inset');
    frame();
    expect(frames.size).toBe(1);
  });

  it('stops by itself when the host has gone from the page, which says nothing when its transition is over', () => {
    start();
    send('transitionrun', dock, 'inset');
    host.isConnected = false;
    frame();
    expect(measured).toBe(1);
    expect(frames.size).toBe(0);
  });

  it('hears nothing and has no frame asked for after it is stopped', () => {
    const stop = start();
    send('transitionrun', dock, 'inset');
    stop();
    expect(frames.size).toBe(0);
    send('transitionrun', dock, 'inset');
    expect(frames.size).toBe(0);
    expect(measured).toBe(0);
  });
});
