import { t } from '../strings';
import type { BatteryStatus, NetworkStatus } from '../types';

// The words for the battery and the network on the menu bar. They are the tooltip and the name a screen
// reader hears, so they carry everything the glyphs show: a colour or a faded arc is never the only cue.

/** At or under this charge, and not charging, the battery counts as low. The glyph and the words share the number. */
export const LOW_BATTERY = 15;

export function isLow(battery: Pick<BatteryStatus, 'percent' | 'charging'>): boolean {
  return battery.percent <= LOW_BATTERY && !battery.charging;
}

/** "Battery 12%, low, energy saver on". */
export function batteryText(battery: BatteryStatus): string {
  const parts = [t(battery.charging ? 'status.batteryCharging' : 'status.battery', { percent: battery.percent })];
  if (isLow(battery)) parts.push(t('status.low'));
  if (battery.saver) parts.push(t('status.saver'));
  return parts.join(', ');
}

/** Signal strength as the number of bars drawn, 0 to 4, whatever the core sent. */
export function signalBars(network: Pick<NetworkStatus, 'bars'>): number {
  return Number.isFinite(network.bars) ? Math.max(0, Math.min(4, Math.round(network.bars))) : 0;
}

/**
 * "Home, signal 3 of 4, no internet". A network the core could not name still gets a name, because a
 * button with an empty label has none at all.
 */
export function networkText(network: NetworkStatus): string {
  if (network.kind === 'none') return t('status.network.none');
  const parts = [
    network.kind === 'ethernet'
      ? t('status.network.ethernet')
      : network.name || t(network.kind === 'wifi' ? 'hub.wifi' : 'hub.network'),
  ];
  if (network.kind === 'wifi' || network.kind === 'cellular') parts.push(t('status.signal', { bars: signalBars(network) }));
  if (!network.internet) parts.push(t('status.noInternet'));
  return parts.join(', ');
}
