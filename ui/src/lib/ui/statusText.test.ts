import { describe, expect, it } from 'vitest';
import { en } from '../strings/en';
import type { BatteryStatus, NetworkStatus } from '../types';
import { batteryText, isLow, LOW_BATTERY, networkText, signalBars } from './statusText';

const battery = (over: Partial<BatteryStatus> = {}): BatteryStatus => ({
  present: true,
  percent: 82,
  charging: false,
  saver: false,
  ...over,
});

const network = (over: Partial<NetworkStatus> = {}): NetworkStatus => ({
  kind: 'wifi',
  name: 'Home',
  bars: 3,
  internet: true,
  ...over,
});

describe('isLow', () => {
  it('is true at the threshold and below, and false above it', () => {
    expect(isLow(battery({ percent: LOW_BATTERY }))).toBe(true);
    expect(isLow(battery({ percent: LOW_BATTERY - 1 }))).toBe(true);
    expect(isLow(battery({ percent: 0 }))).toBe(true);
    expect(isLow(battery({ percent: LOW_BATTERY + 1 }))).toBe(false);
  });

  it('is false while charging, however empty', () => {
    expect(isLow(battery({ percent: 3, charging: true }))).toBe(false);
  });
});

describe('batteryText', () => {
  it('says only the charge when nothing is special', () => {
    expect(batteryText(battery())).toBe('Battery 82%');
  });

  it('says charging', () => {
    expect(batteryText(battery({ charging: true }))).toBe('Battery 82%, charging');
  });

  it('says low', () => {
    expect(batteryText(battery({ percent: 12 }))).toBe('Battery 12%, low');
    expect(batteryText(battery({ percent: 15 }))).toBe('Battery 15%, low');
    expect(batteryText(battery({ percent: 16 }))).toBe('Battery 16%');
  });

  it('does not call a charging battery low', () => {
    expect(batteryText(battery({ percent: 7, charging: true }))).toBe('Battery 7%, charging');
  });

  it('says energy saver, which the glyph shows by colour and a plus', () => {
    expect(batteryText(battery({ saver: true }))).toBe('Battery 82%, energy saver on');
  });

  it('says everything that applies, in a fixed order', () => {
    expect(batteryText(battery({ percent: 9, saver: true }))).toBe('Battery 9%, low, energy saver on');
    expect(batteryText(battery({ percent: 50, charging: true, saver: true }))).toBe('Battery 50%, charging, energy saver on');
  });
});

describe('signalBars', () => {
  it('keeps a number from 0 to 4', () => {
    expect(signalBars({ bars: 2 })).toBe(2);
    expect(signalBars({ bars: 7 })).toBe(4);
    expect(signalBars({ bars: -1 })).toBe(0);
    expect(signalBars({ bars: 2.6 })).toBe(3);
  });

  it('reads anything that is not a number as no signal', () => {
    expect(signalBars({ bars: Number.NaN })).toBe(0);
    expect(signalBars({ bars: Number.POSITIVE_INFINITY })).toBe(0);
  });
});

describe('networkText', () => {
  it('names the network and its signal', () => {
    expect(networkText(network())).toBe('Home, signal 3 of 4');
  });

  it('says there is no internet', () => {
    expect(networkText(network({ internet: false }))).toBe('Home, signal 3 of 4, no internet');
  });

  it('falls back to a name when the network has none, so the button is never unnamed', () => {
    expect(networkText(network({ name: '' }))).toBe('Wi-Fi, signal 3 of 4');
    expect(networkText(network({ kind: 'cellular', name: '', bars: 1 }))).toBe('Network, signal 1 of 4');
  });

  it('gives a cellular network its name and signal', () => {
    expect(networkText(network({ kind: 'cellular', name: 'Mobile', bars: 4 }))).toBe('Mobile, signal 4 of 4');
  });

  it('says Ethernet with no signal, and no internet when it has none', () => {
    expect(networkText(network({ kind: 'ethernet', name: 'Ethernet 2', bars: 0 }))).toBe('Ethernet');
    expect(networkText(network({ kind: 'ethernet', internet: false }))).toBe('Ethernet, no internet');
  });

  it('says not connected, and nothing else, for no network', () => {
    expect(networkText(network({ kind: 'none', name: '', bars: 0, internet: false }))).toBe('Not connected');
  });

  it('never returns an empty name', () => {
    for (const kind of ['none', 'wifi', 'ethernet', 'cellular'] as const) {
      for (const name of ['', 'Home']) {
        for (const internet of [true, false]) {
          expect(networkText(network({ kind, name, internet })).trim()).not.toBe('');
        }
      }
    }
  });
});

describe('the words', () => {
  it('exist in the string table', () => {
    for (const key of ['status.low', 'status.saver', 'status.signal', 'status.noInternet'] as const) {
      expect(en[key]).toBeTruthy();
    }
    expect(en['status.signal']).toContain('{bars}');
  });
});
