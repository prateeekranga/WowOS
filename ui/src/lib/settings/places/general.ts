import { onPage } from '../place';

export const places = onPage('general', {
  'general.startAtLogin': { title: 'settings.startAtLogin', note: 'settings.startAtLogin.note', also: 'settings.startAtLogin.also' },
  // In safe mode WowOS leaves the taskbar alone, so there is nothing to ask. A plain start has this switch, and one beside the taskbar (`--beside`) has
  // the one below, which tries it for 20 seconds first. The two are never there together, and may have the same title.
  'general.hideTaskbar': {
    title: 'settings.hideTaskbar',
    note: ({ settings }) => (settings.search.winKey ? 'settings.hideTaskbar.note' : 'settings.hideTaskbar.noteNoKey'),
    also: 'settings.hideTaskbar.also',
    when: (_, info) => info?.mode === 'full',
  },
  'general.inPlace': {
    title: 'settings.inPlace',
    // Once it is kept, the 20 seconds are behind the person and the note stops promising them.
    note: ({ settings: { general, search } }) =>
      search.winKey
        ? general.inPlace ? 'settings.inPlace.noteKept' : 'settings.inPlace.note'
        : general.inPlace ? 'settings.inPlace.noteKeptNoKey' : 'settings.inPlace.noteNoKey',
    also: 'settings.inPlace.also',
    when: (_, info) => info?.mode === 'beside',
  },
  // The next two are no setting of ours either: each has the person choose a file in Windows' own window, and one writes it and the other reads it.
  'general.saveSettings': { title: 'settings.file.save', note: 'settings.file.save.note', also: 'settings.file.save.also' },
  'general.loadSettings': { title: 'settings.file.load', note: 'settings.file.load.note', also: 'settings.file.load.also' },
  // The two rows below are no setting of ours: they open a page of Windows and end the program.
  'general.windowsSettings': { title: 'settings.windowsSettings', note: 'settings.windowsSettings.note', also: 'settings.windowsSettings.also' },
  'general.quit': { title: 'settings.quit', note: 'settings.quit.note', also: 'settings.quit.also' },
});
