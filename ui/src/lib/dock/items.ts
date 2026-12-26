// What the dock shows. The core lists the facts, in an order that never changes (`dock_model.rs`): Files, the App Grid, the pinned apps, the other
// running apps, a separator, the folders that are kept, Downloads and the Recycle Bin. The person may put WowOS's own items before the apps, after
// them or take them out, and may add the tile of the date. This turns the one into the other, and says for each item where it stands, so that
// dragging, Move Left and the place an app dropped from the App Grid lands in go by that and not by where the App Grid's icon happens to be.
//
// What is kept stays the core's: the pinned apps and their order, the folders, `move_dock_app`. A function that speaks of them (`pinnedIds`,
// `neighbourBefore`, `isFixed`) goes on reading the core's list. Separators of the person's own and minimised windows are not here yet.

import type { DockApp, DockItem, DockSpecial, Settings } from '../types';

/**
 * Where an item stands: `start` and `end` are WowOS's own, before and after the apps; `apps` are the person's apps (pinned or only running);
 * `loose` stands among the apps and is none of them, which is an open File Explorer while the Files icon is off: it cannot be dragged, because the
 * core takes it for the Files place and refuses to pin it.
 */
export type ShownPlace = 'start' | 'apps' | 'loose' | 'end';

/** An item of the core's list as the dock shows it. */
export type Shown = DockItem & { place: ShownPlace };

/** The id of the tile of the date. It begins with a colon, which no app's id does, so it can never be an app's. */
export const TODAY_ID = ':today';

/** WowOS's own items that the person can place, in the order they stand in within a group. The folders come between Today and Downloads. */
type Own = 'files' | 'grid' | 'today' | 'downloads' | 'bin';
const OWN: readonly Own[] = ['files', 'grid', 'today', 'downloads', 'bin'];

/** Where each stands for a person who has chosen nothing: today's dock. */
const USUAL: Settings['dock']['items'] = { files: 'start', grid: 'start', downloads: 'end', bin: 'end', today: 'off' };

/**
 * The dock as it is drawn, from the core's list and the dock's settings. For the usual settings it is the core's list, item for item, with the places.
 * No id is in it twice, also when an app has taken one of WowOS's (the tile of the date gives way). `today` is the name of the tile of the date, which
 * only the page knows (`today.ts`: the whole date, which changes with the day); a caller that draws no label leaves it out.
 */
export function shownItems(core: readonly DockItem[], dock: Pick<Settings['dock'], 'items'>, today = ''): Shown[] {
  const wanted = { ...USUAL, ...dock.items };
  const grid = core.findIndex((item) => item.kind === 'grid');
  const own: Partial<Record<Own, DockItem>> = {};
  const apps: DockApp[] = [];
  const folders: DockSpecial[] = [];
  let separator: DockItem = { kind: 'separator', id: 'sep-1' };
  core.forEach((item, at) => {
    if (item.kind === 'separator') separator = item;
    else if (item.kind === 'folder') folders.push(item);
    else if (item.kind !== 'app') {
      if (OWN.includes(item.kind as Own)) own[item.kind as Own] = item;
    } else if (grid >= 0 && at < grid) own.files = item;
    else apps.push(item);
  });
  if (!apps.some((app) => app.id === TODAY_ID)) own.today = { kind: 'today', id: TODAY_ID, name: today, icon: '' };

  const placed = (keys: readonly Own[], where: 'start' | 'end') => keys.flatMap((key) => (own[key] && wanted[key] === where ? [own[key]] : []));
  const start = placed(OWN, 'start');
  const end = [...placed(['files', 'grid', 'today'], 'end'), ...folders, ...placed(['downloads', 'bin'], 'end')];

  // With Files off, the file manager that is open is one more running app, but not one that is pinned: the Files place is no pin.
  const files = own.files;
  const among = wanted.files === 'off' && files?.kind === 'app' ? [{ ...files, pinned: false }] : [];
  const stand = (items: readonly DockItem[], place: ShownPlace): Shown[] => items.map((item) => ({ ...item, place }));
  return [
    ...stand(start, 'start'),
    ...stand(apps, 'apps'),
    ...stand(among, 'loose'),
    // The line only divides something from something: it is not there when nothing follows it.
    ...(end.length > 0 ? stand([separator], 'end') : []),
    ...stand(end, 'end'),
  ];
}
