// The words of the Appearance page that only Settings says. Loaded with the Settings window, like `settings.ts`. They name what the page chooses: the
// kind and strength of glass, the accent, the colour of the text, the animations, and the group of what Windows says. A text is keyed by what it is
// (`appearance.strength.note`), never by the name of its setting (`appearance.glass`), which the stand-in also writes (a test sees to it).

export const appearanceEn = {
  // The kind of glass: two large cards, each a small desktop in that glass.
  'appearance.material.title': 'Glass',
  'appearance.material.note': 'Liquid bends what is behind it at the edges, like a lens. Frosted only blurs it.',
  'appearance.material.off': 'Windows has transparency effects turned off, so all glass is solid for now. The kind you choose shows once they are on again.',
  'appearance.material.also': 'liquid frosted blur blurry lens bend refraction see-through transparent glass kind style old look before',
  'appearance.material.liquid': 'Liquid',
  'appearance.material.frosted': 'Frosted',

  // How much shows through: five cards. While Windows has transparency off, all glass is solid and the row says so.
  'appearance.strength.title': 'Strength',
  'appearance.strength.note': 'How much of the wallpaper shows through the menu bar, the dock, menus and panels. Dense and Solid are the easiest to read.',
  'appearance.strength.off':
    'Windows has transparency effects turned off, so all glass is solid for now. Turn them on in Windows Settings to choose a strength.',
  'appearance.strength.also': 'glass transparent transparency see-through clear thin dense solid opaque more less stronger weaker hard to read readable legible contrast dim',
  'appearance.transparencyOff.title': 'Turn on transparency in Windows',
  'appearance.transparencyOff.also': 'transparency transparent effects solid glass off windows',

  // The colour of what is chosen: the row of a menu, a switch, a slider.
  'appearance.accent.title': 'Accent color',
  'appearance.accent.note': 'The color of the chosen row in menus, of switches and of sliders. Windows and From the wallpaper show the colors they have now.',
  'appearance.accent.none': 'The wallpaper has no clear color right now, so From the wallpaper uses the Windows color.',
  'appearance.accent.also': 'colour color highlight tint blue teal green amber red pink violet graphite grey gray',
  'appearance.accent.blue': 'Blue',
  'appearance.accent.teal': 'Teal',
  'appearance.accent.green': 'Green',
  'appearance.accent.amber': 'Amber',
  'appearance.accent.red': 'Red',
  'appearance.accent.pink': 'Pink',
  'appearance.accent.violet': 'Violet',
  'appearance.accent.graphite': 'Graphite',
  'appearance.accent.windows': 'Windows',
  'appearance.accent.wallpaper': 'From the wallpaper',

  // The colour of the text, which says whether the glass behind it is dark or light.
  'appearance.text.title': 'Text on glass',
  'appearance.text.note':
    'Light text goes on dark glass and dark text on light glass. Automatic follows your wallpaper and Windows’ light or dark mode.',
  'appearance.text.also': 'light dark white black contrast hard to read readable legible automatic colour color',
  'appearance.text.auto': 'Automatic',
  'appearance.text.light': 'Light',
  'appearance.text.dark': 'Dark',

  // How the pictures of apps are drawn. The words are those of the setting: one shape for all, or as Windows gives each.
  'appearance.appIcons.title': 'App icons',
  'appearance.appIcons.note':
    'With one shape for all, the dock and the App Grid look even. “As they are” keeps the picture each app brings.',
  'appearance.appIcons.also': 'icon icons app apps tile tiles shape square rounded uniform even same dock grid picture logo',
  'appearance.appIcons.shape': 'In one shape',
  'appearance.appIcons.plain': 'As they are',

  // Animations can only be taken away: a person who turned them off in Windows never gets them back from here.
  'appearance.motion.title': 'Animations',
  'appearance.motion.on': 'Windows has animations on. “Fewer” keeps WowOS still while Windows goes on animating.',
  'appearance.motion.off': 'Windows has animations turned off, so WowOS keeps still whatever you choose here.',
  'appearance.motion.also': 'animation animations movement motion reduce reduced still fewer less slow bouncy bounce',
  'appearance.motion.windows': 'As in Windows',
  'appearance.motion.fewer': 'Fewer',

  // The group of what Windows decides, which WowOS shows and does not own.
  'appearance.fromWindows': 'From Windows',
  'appearance.windowsMode.title': 'Light or dark',
  'appearance.windowsAccent.title': 'Windows accent color',
} as const;
