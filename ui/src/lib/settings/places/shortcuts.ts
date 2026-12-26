import { onPage } from '../place';

// The keys that are listed on this page and cannot be changed are no rows: only what can be set has a place.
export const places = onPage('shortcuts', {
  'general.quickPreview': { title: 'settings.quickPreview', note: 'settings.quickPreview.note', also: 'settings.quickPreview.also' },
  'overview.shortcut': { title: 'settings.overviewShortcut', also: 'settings.overviewShortcut.also' },
  'overview.appShortcut': { title: 'settings.appShortcut', also: 'settings.appShortcut.also' },
  'overview.appSwitcher': { title: 'settings.appSwitcher', note: 'settings.appSwitcher.note', also: 'settings.appSwitcher.also' },
});
