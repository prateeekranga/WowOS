// The stand-in core's taskbar plays a start with `--beside` as the real core does (`src-tauri/src/trial.rs`, `commands.rs`): a trial of 20 seconds that
// runs out by itself, Keep and Put It Back, the refusals, and a plain start and safe mode, which have no trial. The clock is a made-up one.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { IN_PLACE_REFUSED, takesPlace } from './settings';
import { TRIAL_MS, TRIAL_OVER, TRIAL_STARTING, modeAsked, noTrialBecause, refusalAsked, startTaskbar, type Refusal, type StartMode } from './taskbar';
import { defaultSettings } from './data';

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

interface Rig {
  mode: StartMode;
  refusal: Refusal | 'starting' | null;
  held: { inPlace: boolean; hideTaskbar: boolean };
  told: number;
}

function rig(over: Partial<Rig> = {}) {
  const own: Rig = { mode: 'beside', refusal: null, held: { inPlace: false, hideTaskbar: false }, told: 0, ...over };
  const taskbar = startTaskbar({
    mode: () => own.mode,
    refusal: () => own.refusal,
    settings: () => own.held,
    keepInPlace: () => {
      own.held.inPlace = true;
    },
    changed: () => {
      own.told++;
    },
  });
  return { own, taskbar };
}

describe('the trial beside the taskbar', () => {
  it('hides the taskbar for 20 seconds and puts it back by itself, telling the page when it begins and when it ends', () => {
    const { own, taskbar } = rig();
    expect([taskbar.taskbar(), taskbar.left(), taskbar.away()]).toEqual(['shown', null, false]);
    taskbar.start();
    expect([taskbar.taskbar(), taskbar.left(), taskbar.away(), own.told]).toEqual(['hidden', 20, true, 1]);
    vi.advanceTimersByTime(TRIAL_MS - 1);
    expect([taskbar.taskbar(), taskbar.left(), own.told]).toEqual(['hidden', 1, 1]);
    vi.advanceTimersByTime(1);
    expect([taskbar.taskbar(), taskbar.left(), taskbar.away(), own.told]).toEqual(['shown', null, false, 2]);
    expect(own.held.inPlace, 'nothing is written without Keep').toBe(false);
  });

  it('counts the seconds that are left rounded up', () => {
    const { taskbar } = rig();
    taskbar.start();
    vi.advanceTimersByTime(2_500);
    expect(taskbar.left()).toBe(18);
    vi.advanceTimersByTime(14_000);
    expect(taskbar.left()).toBe(4);
  });

  it('is not started twice: a second start gives no more time and tells nothing', () => {
    const { own, taskbar } = rig();
    taskbar.start();
    vi.advanceTimersByTime(10_000);
    taskbar.start();
    expect([taskbar.left(), own.told]).toEqual([10, 1]);
    vi.advanceTimersByTime(10_000);
    expect(taskbar.taskbar()).toBe('shown');
  });

  it('is put back at once by Put It Back, and a timer that was left over cannot end a later trial early', () => {
    const { own, taskbar } = rig();
    taskbar.start();
    vi.advanceTimersByTime(5_000);
    taskbar.end();
    expect([taskbar.taskbar(), own.told]).toEqual(['shown', 2]);
    vi.advanceTimersByTime(5_000);
    taskbar.start();
    vi.advanceTimersByTime(15_000 + 1);
    expect(taskbar.left(), 'the first trial would have ended here').toBe(5);
  });

  it('takes Put It Back with no trial as nothing', () => {
    const { own, taskbar } = rig();
    taskbar.end();
    expect(own.told).toBe(0);
  });

  it('is kept by Keep: the setting is made while the trial runs, and the taskbar stays away after the 20 seconds', () => {
    const { own, taskbar } = rig();
    taskbar.start();
    vi.advanceTimersByTime(8_000);
    taskbar.keep();
    expect(own.held.inPlace).toBe(true);
    expect([taskbar.left(), taskbar.taskbar(), taskbar.away()]).toEqual([null, 'hidden', true]);
    vi.advanceTimersByTime(60_000);
    expect(taskbar.taskbar()).toBe('hidden');
  });

  it('is kept in the last moment, and not after it', () => {
    const { own, taskbar } = rig();
    taskbar.start();
    vi.advanceTimersByTime(TRIAL_MS - 1);
    taskbar.keep();
    expect(own.held.inPlace).toBe(true);
    const late = rig();
    late.taskbar.start();
    vi.advanceTimersByTime(TRIAL_MS);
    expect(() => late.taskbar.keep()).toThrow(TRIAL_OVER);
    expect(late.own.held.inPlace).toBe(false);
  });

  it('is kept once by a double click on Keep, and the second one is no refusal', () => {
    const { own, taskbar } = rig();
    taskbar.start();
    taskbar.keep();
    const told = own.told;
    expect(() => taskbar.keep()).not.toThrow();
    expect([own.held.inPlace, taskbar.taskbar(), own.told]).toEqual([true, 'hidden', told]);
  });

  it('cannot be kept with no trial at all', () => {
    const { own, taskbar } = rig();
    expect(() => taskbar.keep()).toThrow(TRIAL_OVER);
    expect(own.held.inPlace).toBe(false);
  });

  it('is turned off after Keep by the setting, and the taskbar is back at once', () => {
    const { own, taskbar } = rig();
    taskbar.start();
    taskbar.keep();
    own.held.inPlace = false;
    expect([taskbar.taskbar(), taskbar.away()]).toEqual(['shown', false]);
  });

  it('is no trial once the taskbar is hidden already', () => {
    const { taskbar } = rig({ held: { inPlace: true, hideTaskbar: false } });
    expect(() => taskbar.start()).toThrow('the taskbar is hidden already');
  });
});

describe('the refusals', () => {
  for (const refusal of ['not-at-bottom', 'no-taskbar', 'no-record', 'no-guard', 'unwatched', 'auto-hide', 'ghost'] as const) {
    it(`ends the trial before it began for ${refusal}, and leaves the reason standing`, () => {
      const { own, taskbar } = rig({ refusal });
      taskbar.start();
      expect([taskbar.taskbar(), taskbar.left(), taskbar.away(), own.told]).toEqual([refusal, null, false, 1]);
      vi.advanceTimersByTime(TRIAL_MS * 2);
      expect(taskbar.taskbar(), 'it stays until the next try').toBe(refusal);
      expect(() => taskbar.keep()).toThrow(TRIAL_OVER);
    });
  }

  it('is forgotten by the next try that is not refused', () => {
    const { own, taskbar } = rig({ refusal: 'ghost' });
    taskbar.start();
    own.refusal = null;
    taskbar.start();
    expect([taskbar.taskbar(), taskbar.left()]).toEqual(['hidden', 20]);
    taskbar.end();
    expect(taskbar.taskbar()).toBe('shown');
  });

  it('is told "starting" by a core that does not run the desk yet, and nothing begins', () => {
    const { own, taskbar } = rig({ refusal: 'starting' });
    expect(() => taskbar.start()).toThrow(TRIAL_STARTING);
    expect([taskbar.taskbar(), taskbar.left(), own.told]).toEqual(['shown', null, 0]);
  });

  it('keeps a taskbar that is wanted but cannot go from saying hidden, when the setting is already yes', () => {
    const { taskbar } = rig({ refusal: 'not-at-bottom', held: { inPlace: true, hideTaskbar: false } });
    expect([taskbar.taskbar(), taskbar.away()]).toEqual(['not-at-bottom', false]);
  });
});

describe('the other starts', () => {
  it('give no trial in a plain start and in safe mode, with the words of the core', () => {
    expect(() => rig({ mode: 'full' }).taskbar.start()).toThrow('a plain start hides the taskbar by its own switch, without a trial');
    expect(() => rig({ mode: 'safe' }).taskbar.start()).toThrow('the taskbar is left alone in safe mode');
    expect(noTrialBecause('beside', false)).toBeNull();
    expect(noTrialBecause('beside', true)).toBe('the taskbar is hidden already');
  });

  it('follow their own switch: a plain start hides by general.hideTaskbar, and safe mode never hides', () => {
    expect(rig({ mode: 'full', held: { inPlace: false, hideTaskbar: true } }).taskbar.taskbar()).toBe('hidden');
    expect(rig({ mode: 'full', held: { inPlace: true, hideTaskbar: false } }).taskbar.taskbar()).toBe('shown');
    expect(rig({ mode: 'safe', held: { inPlace: true, hideTaskbar: true } }).taskbar.taskbar()).toBe('shown');
    expect(rig({ mode: 'safe', held: { inPlace: true, hideTaskbar: true } }).taskbar.away()).toBe(false);
  });

  it('shows a refusal in a plain start while the setting says yes', () => {
    expect(rig({ mode: 'full', refusal: 'ghost', held: { inPlace: false, hideTaskbar: true } }).taskbar.taskbar()).toBe('ghost');
    expect(rig({ mode: 'full', refusal: 'ghost' }).taskbar.taskbar()).toBe('shown');
  });
});

describe('what the address says', () => {
  it('takes a start from `?mode=`, `full` for any other word, and a refusal from `?refuse=`, none for any other word', () => {
    expect([modeAsked('beside'), modeAsked('safe'), modeAsked('full'), modeAsked(null), modeAsked('nonsense')]).toEqual([
      'beside',
      'safe',
      'full',
      'full',
      'full',
    ]);
    expect([refusalAsked('ghost'), refusalAsked('starting'), refusalAsked('nonsense'), refusalAsked(null)]).toEqual(['ghost', 'starting', null, null]);
  });
});

describe('what a page may write', () => {
  it('is no yes for general.inPlace, which only Keep makes, and a no at any time', () => {
    const off = defaultSettings();
    const on = structuredClone(off);
    on.general.inPlace = true;
    expect(takesPlace(off, on)).toBe(true);
    expect(takesPlace(on, off)).toBe(false);
    expect(takesPlace(on, on)).toBe(false);
    expect(IN_PLACE_REFUSED).toContain('start_taskbar_trial');
  });
});
