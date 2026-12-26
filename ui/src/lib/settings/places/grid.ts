import { onPage } from '../place';

// The page App Grid: how the grid opens, what its icons look like, what is behind them. The order of the apps, the folders and the pages are the
// person's own and are made by dragging in the App Grid itself.
export const places = onPage('grid', {
  'appGrid.frame': {
    title: 'settings.gridFrame',
    note: 'settings.gridFrame.note',
    also: 'settings.gridFrame.also',
    choices: { screen: 'settings.gridFrame.screen', window: 'settings.gridFrame.window' },
  },
  'appGrid.size': {
    title: 'settings.gridSize',
    also: 'settings.gridSize.also',
    choices: {
      small: 'settings.gridSize.small',
      usual: 'settings.gridSize.usual',
      large: 'settings.gridSize.large',
      largest: 'settings.gridSize.largest',
    },
  },
  'appGrid.columns': { title: 'settings.gridColumns', note: 'settings.gridColumns.note', also: 'settings.gridColumns.also' },
  'appGrid.rows': { title: 'settings.gridRows', note: 'settings.gridRows.note', also: 'settings.gridRows.also' },
  'appGrid.names': { title: 'settings.gridNames', also: 'settings.gridNames.also' },
  'appGrid.background': {
    title: 'settings.gridBackground',
    also: 'settings.gridBackground.also',
    choices: { wallpaper: 'settings.gridBackground.wallpaper', plain: 'settings.gridBackground.plain' },
  },
  'appGrid.darkness': {
    title: 'settings.gridDarkness',
    note: 'settings.gridDarkness.note',
    also: 'settings.gridDarkness.also',
    choices: { less: 'settings.gridDarkness.less', usual: 'settings.gridDarkness.usual', more: 'settings.gridDarkness.more' },
    off: (s) => (s.settings.appGrid.background === 'plain' ? 'settings.gridDarkness.off' : undefined),
  },
  'appGrid.dock': { title: 'settings.gridDock', note: 'settings.gridDock.note', also: 'settings.gridDock.also' },
  'appGrid.page': {
    title: 'settings.gridPage',
    also: 'settings.gridPage.also',
    choices: { first: 'settings.gridPage.first', last: 'settings.gridPage.last' },
  },
  // No setting of ours: the core keeps the list (`grid_hide`), and a row of buttons brings an app back (`lib/grid/hidden.ts`).
  'grid.hidden': { title: 'settings.gridHidden', note: 'settings.gridHidden.note', also: 'settings.gridHidden.also' },
});
