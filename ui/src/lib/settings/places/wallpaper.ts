import type { ShellState } from '../../types';
import { onPage } from '../place';

// The page Wallpaper. `wallpaper.source`, `.design`, `.palette`, `.scheme`, `.hue`, `.change`, `.displays`, `.every`, `.shuffle` and `.fit` are settings;
// `folder`, `another`, `previous`, `save` and `restore` are rows that are no setting (a button each). `wallpaper.seed` has no row: Another One writes it
// (`noRow` in `places.ts`).
//
// Put Back the One from Before is always on the page and says why when it cannot be used: whether there is something to put back is something the
// core knows (`wallpaper_info`), which a place cannot read, and a row that comes and goes would leave Find leading to nothing. The rows that are for
// what WowOS draws (Another One, Previous One) and for the slideshow of the person's own folder (how often, in what order, how it fits) are not there
// while the source is another, and not dimmed six times over: the rows that lead to them carry their words (`needs`), so that Find still leads to
// the place where they are brought back, the design cards and the button for the folder.

/** The pictures WowOS draws are on the desktop: Another One and Previous One have something to work on. */
const drawnOn = (s: ShellState) => s.settings.wallpaper.source === 'drawn';
/** The slideshow of the person's own folder is on the desktop: how often, in what order and how it fits have something to work on. */
const folderOn = (s: ShellState) => s.settings.wallpaper.source === 'folder';

export const places = onPage('wallpaper', {
  'wallpaper.source': { title: 'wallpaper.row.now', also: 'wallpaper.row.now.also' },
  'wallpaper.design': {
    title: 'wallpaper.row.design',
    note: 'wallpaper.row.design.note',
    also: 'wallpaper.row.design.also',
    choices: {
      haze: 'wallpaper.design.haze',
      ridges: 'wallpaper.design.ridges',
      silk: 'wallpaper.design.silk',
      paper: 'wallpaper.design.paper',
      ribbons: 'wallpaper.design.ribbons',
      night: 'wallpaper.design.night',
      shallows: 'wallpaper.design.shallows',
      sands: 'wallpaper.design.sands',
      any: 'wallpaper.design.any',
    },
  },
  'wallpaper.palette': {
    title: 'wallpaper.row.colors',
    also: 'wallpaper.row.colors.also',
    choices: {
      blue: 'wallpaper.colors.blue',
      green: 'wallpaper.colors.green',
      rose: 'wallpaper.colors.rose',
      violet: 'wallpaper.colors.violet',
      graphite: 'wallpaper.colors.graphite',
      sand: 'wallpaper.colors.sand',
    },
  },
  'wallpaper.scheme': {
    title: 'wallpaper.row.scheme',
    note: 'wallpaper.row.scheme.note',
    also: 'wallpaper.row.scheme.also',
    choices: { theme: 'wallpaper.scheme.theme', light: 'wallpaper.scheme.light', dark: 'wallpaper.scheme.dark' },
  },
  'wallpaper.hue': { title: 'wallpaper.row.hue', note: 'wallpaper.row.hue.note', also: 'wallpaper.row.hue.also' },
  // Usable at any time: it is kept, and takes effect once WowOS's own picture is up.
  'wallpaper.change': {
    title: 'wallpaper.row.change',
    note: (s) => (drawnOn(s) ? 'wallpaper.row.change.note' : 'wallpaper.row.change.note.later'),
    also: 'wallpaper.row.change.also',
    choices: { never: 'wallpaper.change.never', day: 'wallpaper.change.day' },
  },
  'wallpaper.displays': {
    title: 'wallpaper.row.displays',
    note: 'wallpaper.row.displays.note',
    also: 'wallpaper.row.displays.also',
    choices: { same: 'wallpaper.displays.same', own: 'wallpaper.displays.own' },
    // Asked only of a person who has more than one display. A folder is shown by Windows, which does it by itself.
    when: (s) => s.displays.length > 1,
    off: (s) => (folderOn(s) ? 'wallpaper.row.displays.folder' : undefined),
  },
  'wallpaper.another': {
    title: 'wallpaper.row.another',
    note: 'wallpaper.row.another.note',
    also: 'wallpaper.row.another.also',
    when: drawnOn,
    needs: 'wallpaper.design',
  },
  'wallpaper.previous': {
    title: 'wallpaper.row.previous',
    note: 'wallpaper.row.previous.note',
    also: 'wallpaper.row.previous.also',
    when: drawnOn,
    needs: 'wallpaper.design',
  },
  'wallpaper.save': {
    title: 'wallpaper.row.save',
    note: 'wallpaper.row.save.note',
    also: 'wallpaper.row.save.also',
  },
  'wallpaper.folder': { title: 'wallpaper.row.folder', note: 'wallpaper.row.folder.note', also: 'wallpaper.row.folder.also' },
  'wallpaper.every': {
    title: 'wallpaper.row.every',
    note: 'wallpaper.row.every.note',
    also: 'wallpaper.row.every.also',
    choices: { halfHour: 'wallpaper.every.halfHour', hour: 'wallpaper.every.hour', day: 'wallpaper.every.day' },
    when: folderOn,
    needs: 'wallpaper.folder',
  },
  'wallpaper.shuffle': {
    title: 'wallpaper.row.shuffle',
    note: 'wallpaper.row.shuffle.note',
    also: 'wallpaper.row.shuffle.also',
    when: folderOn,
    needs: 'wallpaper.folder',
  },
  'wallpaper.fit': {
    title: 'wallpaper.row.fit',
    note: 'wallpaper.row.fit.note',
    also: 'wallpaper.row.fit.also',
    choices: { fill: 'wallpaper.fit.fill', fit: 'wallpaper.fit.fit' },
    when: folderOn,
    needs: 'wallpaper.folder',
  },
  'wallpaper.restore': { title: 'wallpaper.row.restore', note: 'wallpaper.row.restore.note', also: 'wallpaper.row.restore.also' },
});
