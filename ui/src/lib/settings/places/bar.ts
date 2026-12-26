import { STACKED_HEIGHT } from '../../bar/clock';
import { onPage } from '../place';
import { glassChoices } from './glass';

// The symbols of the bar are the words of `bar.items`, which the person puts in order (`Arrange`); the bar itself says the same names.
export const places = onPage('bar', {
  'bar.look': {
    title: 'settings.barLook',
    note: 'settings.barLook.note',
    also: 'settings.barLook.also',
    choices: { full: 'settings.barLook.full', rounded: 'settings.barLook.rounded' },
  },
  'bar.height': { title: 'settings.barHeight', also: 'settings.barHeight.also' },
  'bar.standardMenus': { title: 'settings.standardMenus', note: 'settings.standardMenus.note', also: 'settings.standardMenus.also' },
  'bar.displays': {
    title: 'settings.barDisplays',
    note: 'settings.barDisplays.note',
    also: 'settings.barDisplays.also',
    choices: { all: 'settings.barDisplays.all', main: 'settings.barDisplays.main' },
    // Asked only of a person who has more than one display.
    when: (s) => s.displays.length > 1,
  },
  'bar.items': {
    title: 'settings.barItems',
    note: 'settings.barItems.note',
    also: 'settings.barItems.also',
    choices: {
      awake: 'settings.barItems.awake',
      playing: 'settings.barItems.playing',
      language: 'settings.barItems.language',
      battery: 'settings.barItems.battery',
      network: 'settings.barItems.network',
      volume: 'settings.barItems.volume',
      search: 'settings.barItems.search',
      hub: 'settings.barItems.hub',
    },
  },
  'bar.batteryPercent': {
    title: 'settings.batteryPercent',
    also: 'settings.batteryPercent.also',
    off: (s) => (s.settings.bar.items.includes('battery') ? undefined : 'settings.batteryPercent.off'),
  },
  'bar.spacing': { title: 'settings.barSpacing', also: 'settings.barSpacing.also' },
  'bar.clockDate': { title: 'settings.clockDate', also: 'settings.clockDate.also' },
  'bar.clockForm': {
    title: 'settings.clockForm',
    note: 'settings.clockForm.note',
    also: 'settings.clockForm.also',
    choices: {
      short: 'settings.clockForm.short',
      day: 'settings.clockForm.day',
      weekday: 'settings.clockForm.weekday',
      numbers: 'settings.clockForm.numbers',
      long: 'settings.clockForm.long',
    },
    off: (s) => (s.settings.bar.clockDate ? undefined : 'settings.clockForm.off'),
  },
  'bar.clockStacked': {
    title: 'settings.clockStacked',
    note: 'settings.clockStacked.note',
    also: 'settings.clockStacked.also',
    // Two lines need a bar that is tall enough for both, and a date to put under the time.
    off: (s) => (!s.settings.bar.clockDate ? 'settings.clockForm.off' : s.settings.bar.height < STACKED_HEIGHT ? 'settings.clockStacked.low' : undefined),
  },
  'bar.clockSeconds': { title: 'settings.clockSeconds', also: 'settings.clockSeconds.also' },
  'bar.clock24h': { title: 'settings.clock24h', also: 'settings.clock24h.also' },
  'bar.logo': {
    title: 'settings.barLogo',
    note: 'settings.barLogo.note',
    also: 'settings.barLogo.also',
    choices: {
      arch: 'settings.barLogo.arch',
      bay: 'settings.barLogo.bay',
      lantern: 'settings.barLogo.lantern',
      tide: 'settings.barLogo.tide',
      compass: 'settings.barLogo.compass',
      knot: 'settings.barLogo.knot',
    },
  },
  'bar.logoOpens': {
    title: 'settings.barLogoOpens',
    note: 'settings.barLogoOpens.note',
    also: 'settings.barLogoOpens.also',
    choices: {
      menu: 'settings.barLogoOpens.menu',
      search: 'settings.barLogoOpens.search',
      apps: 'settings.barLogoOpens.apps',
      allWindows: 'settings.barLogoOpens.allWindows',
    },
  },
  'bar.glass': { title: 'settings.glass', note: 'settings.barGlass.note', also: 'settings.glass.also', choices: glassChoices },
});
