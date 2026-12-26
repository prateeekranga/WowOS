// The words of the ready-made styles and of the settings file: the names of the styles, the tick that lets a style change the wallpaper too, and
// what saving and loading a file says. Only the Settings window loads this table. The rows themselves are written where the styles are built.

export const stylesEn = {
  // The row of cards on the page Appearance.
  'settings.style.title': 'Style',
  'settings.style.note': 'Sets the glass, the colors, the menu bar, the dock and the Control Hub together. Undo takes it back.',
  // The names of the styles, in the order of their cards.
  'settings.style.asItComes': 'As It Comes',
  'settings.style.clearDay': 'Clear Day',
  'settings.style.ink': 'Ink',
  'settings.style.paper': 'Paper',
  'settings.style.quiet': 'Quiet',
  'settings.style.large': 'Large',
  // What a screen reader says of each card: the name alone leaves out what the picture shows.
  'settings.style.asItComes.say': 'As It Comes: WowOS as it is out of the box.',
  'settings.style.clearDay.say': 'Clear Day: clear glass, a rounded menu bar and a dock that floats like a capsule.',
  'settings.style.ink.say': 'Ink: dense dark glass with light text, a graphite accent, and a smaller dock that does not magnify.',
  'settings.style.paper.say': 'Paper: dense light glass with dark text and an amber accent.',
  'settings.style.quiet.say':
    'Quiet: thinner glass, a graphite accent, a smaller dock with no panel that hides when a window covers it and does not magnify, and the Control Hub as a list.',
  'settings.style.large.say': 'Large: dense glass, a taller menu bar and a larger dock.',
  'settings.style.also':
    'style styles look theme ready-made ink paper quiet large clear day as it comes appearance whole set together calm simple minimal minimalist plain clean less clutter tidy',
  // The tick beside the cards, which starts off, so that no style puts a picture on the desktop unasked.
  'settings.style.wallpaper': 'Also change the wallpaper',
  'settings.style.wallpaper.note': 'Puts the picture of the style on your desktop too. Undo brings your own back.',
  'settings.style.wallpaper.also': 'style wallpaper picture background desktop tick checkbox with the style',
  // Taking a style back: the row beside the cards, and the line under every other page.
  'settings.style.undo': 'Take the style back',
  'settings.style.undo.also': 'undo style back revert restore previous before look',
  'settings.style.was': 'A style was applied.',

  // Saving and loading the settings as a file. What is said when a file is refused is in `en.ts` (`setting-error.ts` says it, for any window).
  'settings.file.save': 'Save Settings',
  'settings.file.save.note':
    'Puts your looks, sizes, colors and choices into one file. Your wallpaper, the apps in your dock and what starts with Windows stay as they are.',
  'settings.file.save.also': 'settings file save export backup copy keep write share friend send give transfer another computer move',
  'settings.file.save.button': 'Save…',
  'settings.file.load': 'Load Settings',
  'settings.file.load.note':
    'Takes the choices from a file that WowOS saved. Undo takes them back. Your wallpaper, the apps in your dock and what starts with Windows stay as they are.',
  'settings.file.load.also': 'settings file load import restore backup open read friend another computer move',
  'settings.file.load.button': 'Load…',
  'settings.file.saved': 'Your settings were saved in the file you chose.',
  'settings.file.loaded': 'Your settings were loaded.',
  'settings.file.loaded.none': 'Nothing in that file could be used here.',
  'settings.file.left': 'Some choices were left out because they stay on this computer.',
  // The line under the page that offers to take a loaded file back.
  'settings.file.was': 'A settings file was loaded.',
} as const;
