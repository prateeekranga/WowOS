import { onPage } from '../place';

export const places = onPage('about', {
  // The line under the name at the top of the page: which version this is. Nothing to use, but what a person who types "version" wants to see.
  'about.version': { title: 'settings.about.version', also: 'settings.about.version.also', shows: true },
  // No setting: a button that shows the welcome again, which opens by itself once, at the first start.
  'about.welcome': { title: 'settings.welcome', note: 'settings.welcome.note', also: 'settings.welcome.also' },
  'about.logs': { title: 'settings.logs', note: 'settings.logs.note', also: 'settings.logs.also' },
});
