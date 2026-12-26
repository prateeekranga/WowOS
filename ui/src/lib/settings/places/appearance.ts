import { onPage } from '../place';
import { glassChoices } from './glass';

// The rows of the page Appearance, in the order the page draws them. The rows of `appearance.*` are WowOS's own choices; those that begin with
// `windows.` say what Windows decides (the theme, its accent colour, its two switches) and are no setting of ours.

/** The names of the five steps, which are those of the rows of the menu bar and the dock without `same`. */
const steps = {
  clear: glassChoices.clear,
  thin: glassChoices.thin,
  standard: glassChoices.standard,
  dense: glassChoices.dense,
  solid: glassChoices.solid,
} as const;

export const places = onPage('appearance', {
  // The three rows of the styles are no setting of ours: the cards each write the whole list of `lib/settings/styles.ts` at once, the tick says whether
  // the picture of the style goes on the desktop too (it is no setting, so that no style changes the wallpaper unasked), and the button takes a style back.
  'appearance.styles': { title: 'settings.style.title', note: 'settings.style.note', also: 'settings.style.also' },
  'appearance.styleWallpaper': { title: 'settings.style.wallpaper', note: 'settings.style.wallpaper.note', also: 'settings.style.wallpaper.also' },
  'appearance.styleUndo': { title: 'settings.style.undo', also: 'settings.style.undo.also' },
  'appearance.material': {
    title: 'appearance.material.title',
    note: (s) => (s.appearance.reduceTransparency ? 'appearance.material.off' : 'appearance.material.note'),
    also: 'appearance.material.also',
    choices: { liquid: 'appearance.material.liquid', frosted: 'appearance.material.frosted' },
  },
  // While Windows has transparency off every surface is solid, which the notes of the kind and the strength say in place of what they do; the cards of the
  // strength are then dimmed and cannot be used, those of the kind can (the choice waits for transparency to come back).
  'appearance.glass': {
    title: 'appearance.strength.title',
    note: (s) => (s.appearance.reduceTransparency ? 'appearance.strength.off' : 'appearance.strength.note'),
    also: 'appearance.strength.also',
    choices: steps,
  },
  // No setting of ours: a button that opens the page of Windows where transparency is switched on again. It is there only when it is off.
  'windows.transparencyOff': {
    title: 'appearance.transparencyOff.title',
    also: 'appearance.transparencyOff.also',
    when: (s) => s.appearance.reduceTransparency,
  },
  'appearance.accent': {
    title: 'appearance.accent.title',
    // The disc of the wallpaper's colour says so when the picture has none.
    note: (s) => (s.appearance.wallpaperAccent === null ? 'appearance.accent.none' : 'appearance.accent.note'),
    also: 'appearance.accent.also',
    choices: {
      blue: 'appearance.accent.blue',
      teal: 'appearance.accent.teal',
      green: 'appearance.accent.green',
      amber: 'appearance.accent.amber',
      red: 'appearance.accent.red',
      pink: 'appearance.accent.pink',
      violet: 'appearance.accent.violet',
      graphite: 'appearance.accent.graphite',
      windows: 'appearance.accent.windows',
      wallpaper: 'appearance.accent.wallpaper',
    },
  },
  'appearance.text': {
    title: 'appearance.text.title',
    note: 'appearance.text.note',
    also: 'appearance.text.also',
    choices: { auto: 'appearance.text.auto', light: 'appearance.text.light', dark: 'appearance.text.dark' },
  },
  'appearance.appIcons': {
    title: 'appearance.appIcons.title',
    note: 'appearance.appIcons.note',
    also: 'appearance.appIcons.also',
    choices: { shape: 'appearance.appIcons.shape', plain: 'appearance.appIcons.plain' },
  },
  'appearance.motion': {
    title: 'appearance.motion.title',
    note: (s) => (s.appearance.windowsReduceMotion ? 'appearance.motion.off' : 'appearance.motion.on'),
    also: 'appearance.motion.also',
    choices: { windows: 'appearance.motion.windows', fewer: 'appearance.motion.fewer' },
  },
  'windows.theme': { title: 'appearance.windowsMode.title', note: 'settings.theme.note', also: 'settings.theme.also' },
  'windows.accent': { title: 'appearance.windowsAccent.title', note: 'settings.fromWindows', also: 'settings.accent.also', shows: true },
  'windows.transparency': { title: 'settings.transparency', note: 'settings.fromWindows', also: 'settings.transparency.also', shows: true },
  'windows.motion': { title: 'settings.motion', note: 'settings.fromWindows', also: 'settings.motion.also', shows: true },
  'windows.visualEffects': { title: 'settings.visualEffects', also: 'settings.visualEffects.also' },
});
