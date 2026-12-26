import { onPage } from '../place';

// The page Control Hub. `hub.look`, `hub.modules` and `hub.switches` are settings; `hub.open` is a row that is no setting (a button that opens the real
// hub). Its name is not one letter from a setting's, which `places.test.ts` asks.
//
// The names of the parts and of the quick switches are the hub's own (`hub.display`, `hub.darkMode`, ...), which the panel says too, so that a part
// has one name in the panel and in this list. The quick switches are there only while the part `Quick switches` is on, and the note says so when
// it is not.
export const places = onPage('hub', {
  'hub.look': {
    title: 'settings.hubLook',
    note: 'settings.hubLook.note',
    also: 'settings.hubLook.also',
    choices: { tiles: 'settings.hubLook.tiles', list: 'settings.hubLook.list', board: 'settings.hubLook.board', rings: 'settings.hubLook.rings' },
  },
  'hub.modules': {
    title: 'settings.hubShown',
    note: 'settings.hubShown.note',
    also: 'settings.hubShown.also',
    choices: {
      connections: 'settings.hubShown.connections',
      switches: 'settings.hubShown.switches',
      display: 'hub.display',
      sound: 'hub.sound',
      playing: 'settings.hubShown.playing',
      readings: 'settings.hubShown.readings',
      battery: 'hub.battery',
    },
  },
  'hub.switches': {
    title: 'settings.hubQuick',
    note: (s) => (s.settings.hub.modules.includes('switches') ? 'settings.hubQuick.note' : 'settings.hubQuick.off'),
    also: 'settings.hubQuick.also',
    choices: {
      dark: 'hub.darkMode',
      awake: 'hub.keepAwake',
      lock: 'hub.lock',
      desktop: 'hub.showDesktop',
      nightLight: 'hub.nightLight',
      quiet: 'hub.doNotDisturb',
      hotspot: 'hub.hotspot',
    },
  },
  'hub.today': {
    title: 'settings.hubToday',
    note: 'settings.hubToday.note',
    also: 'settings.hubToday.also',
    choices: { apart: 'settings.hubToday.apart', tab: 'settings.hubToday.tab' },
  },
  'hub.open': { title: 'settings.hubOpen', note: 'settings.hubOpen.note', also: 'settings.hubOpen.also' },
});
