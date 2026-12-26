import type { ShellState } from '../../types';
import { magnificationOf } from '../magnify.svelte';
import { onPage, type Entry } from '../place';
import { glassChoices } from './glass';

/** Where one of WowOS's own icons stands: before the apps, after them, or not at all. The five icons say it in the same words. */
const whereChoices = { start: 'settings.dockItem.start', end: 'settings.dockItem.end', off: 'settings.dockItem.off' } as const;

/** The two waits of a dock that hides are of no use while it never does. */
const whileItHides: Pick<Entry, 'off'> = { off: (s) => (s.settings.dock.autoHide === 'never' ? 'settings.dockDelay.off' : undefined) };

/** The colour of the mark is of no use while open apps are not marked. */
const whileMarking: Pick<Entry, 'off'> = { off: (s) => (s.settings.dock.showRunningDots ? undefined : 'settings.dockMarkColor.off') };

/**
 * The two sliders of magnification are drawn with Custom only. Find leads to them all the same: their words are those of the row of Magnification
 * (`settings.magnify.also`), which Find can read while they are not there.
 */
const custom = (s: ShellState) => magnificationOf(s.settings.dock) === 'custom';

export const places = onPage('dock', {
  // No setting of ours: four cards that each write five settings at once (`lib/dock/looks.ts`).
  'dock.look': { title: 'settings.dockLook', note: 'settings.dockLook.note', also: 'settings.dockLook.also' },
  'dock.size': { title: 'settings.dockSize', also: 'settings.dockSize.also' },
  // One row of four words (`lib/settings/magnify.svelte.ts`): its words are no word of the table, so the choices are the page's.
  'dock.magnify': { title: 'dock.magnify', note: 'settings.magnify.note', also: 'settings.magnify.also' },
  'dock.magnifyScale': { title: 'settings.magnifyScale', also: 'settings.magnifyScale.also', when: custom, needs: 'dock.magnify' },
  'dock.magnifyReach': {
    title: 'settings.dockReach',
    note: 'settings.dockReach.note',
    also: 'settings.dockReach.also',
    when: custom,
    needs: 'dock.magnify',
  },
  'dock.shelf': {
    title: 'settings.dockShelf',
    note: 'settings.dockShelf.note',
    also: 'settings.dockShelf.also',
    choices: { free: 'settings.dockShelf.free', edge: 'settings.dockShelf.edge', none: 'settings.dockShelf.none' },
  },
  'dock.edgeGap': {
    title: 'settings.dockEdgeGap',
    note: 'settings.dockEdgeGap.note',
    also: 'settings.dockEdgeGap.also',
    off: (s) => (s.settings.dock.shelf === 'edge' ? 'settings.dockEdgeGap.off' : undefined),
  },
  'dock.roundness': {
    title: 'settings.dockRoundness',
    note: 'settings.dockRoundness.note',
    also: 'settings.dockRoundness.also',
    off: (s) => (s.settings.dock.shelf === 'none' ? 'settings.dockRoundness.off' : undefined),
  },
  'dock.spacing': { title: 'settings.dockSpacing', also: 'settings.dockSpacing.also' },
  'dock.position': {
    title: 'dock.position',
    also: 'settings.dockPosition.also',
    choices: { left: 'dock.position.left', bottom: 'dock.position.bottom', right: 'dock.position.right' },
  },
  'dock.autoHide': {
    title: 'settings.dockHide',
    note: (s) => `settings.dockHide.note.${s.settings.dock.position}`,
    also: 'settings.dockHide.also',
    choices: { never: 'settings.dockHide.never', covered: 'settings.dockHide.covered', always: 'settings.dockHide.always' },
  },
  'dock.showDelay': { title: 'settings.dockDelayShow', note: 'settings.dockDelayShow.note', also: 'settings.dockDelayShow.also', ...whileItHides },
  'dock.hideDelay': { title: 'settings.dockDelayHide', note: 'settings.dockDelayHide.note', also: 'settings.dockDelayHide.also', ...whileItHides },
  'dock.display': {
    title: 'settings.dockDisplay',
    note: (s) => `settings.dockDisplay.note.${s.settings.dock.position}`,
    also: 'settings.dockDisplay.also',
    choices: { main: 'settings.dockDisplay.main', pointer: 'settings.dockDisplay.pointer' },
    when: (s) => s.displays.length > 1,
  },
  'dock.minimizeOnClick': { title: 'dock.minimizeOnClick', note: 'settings.minimizeOnClick.note', also: 'settings.minimizeOnClick.also' },
  // One row of four words with the switch behind it (`lib/settings/mark.ts`): None is the switch off, the rest are the words of the table.
  'dock.mark': {
    title: 'settings.dockMark',
    also: 'settings.dockMark.also',
    choices: { dot: 'settings.dockMark.dot', dash: 'settings.dockMark.dash', windows: 'settings.dockMark.windows' },
  },
  'dock.markColor': {
    title: 'settings.dockMarkColor',
    note: 'settings.dockMarkColor.note',
    also: 'settings.dockMarkColor.also',
    choices: { auto: 'settings.dockMarkColor.auto', accent: 'settings.dockMarkColor.accent' },
    ...whileMarking,
  },
  'dock.previews': { title: 'settings.previews', note: 'settings.previews.note', also: 'settings.previews.also' },
  'dock.severalWindows': {
    title: 'settings.dockSeveral',
    note: 'settings.dockSeveral.note',
    also: 'settings.dockSeveral.also',
    choices: { next: 'settings.dockSeveral.next', choose: 'settings.dockSeveral.choose' },
  },
  'dock.middleClick': {
    title: 'settings.dockMiddle',
    also: 'settings.dockMiddle.also',
    choices: { none: 'settings.dockMiddle.none', window: 'settings.dockMiddle.window', close: 'settings.dockMiddle.close' },
  },
  'dock.items.files': { title: 'settings.dockItem.files', note: 'settings.dockItem.files.note', also: 'settings.dockItem.files.also', choices: whereChoices },
  'dock.items.grid': { title: 'settings.dockItem.grid', note: 'settings.dockItem.grid.note', also: 'settings.dockItem.grid.also', choices: whereChoices },
  'dock.items.downloads': { title: 'settings.dockItem.downloads', also: 'settings.dockItem.downloads.also', choices: whereChoices },
  'dock.items.bin': { title: 'settings.dockItem.bin', also: 'settings.dockItem.bin.also', choices: whereChoices },
  'dock.items.today': { title: 'settings.dockItem.today', note: 'settings.dockItem.today.note', also: 'settings.dockItem.today.also', choices: whereChoices },
  // No setting of ours: a button that asks Windows for a folder.
  'dock.folders': { title: 'settings.folders', note: 'settings.folders.note', also: 'settings.folders.also' },
  'dock.newestFiles': { title: 'settings.newestFiles', note: 'settings.newestFiles.note', also: 'settings.newestFiles.also' },
  'dock.glass': { title: 'settings.glass', note: 'settings.dockGlass.note', also: 'settings.glass.also', choices: glassChoices },
});
