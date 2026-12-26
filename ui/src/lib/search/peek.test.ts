import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Peek } from '../types';
import { Peeker, REST, wasGone, type Chosen } from './peek.svelte';

const peek = (over: Partial<Peek> = {}): Peek => ({ typeName: 'Text', size: 5, modified: null, items: null, pixels: null, here: true, text: 'hello', more: false, picture: null, app: null, ...over });
const row = (n: number, set = 1): Chosen => ({ key: `file:${set}:${n}`, set, row: n });

/** A question that the test answers itself, when it likes. */
function asked() {
  const questions: { set: number; row: number; answer: (peek: Peek) => void; fail: (why: string) => void }[] = [];
  const send = (set: number, row: number) =>
    new Promise<Peek>((resolve, reject) => {
      questions.push({ set, row, answer: resolve, fail: (why) => reject(new Error(why)) });
    });
  return { questions, send };
}

const settle = async () => {
  // The answers of the promises above are taken in a few ticks.
  for (let i = 0; i < 4; i++) await Promise.resolve();
};

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe('the look at the chosen file', () => {
  it('asks for nothing before the row has stayed chosen for the rest, and then once', () => {
    const { questions, send } = asked();
    const peeker = new Peeker(send);
    peeker.follow(row(0));
    vi.advanceTimersByTime(REST - 1);
    expect(questions).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(questions.map((q) => [q.set, q.row])).toEqual([[1, 0]]);
    // The same row again is not a new choice: no second question, and the wait does not begin again.
    peeker.follow(row(0));
    vi.advanceTimersByTime(REST * 3);
    expect(questions).toHaveLength(1);
  });

  it('asks for none of the rows that an arrow key held down passes, and for the one it stops on', () => {
    const { questions, send } = asked();
    const peeker = new Peeker(send);
    for (let n = 0; n < 12; n++) {
      peeker.follow(row(n));
      vi.advanceTimersByTime(40);
    }
    expect(questions).toEqual([]);
    vi.advanceTimersByTime(REST);
    expect(questions.map((q) => q.row)).toEqual([11]);
  });

  it('shows what the answer says, and nothing before it', async () => {
    const { questions, send } = asked();
    const peeker = new Peeker(send);
    peeker.follow(row(0));
    expect(peeker.look).toEqual({ is: 'none' });
    vi.advanceTimersByTime(REST);
    expect(peeker.look).toEqual({ is: 'none' });
    questions[0]!.answer(peek({ text: 'first line' }));
    await settle();
    expect(peeker.look).toEqual({ is: 'here', peek: peek({ text: 'first line' }) });
    expect(peeker.at).toBe('file:1:0');
  });

  it('drops an answer for a row that was passed, however late it comes', async () => {
    const { questions, send } = asked();
    const peeker = new Peeker(send);
    peeker.follow(row(0));
    vi.advanceTimersByTime(REST);
    peeker.follow(row(1));
    vi.advanceTimersByTime(REST);
    expect(questions.map((q) => q.row)).toEqual([0, 1]);
    // The first one is answered after the second was asked: it is not for the row that is chosen.
    questions[0]!.answer(peek({ text: 'old' }));
    await settle();
    expect(peeker.look).toEqual({ is: 'none' });
    questions[1]!.answer(peek({ text: 'new' }));
    await settle();
    expect(peeker.look).toMatchObject({ is: 'here', peek: { text: 'new' } });
  });

  it('drops an answer when the choice has moved to something that has no look, or Search was put away', async () => {
    const { questions, send } = asked();
    const peeker = new Peeker(send);
    peeker.follow(row(0));
    vi.advanceTimersByTime(REST);
    peeker.follow(null);
    questions[0]!.answer(peek());
    await settle();
    expect(peeker.look).toEqual({ is: 'none' });
    expect(peeker.at).toBeNull();
    peeker.follow(row(1));
    vi.advanceTimersByTime(REST);
    peeker.clear();
    questions[1]!.answer(peek());
    await settle();
    expect(peeker.look).toEqual({ is: 'none' });
  });

  it('asks for nothing when the choice moves to a row without a look before the rest is over', () => {
    const { questions, send } = asked();
    const peeker = new Peeker(send);
    peeker.follow(row(0));
    vi.advanceTimersByTime(REST - 10);
    peeker.follow(null);
    vi.advanceTimersByTime(REST * 2);
    expect(questions).toEqual([]);
  });

  it('says that a file is gone, and shows only what the row says for any other refusal', async () => {
    const { questions, send } = asked();
    const peeker = new Peeker(send);
    peeker.follow(row(0));
    vi.advanceTimersByTime(REST);
    questions[0]!.fail('gone');
    await settle();
    expect(peeker.look).toEqual({ is: 'gone' });
    for (const [n, why] of ['stale', 'off', 'failed', 'whatever'].entries()) {
      peeker.follow(row(n + 1));
      vi.advanceTimersByTime(REST);
      questions.at(-1)!.fail(why);
      await settle();
      expect(peeker.look, why).toEqual({ is: 'none' });
    }
    expect(wasGone(new Error('gone'))).toBe(true);
    expect(wasGone('gone')).toBe(true);
    expect(wasGone(new Error('failed'))).toBe(false);
  });

  it('does not ask again for a file it has looked at, while the same list is there', async () => {
    const { questions, send } = asked();
    const peeker = new Peeker(send);
    peeker.follow(row(0));
    vi.advanceTimersByTime(REST);
    questions[0]!.answer(peek({ text: 'a' }));
    await settle();
    peeker.follow(row(1));
    expect(peeker.look).toEqual({ is: 'none' });
    peeker.follow(row(0));
    // At once, and with no question.
    expect(peeker.look).toMatchObject({ is: 'here', peek: { text: 'a' } });
    vi.advanceTimersByTime(REST * 2);
    expect(questions).toHaveLength(1);
  });

  it('forgets what it saw when Search is put away', async () => {
    const { questions, send } = asked();
    const peeker = new Peeker(send);
    peeker.follow(row(0));
    vi.advanceTimersByTime(REST);
    questions[0]!.answer(peek());
    await settle();
    peeker.clear();
    peeker.follow(row(0));
    expect(peeker.look).toEqual({ is: 'none' });
    vi.advanceTimersByTime(REST);
    expect(questions).toHaveLength(2);
  });

  it('keeps a row of another list apart from the row with the same number', () => {
    const { questions, send } = asked();
    const peeker = new Peeker(send);
    peeker.follow(row(0, 1));
    vi.advanceTimersByTime(REST);
    peeker.follow(row(0, 2));
    vi.advanceTimersByTime(REST);
    expect(questions.map((q) => [q.set, q.row])).toEqual([[1, 0], [2, 0]]);
  });
});
