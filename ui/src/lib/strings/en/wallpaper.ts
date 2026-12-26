// The words of the Wallpaper page. Loaded with the Settings window, like `settings.ts`: no other window asks for them (a test sees to it).
//
// A key says what the text is and never the name of a setting (`wallpaper.design` is a setting; its row is `wallpaper.row.design`), because a file
// that names the setting with the same string would be taken for one that asks for the text. A row has a title, a note, and other words that it is
// found by (`.also`, plain words as a person says them). Notes that stand under a group of rows and not in one are `about`.

export const wallpaperEn = {
  // On your desktop now
  'wallpaper.row.now': 'On your desktop now',
  'wallpaper.row.now.also': 'wallpaper background desktop picture current showing drawing leaves alone',
  'wallpaper.display': 'Display {number}',
  'wallpaper.state.alone': 'WowOS leaves your wallpaper alone.',
  'wallpaper.state.alone.more': 'Choose a design below to put one of WowOS’s on your desktop.',
  'wallpaper.state.ours': 'Drawn by WowOS at exactly the pixels of your display.',
  'wallpaper.state.drawing': 'Drawing your new picture…',
  'wallpaper.state.drawing.more': 'Windows takes a moment to show it.',
  'wallpaper.state.back': 'Putting your old picture back…',
  'wallpaper.state.back.more': 'Windows takes a moment to show it.',
  'wallpaper.state.other': 'You chose another picture in Windows, so WowOS leaves it alone.',
  'wallpaper.state.other.more': 'Another One, or a click on a design, puts WowOS’s picture back.',
  'wallpaper.state.refused': 'Windows did not take the picture.',
  'wallpaper.state.refused.more': 'Your desktop may still show the old one. A click on a design tries again.',
  // Said while WowOS leaves the wallpaper to Windows and the core says that something was refused: a putting back that did not work on every display.
  'wallpaper.state.partly': 'Your old picture may not be back on every display.',
  'wallpaper.state.partly.more': 'WowOS still keeps it. Try Put Back the One from Before again.',
  // The same where nothing is kept: what was there before is not known any more (the note of it is lost, and WowOS's may still be up), or only a look
  // at the desktop did not work.
  'wallpaper.state.unchecked': 'WowOS has no old picture to put back.',
  'wallpaper.state.unchecked.more': 'If WowOS’s picture is still up, choose another one in Windows Settings, Personalization, Background.',
  'wallpaper.state.safe': 'WowOS is running in a mode that changes nothing on this computer, so your wallpaper is left alone.',
  'wallpaper.state.safe.more': 'Saving a copy still works.',
  // Said while the wallpaper is the slideshow of the folder of the person's own pictures, which Windows shows and WowOS only starts.
  'wallpaper.state.starting': 'Starting your slideshow…',
  'wallpaper.state.starting.more': 'Windows takes a moment to show it.',
  'wallpaper.state.folder': 'Windows shows the pictures of “{name}”.',
  'wallpaper.state.folder.more': 'One after the other. How often, in what order and how they fit the screen is set below.',
  'wallpaper.state.folderOther': 'You chose another picture in Windows, so WowOS leaves it alone.',
  'wallpaper.state.folderOther.more': 'Choose Folder below brings your pictures back, and a click on a design puts WowOS’s picture up.',
  'wallpaper.state.folderGone': 'The folder of your pictures is not there any more.',
  'wallpaper.state.folderGone.more': 'Your desktop was left as it was. Choose a folder to show other pictures.',
  'wallpaper.state.folderEmpty': 'There is no picture in your folder that Windows can show.',
  'wallpaper.state.folderEmpty.more': 'Your desktop was left as it was. Put pictures in the folder, or choose another folder.',
  'wallpaper.state.folderRefused': 'Windows did not take your pictures.',
  'wallpaper.state.folderRefused.more': 'Your desktop may still show the old one. Choose the folder again to try once more.',

  // Design, colors, light and dark
  'wallpaper.row.design': 'Design',
  'wallpaper.row.design.note':
    'A click puts it on your desktop, drawn for the exact size of your screen. Any takes one of the designs for you. Below you can also save it in up to 8K.',
  'wallpaper.row.design.also':
    'another one previous earlier last go back new picture different draw again haze ridges silk cut paper hills mountains mist cloth fabric folds sheets layers sky picture style look pick choose change set wallpaper background desktop drawn ribbons waves clear night stars milky way shallows beach sea shore water sands dunes desert any random surprise',
  'wallpaper.design.haze': 'Haze',
  'wallpaper.design.ridges': 'Ridges',
  'wallpaper.design.silk': 'Silk',
  'wallpaper.design.paper': 'Cut Paper',
  'wallpaper.design.ribbons': 'Ribbons',
  'wallpaper.design.night': 'Clear Night',
  'wallpaper.design.shallows': 'Shallows',
  'wallpaper.design.sands': 'Sands',
  'wallpaper.design.any': 'Any',
  'wallpaper.say': '{design}, {colors}, {scheme}',
  'wallpaper.light': 'light',
  'wallpaper.dark': 'dark',
  'wallpaper.row.colors': 'Colors',
  'wallpaper.row.colors.also': 'colour tint blue green rose pink red violet purple graphite grey gray sand beige palette wallpaper background picture hills',
  'wallpaper.colors.blue': 'Blue',
  'wallpaper.colors.green': 'Green',
  'wallpaper.colors.rose': 'Rose',
  'wallpaper.colors.violet': 'Violet',
  'wallpaper.colors.graphite': 'Graphite',
  'wallpaper.colors.sand': 'Sand',
  'wallpaper.row.scheme': 'Light or dark picture',
  'wallpaper.row.scheme.note': 'With dark mode, the desktop changes when you switch dark mode in Windows or in the Control Hub.',
  'wallpaper.row.scheme.also': 'dark light wallpaper background desktop follow always',
  'wallpaper.scheme.theme': 'With dark mode',
  'wallpaper.scheme.light': 'Always light',
  'wallpaper.scheme.dark': 'Always dark',
  'wallpaper.row.hue': 'Turn the colors',
  'wallpaper.row.hue.note': 'Turns every color of the picture round the color wheel. In the middle it is the picture as it was drawn.',
  'wallpaper.row.hue.also': 'hue tint color colour turn rotate shift warmer cooler wheel purple pinker greener wallpaper background picture',
  'wallpaper.hue.turned': '{degrees}°',

  // A new picture by itself, and several displays
  'wallpaper.row.change': 'Change it by itself',
  'wallpaper.row.change.note':
    'After midnight WowOS draws another picture, in the same colors. It keeps the design you chose; with Any the design changes too. A picture you chose in Windows is left alone.',
  'wallpaper.row.change.note.later':
    'After midnight WowOS draws another picture, in the same colors. It starts once you choose a design; with Any the design changes too.',
  'wallpaper.row.change.also': 'change daily day new picture every day automatic automatically rotate refresh different morning midnight wallpaper background',
  'wallpaper.change.never': 'Never',
  'wallpaper.change.day': 'Every day',
  'wallpaper.row.displays': 'On several displays',
  'wallpaper.row.displays.note': 'Every display shows the same picture, or each has its own, drawn for its own size. The main display keeps the picture you see here.',
  'wallpaper.row.displays.also': 'displays monitors screens second several multiple each different same picture wallpaper background',
  'wallpaper.row.displays.folder': 'Windows shows the pictures of your folder on every display by itself.',
  'wallpaper.displays.same': 'The same picture',
  'wallpaper.displays.own': 'Its own picture',

  // Another One, Previous One
  'wallpaper.row.another': 'Another One',
  'wallpaper.row.another.note': 'Draws another picture in the same design and colors.',
  'wallpaper.row.another.also': 'another one new next different random shuffle picture draw again',
  'wallpaper.button.another': 'Another One',
  'wallpaper.row.previous': 'Previous One',
  'wallpaper.row.previous.note': 'Goes back through the last eight pictures that were on your desktop.',
  'wallpaper.row.previous.off': 'No earlier picture yet.',
  'wallpaper.row.previous.day': 'Not while a new picture comes every day.',
  'wallpaper.row.previous.also': 'previous one back earlier last go back undo picture',
  'wallpaper.button.previous': 'Previous One',

  // The folder of the person's own pictures: Windows shows it as a slideshow, WowOS only starts it
  'wallpaper.row.folder': 'Your own pictures',
  'wallpaper.row.folder.note': 'Windows shows the pictures of a folder you choose, one after the other. WowOS only starts it and never changes your pictures.',
  'wallpaper.row.folder.also':
    'folder pictures photos images own personal holiday slideshow slide show choose browse wallpaper background desktop how often every minutes hour day timer interval shuffle random order mix fit fill stretch crop bars letterbox',
  'wallpaper.button.folder': 'Choose Folder…',
  'wallpaper.folder.is': 'Folder: {name}',
  'wallpaper.folder.busy': 'A window for choosing a folder is open already.',
  'wallpaper.folder.failed': 'That folder could not be used.',
  'wallpaper.row.every': 'New picture every',
  'wallpaper.row.every.note': 'How often Windows goes on to the next picture of your folder.',
  'wallpaper.row.every.also': 'slideshow interval how often minutes hour day timer speed change picture folder',
  'wallpaper.every.halfHour': '30 minutes',
  'wallpaper.every.hour': '1 hour',
  'wallpaper.every.day': '1 day',
  'wallpaper.row.shuffle': 'Shuffle',
  'wallpaper.row.shuffle.note': 'The pictures come in a random order and not by their names.',
  'wallpaper.row.shuffle.also': 'shuffle random order mix slideshow pictures folder',
  'wallpaper.row.fit': 'Fit to the screen',
  'wallpaper.row.fit.note': 'Fill covers the whole screen and may cut off the edges of a picture. Fit shows all of it, with bars where it does not match the screen.',
  'wallpaper.row.fit.also': 'fit fill stretch crop size scale picture screen bars letterbox center folder slideshow',
  'wallpaper.fit.fill': 'Fill the screen',
  'wallpaper.fit.fit': 'Fit inside',

  // Save a copy
  'wallpaper.row.save': 'Save a copy',
  'wallpaper.row.save.note': 'Goes into the WowOS folder of your Pictures folder. Your desktop stays as it is.',
  'wallpaper.row.save.also': 'save copy export file 4K 5K 6K 8K png jpeg resolution size big large pixels download picture',
  'wallpaper.size.list': 'Size',
  'wallpaper.size.display': 'This display',
  'wallpaper.size.4k': '4K',
  'wallpaper.size.5k': '5K',
  'wallpaper.size.6k': '6K',
  'wallpaper.size.8k': '8K',
  'wallpaper.size.option': '{name} ({pixels} pixels)',
  'wallpaper.button.save': 'Save a Copy',
  'wallpaper.button.stop': 'Stop',
  'wallpaper.button.show': 'Show in Folder',
  'wallpaper.save.saving': 'Saving a copy…',
  'wallpaper.save.progress': 'How much of the copy is saved',
  'wallpaper.save.saved': 'Saved as {name}.',
  'wallpaper.save.stopped': 'Stopped. Nothing was saved.',
  'wallpaper.save.failed': 'The copy could not be saved.',
  'wallpaper.save.busy': 'A copy is being saved already.',
  'wallpaper.save.about':
    'The desktop itself always gets a picture with exactly the pixels of your display, as sharp as it can be. A copy can be larger, for another screen. Everything is drawn on this computer, and nothing is downloaded.',

  // Put back
  'wallpaper.row.restore': 'Put Back the One from Before',
  'wallpaper.row.restore.note': 'Puts back the wallpaper you had before WowOS changed it.',
  'wallpaper.row.restore.off': 'Nothing to put back yet.',
  'wallpaper.row.restore.own': 'Your own picture is up.',
  'wallpaper.row.restore.also': 'put back old picture original restore before wallpaper windows',
  'wallpaper.button.restore': 'Put Back the One from Before',
  'wallpaper.restore.safe': 'WowOS is running in a mode that changes nothing on this computer.',
  'wallpaper.restore.failed': 'The old picture could not be put back.',
  // Said only while the old background was Windows Spotlight, before and after the putting back.
  'wallpaper.restore.spotlight':
    'Your old background was Windows Spotlight, so what comes back is the picture it showed, and you switch Spotlight itself on again in Windows Settings.',
  'wallpaper.restore.about':
    'With several virtual desktops, a new wallpaper reaches only the one in front. A program from the maker of your computer that moves the picture a little to protect the screen shows its own copy, which can look a little less sharp.',
} as const;
