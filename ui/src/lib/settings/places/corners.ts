import { onPage } from '../place';

const actions = {
  none: 'corners.none',
  allWindows: 'corners.allWindows',
  appWindows: 'corners.appWindows',
  desktop: 'corners.desktop',
  apps: 'corners.apps',
  search: 'corners.search',
  lock: 'corners.lock',
} as const;

// The row of a corner is the list at that corner of the drawing.
export const places = onPage('corners', {
  'corners.topLeft': { title: 'corners.topLeft', also: 'settings.corner.also', choices: actions },
  'corners.topRight': { title: 'corners.topRight', also: 'settings.corner.also', choices: actions },
  'corners.bottomLeft': { title: 'corners.bottomLeft', also: 'settings.corner.also', choices: actions },
  'corners.bottomRight': { title: 'corners.bottomRight', also: 'settings.corner.also', choices: actions },
});
