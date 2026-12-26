// What the Dock page says of what 0.3.0 added: the shelf, the gap, the marks, which of WowOS's own icons there are and where, the clicks, and
// how soon the dock comes and goes. Only the Settings window loads this table (`strings/settings.ts`); the rows that were there before are in
// `settings.ts`. A key says what the text is and never the name of a setting, and a row has a title, a note, other words that it is found
// by (`.also`, plain words as a person says them), and where it can be dimmed, the reason.

export const dockEn = {
  // The four ready-made looks of the dock: cards that each set the shelf, its distance from the edge, its roundness, the space between the icons and the glass.
  'settings.dockLook': 'Look',
  'settings.dockLook.note': 'Four ready-made looks. Each one sets the shelf, how far it floats, how round it is, the space between icons and the glass.',
  'settings.dockLook.also': 'dock look style theme ready-made shelf capsule ledge bare floating edge round pill glass panel icons only',
  'settings.dockLook.shelf': 'Shelf',
  'settings.dockLook.capsule': 'Capsule',
  'settings.dockLook.ledge': 'Ledge',
  'settings.dockLook.bare': 'Bare',
  // What a screen reader says of a card, since the picture is not read.
  'settings.dockLook.shelf.say': 'Shelf, a floating panel',
  'settings.dockLook.capsule.say': 'Capsule, a round and lighter panel with more space between icons',
  'settings.dockLook.ledge.say': 'Ledge, a darker panel joined to the edge of the screen',
  'settings.dockLook.bare.say': 'Bare, icons without a panel',

  'settings.dockShelf': 'Dock panel',
  'settings.dockShelf.note': 'The panel the icons stand on. With None, only the icons show.',
  'settings.dockShelf.also': 'dock shelf background panel plate base tray capsule ledge bare floating edge frame look style shape glass',
  'settings.dockShelf.free': 'Floating',
  'settings.dockShelf.edge': 'On the edge',
  'settings.dockShelf.none': 'None',

  'settings.dockEdgeGap': 'Distance from the edge',
  'settings.dockEdgeGap.note': 'How far the dock floats from the edge of the screen.',
  'settings.dockEdgeGap.also': 'dock gap margin space edge float closer further away bottom side move',
  'settings.dockEdgeGap.off': 'The panel is on the edge of the screen, so there is no distance to set. Choose Floating in “Dock panel” to set it.',

  'settings.dockRoundness': 'Roundness',
  'settings.dockRoundness.note': 'How round the corners of the shelf are.',
  'settings.dockRoundness.also': 'dock corners rounded round square radius pill capsule shelf curve',
  'settings.dockRoundness.off': '“Dock panel” is set to None, so there is nothing to round. Choose Floating or On the edge to round it.',

  'settings.dockSpacing': 'Space between icons',
  'settings.dockSpacing.also': 'dock gap padding apart closer tighter wider spread icons spacing',

  // The row of Magnification: four words that stand for sets of two numbers (`lib/settings/magnify.svelte.ts`).
  'settings.magnify.off': 'Off',
  'settings.magnify.subtle': 'Subtle',
  'settings.magnify.large': 'Large',
  'settings.magnify.custom': 'Custom',
  'settings.dockReach': 'How far magnification reaches',
  'settings.dockReach.note': 'How many icons on each side of the pointer grow.',
  'settings.dockReach.also': 'dock magnification magnify zoom range radius spread neighbors neighbours width fall off',

  'settings.dockDelayShow': 'Wait before it comes back',
  'settings.dockDelayShow.note': 'How long the pointer rests against the edge of the screen before the dock slides out.',
  'settings.dockDelayShow.also': 'dock hide delay wait appears shows slide edge pause timeout auto hide quick slow',
  'settings.dockDelayHide': 'Wait before it slides away',
  'settings.dockDelayHide.note': 'How long the dock stays after the pointer has left it.',
  'settings.dockDelayHide.also': 'dock hide delay wait goes away disappears slide pause timeout auto hide quick slow',
  'settings.dockDelay.off': 'Hide the dock is set to Never, so there is nothing to wait for. Choose When covered or Always above to use this.',
  'settings.seconds': '{seconds} s',

  'settings.dockMark': 'Mark open apps',
  'settings.dockMark.also': 'dock indicator running open apps dot dash line mark windows light underline none off hide',
  'settings.dockMark.none': 'None',
  'settings.dockMark.dot': 'Dot',
  'settings.dockMark.dash': 'Dash',
  'settings.dockMark.windows': 'A dot for each window',
  'settings.dockMarkColor.off': 'Open apps are not marked, so there is no mark to color. Choose Dot, Dash or A dot for each window in “Mark open apps” above.',
  'settings.dockMarkColor': 'Color of the mark',
  'settings.dockMarkColor.note': 'Accent color is the one you chose on the Appearance page.',
  'settings.dockMarkColor.also': 'dock mark dot dash color colour accent light dark tint highlight',
  'settings.dockMarkColor.auto': 'Light or dark',
  'settings.dockMarkColor.accent': 'Accent color',

  // WowOS's own icons: where each stands, or whether it is there at all.
  'settings.dockItem.files': 'Files',
  'settings.dockItem.files.note': 'Opens File Explorer.',
  'settings.dockItem.files.also': 'dock file explorer files folder icon show hide remove move first',
  'settings.dockItem.grid': 'App Grid',
  'settings.dockItem.grid.note': 'Shows all your apps.',
  'settings.dockItem.grid.also': 'dock app grid launchpad launcher apps all applications icon show hide remove move',
  'settings.dockItem.downloads': 'Downloads',
  'settings.dockItem.downloads.also': 'dock downloads folder newest files icon show hide remove move',
  'settings.dockItem.bin': 'Recycle Bin',
  'settings.dockItem.bin.also': 'dock recycle bin trash rubbish delete empty icon show hide remove move',
  'settings.dockItem.today': 'Today tile',
  'settings.dockItem.today.note': 'Shows today’s date and opens the calendar.',
  'settings.dockItem.today.also': 'dock date calendar tile today icon show hide add widget',
  'settings.dockItem.start': 'Before the apps',
  'settings.dockItem.end': 'After the apps',
  'settings.dockItem.off': 'Off',

  'settings.dockItems': 'WowOS’s own icons',
  'settings.dockSeveral': 'App with several windows',
  'settings.dockSeveral.note': 'What a click on its icon does.',
  'settings.dockSeveral.also': 'dock click windows several multiple cycle next choose list picker group icon',
  'settings.dockSeveral.next': 'Go to the next window',
  'settings.dockSeveral.choose': 'Choose from all windows',
  'settings.dockMiddle': 'Middle click on an icon',
  'settings.dockMiddle.also': 'dock middle click wheel button mouse new window close',
  'settings.dockMiddle.none': 'Nothing',
  'settings.dockMiddle.window': 'New window',
  'settings.dockMiddle.close': 'Close its windows',
} as const;
