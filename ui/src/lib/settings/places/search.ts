import { onPage } from '../place';

// The shortcut offers keys that are no words of the table, which its row gives itself. The engines are named here and not by a function, so
// that the list says the same as the rest of the page.
export const places = onPage('search', {
  'search.shortcut': { title: 'settings.shortcut', note: 'settings.shortcut.note', also: 'settings.shortcut.also' },
  // The key works wherever the taskbar can be hidden: in a plain start, and beside the taskbar while it is kept away or on trial.
  'search.winKey': {
    title: 'settings.winKey',
    note: 'settings.winKey.note',
    also: 'settings.winKey.also',
    when: (_, info) => info !== null && info.mode !== 'safe',
  },
  'search.look': {
    title: 'settings.searchLook',
    note: 'settings.searchLook.note',
    also: 'settings.searchLook.also',
    choices: { list: 'settings.searchLook.list', preview: 'settings.searchLook.preview' },
  },
  'search.size': {
    title: 'settings.searchSize',
    also: 'settings.searchSize.also',
    choices: { small: 'settings.searchSize.small', usual: 'settings.searchSize.usual', large: 'settings.searchSize.large' },
  },
  'search.place': {
    title: 'settings.searchPlace',
    also: 'settings.searchPlace.also',
    choices: { bar: 'settings.searchPlace.bar', high: 'settings.searchPlace.high', middle: 'settings.searchPlace.middle' },
  },
  'search.rows': { title: 'settings.searchRows', note: 'settings.searchRows.note', also: 'settings.searchRows.also' },
  'search.windows': { title: 'settings.searchWindows', note: 'settings.searchWindows.note', also: 'settings.searchWindows.also' },
  'search.pages': { title: 'settings.searchPages', note: 'settings.searchPages.note', also: 'settings.searchPages.also' },
  'search.actions': { title: 'settings.searchActions', note: 'settings.searchActions.note', also: 'settings.searchActions.also' },
  'search.answers': { title: 'settings.searchAnswers', note: 'settings.searchAnswers.note', also: 'settings.searchAnswers.also' },
  'search.files': { title: 'settings.searchFiles', note: 'settings.searchFiles.note', also: 'settings.searchFiles.also' },
  // No setting of ours: a button that opens the page of Windows where its list of indexed folders is kept (`ms-settings:search`).
  'search.folders': { title: 'settings.searchFolders', note: 'settings.searchFolders.note', also: 'settings.searchFolders.also' },
  'search.web': { title: 'settings.searchWeb', note: 'settings.searchWeb.note', also: 'settings.searchWeb.also' },
  'search.webEngine': {
    title: 'settings.webEngine',
    note: 'settings.webEngine.note',
    also: 'settings.webEngine.also',
    choices: {
      bing: 'settings.engine.bing',
      google: 'settings.engine.google',
      duckduckgo: 'settings.engine.duckduckgo',
      brave: 'settings.engine.brave',
      ecosia: 'settings.engine.ecosia',
      startpage: 'settings.engine.startpage',
      own: 'settings.engine.own',
    },
    off: (s) => (s.settings.search.web ? undefined : 'settings.webEngine.off'),
  },
  // Only while the engine is the person's own, which is the one that needs an address. Without a good one, Search uses Bing and says so.
  'search.webAddress': {
    title: 'settings.webAddress',
    note: (s) => (s.settings.search.webAddress === '' ? 'settings.webAddress.empty' : 'settings.webAddress.note'),
    also: 'settings.webAddress.also',
    when: (s) => s.settings.search.webEngine === 'own',
    needs: 'search.webEngine',
    off: (s) => (s.settings.search.web ? undefined : 'settings.webEngine.off'),
  },
  'search.learn': { title: 'settings.searchLearn', note: 'settings.searchLearn.note', also: 'settings.searchLearn.also' },
  // No setting of ours: a button that makes the core forget what it learned.
  'search.forget': {
    title: 'settings.searchForget',
    note: 'settings.searchForget.note',
    also: 'settings.searchForget.also',
    off: (s) => (s.settings.search.learn ? undefined : 'settings.searchForget.off'),
  },
  'search.start': {
    title: 'settings.searchStart',
    also: 'settings.searchStart.also',
    choices: { nothing: 'settings.searchStart.nothing', often: 'settings.searchStart.often' },
    off: (s) => (s.settings.search.learn ? undefined : 'settings.searchStart.off'),
  },
});
