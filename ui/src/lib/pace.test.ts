import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { pace } from './pace';

// Fake timers move `Date`, so the clock handed to `pace` is `Date.now`.
const clock = () => Date.now();

describe('pace', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('sends the first value at once', () => {
    const sent: number[] = [];
    const p = pace((v: number) => sent.push(v), 100, clock);
    p.push(1);
    expect(sent).toEqual([1]);
  });

  it('holds later values and sends the newest one when the gap is over', () => {
    const sent: number[] = [];
    const p = pace((v: number) => sent.push(v), 100, clock);
    p.push(1);
    vi.advanceTimersByTime(10);
    p.push(2);
    vi.advanceTimersByTime(10);
    p.push(3);
    vi.advanceTimersByTime(10);
    p.push(4);
    expect(sent).toEqual([1]);
    vi.advanceTimersByTime(69);
    expect(sent).toEqual([1]);
    vi.advanceTimersByTime(1);
    expect(sent).toEqual([1, 4]);
    vi.advanceTimersByTime(1000);
    expect(sent).toEqual([1, 4]);
  });

  it('never sends more than once per gap, however fast values come', () => {
    const times: number[] = [];
    const p = pace((_: number) => times.push(Date.now()), 50, clock);
    for (let i = 0; i < 100; i++) {
      p.push(i);
      vi.advanceTimersByTime(7);
    }
    vi.advanceTimersByTime(200);
    for (let i = 1; i < times.length; i++) expect(times[i]! - times[i - 1]!).toBeGreaterThanOrEqual(50);
    expect(times.length).toBeLessThanOrEqual(15);
  });

  it('always ends with the last value pushed', () => {
    const sent: number[] = [];
    const p = pace((v: number) => sent.push(v), 50, clock);
    for (let i = 0; i < 40; i++) {
      p.push(i);
      vi.advanceTimersByTime(13);
    }
    p.push(999);
    vi.advanceTimersByTime(500);
    expect(sent.at(-1)).toBe(999);
  });

  it('flush sends the waiting value at once and nothing later', () => {
    const sent: number[] = [];
    const p = pace((v: number) => sent.push(v), 100, clock);
    p.push(1);
    p.push(2);
    p.flush();
    expect(sent).toEqual([1, 2]);
    vi.advanceTimersByTime(1000);
    expect(sent).toEqual([1, 2]);
  });

  it('flush with nothing waiting sends nothing', () => {
    const sent: number[] = [];
    const p = pace((v: number) => sent.push(v), 100, clock);
    p.flush();
    expect(sent).toEqual([]);
    p.push(1);
    p.flush();
    p.flush();
    expect(sent).toEqual([1]);
  });

  it('cancel drops the waiting value', () => {
    const sent: number[] = [];
    const p = pace((v: number) => sent.push(v), 100, clock);
    p.push(1);
    p.push(2);
    p.cancel();
    vi.advanceTimersByTime(1000);
    p.flush();
    expect(sent).toEqual([1]);
  });

  it('goes out at once again after a quiet period longer than the gap', () => {
    const sent: number[] = [];
    const p = pace((v: number) => sent.push(v), 100, clock);
    p.push(1);
    vi.advanceTimersByTime(101);
    p.push(2);
    expect(sent).toEqual([1, 2]);
  });

  it('counts the gap from the last send, including one made by flush', () => {
    const sent: number[] = [];
    const p = pace((v: number) => sent.push(v), 100, clock);
    p.push(1);
    vi.advanceTimersByTime(30);
    p.push(2);
    p.flush();
    vi.advanceTimersByTime(30);
    p.push(3);
    expect(sent).toEqual([1, 2]);
    vi.advanceTimersByTime(70);
    expect(sent).toEqual([1, 2, 3]);
  });

  it('lets a value be zero, false or undefined without losing it', () => {
    const sent: unknown[] = [];
    const p = pace((v: unknown) => sent.push(v), 100, clock);
    p.push('first');
    p.push(0);
    p.flush();
    p.push(undefined);
    p.flush();
    expect(sent).toEqual(['first', 0, undefined]);
  });
});
