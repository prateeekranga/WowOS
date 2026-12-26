# Changes

What is new for the people who use WowOS, newest first. How far each part has been tried is in
[ROADMAP.md](ROADMAP.md).

Up to version 0.3.2 the program went by the working name Oriel. What was written about those versions is kept as it
was written: where it says Oriel and `oriel.exe`, read WowOS and `wowos.exe`.

## 0.4.0

Not released yet.

### Changed

- **The program is called WowOS.** Oriel was the name it had while it was first tried out. The program file is
  `wowos.exe`, and the small program that watches over the taskbar is `wowos-guard.exe`.
- **Nothing of yours is lost by that.** If you used Oriel on this computer, WowOS goes on with the same settings, the
  same dock and App Grid, and it still knows the picture your desktop had before: it keeps using the folders that Oriel
  made. A settings file that you saved from Oriel can be loaded as before.
- **An old copy and a new one never run at once.** If you start WowOS while Oriel runs, it asks whether to quit the
  other one and use this one instead. If Oriel opened when you sign in, WowOS does so from then on.
- Copies that you save of a wallpaper design go into the folder WowOS in your Pictures folder. Those you saved before
  stay where they are, in the folder Oriel.

## 0.3.2

Not released yet.

### Changed

- **Only one bar at the bottom of the screen.** When you start Oriel, the Windows taskbar goes away and the dock takes its
  place, and the Windows key opens Search. The taskbar is back as soon as you quit Oriel.
- **Show Windows Taskbar**, a new line in the menu at the far left of the menu bar, brings the taskbar back for a
  moment, for something that is only there, such as the small icons beside its clock. The same line hides it again,
  and if you forget, the next start of Oriel does. Search finds it too.
- If you want the taskbar to stay every time, switch off Hide the Windows Taskbar in Settings, under General, or start
  Oriel with `oriel.exe --beside`.
- **Starting a new version while an old one runs** no longer does nothing. Oriel asks whether to quit the other one and
  use this one instead. If the old one opened when you sign in, the new one does so from then on.
- If Oriel cannot hide the taskbar, it goes on beside it and says why in Settings, under General.

## 0.3.1

Not released yet.

### Repaired

- **File Explorer goes by its own name.** On computers that came with an advertisement in the Start menu, such as the one
  for Dropbox, the menu bar and the dock showed that name and its icon for every folder window. A command prompt that
  another program has added to the Start menu can no longer lend its name to other windows either.
- Web links that are written as a shortcut to File Explorer are no longer listed among your apps.

## 0.3.0

Not released yet.

### New

- **A short welcome.** The first time you start Oriel it shows four short steps: what it is, a look to choose, where
  things are, and what to switch on. You can skip them. To see them again, open Settings, About and press Show the
  welcome.
- **App icons in one shape.** Every app sits on a tile of the same shape and size, so that the dock and the App Grid
  look even. If you like each app's own picture better, choose As they are in Settings, under Appearance, in the row
  App icons.
- **App Switcher.** Hold `Alt` and press `Tab` to see an icon for every open app, with the one you used last first. A
  quick press goes straight back to the app you used before. It is off until you switch it on in Settings, under
  Keyboard Shortcuts. While it is off, Windows' own list opens as always.
- **Hide the Windows taskbar from Settings.** There is a switch for it under General now. The taskbar goes for a trial
  of 20 seconds and comes back by itself unless you press Keep. From then on Oriel takes its place at every start, and
  the Windows key opens Search, which has a switch of its own. The taskbar is back when you switch this off or quit
  Oriel.
- **Six ready-made styles.** As It Comes, Clear Day, Ink, Paper, Quiet and Large each set the glass, the colors, the menu
  bar, the dock and the Control Hub with one click (Settings, Appearance, Style). A style leaves your wallpaper alone
  unless you tick Also change the wallpaper. Undo takes it back.
- **A dock in four looks**, Shelf, Capsule, Ledge and Bare. Under them you set how far it floats from the edge, how round it
  is, the space between the icons, how much they grow under the pointer, the mark for open apps, and how long the dock waits
  before it comes and goes. A small dock on the page shows each change as you make it.
- **Your choice of icons in the dock.** Files, App Grid, Downloads and the Recycle Bin can each stand before the apps or
  after them, or not be there at all. There is a new tile that shows today's date and opens the calendar; it is off at first.
- **More for a click in the dock.** A click on an app with several windows can show all of them to choose from, and a middle
  click can open a new window or close the app's windows.
- **A menu bar of your own.** Choose its symbols and their order, the space between them, one of five forms of the date, the
  date under the time, one of six logos, and what a click on the logo opens. The bar can be two rounded pieces with the
  wallpaper between them. A right-click on the bar has the list of symbols, too.
- **What is playing, in the menu bar.** Its symbol is off until you choose it, under Menu Bar, Symbols.
- **The calendar inside the Control Hub.** Choose A tab in the Control Hub (Settings, Control Hub, Calendar), and a click on
  the time opens the Control Hub on its tab Today. Unless you choose this, the calendar stays a panel of its own.
- **Search with a preview.** A pane beside the list shows what is selected: a picture, the beginning of a text, the size and
  the date of a file, or the open windows of an app. Search also comes in three sizes and at three places on the screen.
- **Search finds what you want it to find.** Open windows, pages of Windows Settings, actions, sums, files and the web can
  each be switched off. There are six web engines, or an address of your own. If you allow it, Search puts first what
  you open most; it is off until you switch it on, and what it learns stays on your computer.
- **An App Grid that fits you.** It can open as a window in the middle of the screen. You choose the size of the icons, how
  many stand across and down, whether they have names, what is behind them and how dark it is, whether the dock stays in
  view, and whether it opens at the page you left.
- **Hide an app from the App Grid** with a right-click. Search still finds it, and Settings brings it back.
- **Four new wallpapers**: Ribbons, Clear Night, Shallows and Sands. That makes eight designs of Oriel's own.
- **More from the wallpapers.** Turn the colors of a design, get a new picture every day, and have a different one on each
  display. Any takes one of the designs for you. While a design is up, Another Wallpaper in Search draws a new picture of it.
- **Your own pictures as a slideshow.** Choose a folder, and Windows shows its pictures one after the other. Oriel starts the
  slideshow and never changes your pictures.
- **A settings file.** Save your looks, sizes, colors and choices into one file, and load them again, here or on another
  computer (Settings, General). What belongs to one computer is not in it, and stays as it is when you load one: your
  wallpaper, the apps and folders in your dock, the order and the hidden apps of the App Grid, what starts with Windows,
  whether the taskbar is hidden, the address of your own web search and what Search has learned. Undo takes a loaded file
  back.

### Changed

- Menus, panels, Search, the App Grid and Quick Preview fade out when you close them, instead of vanishing. With fewer
  animations they still go at once.
- Something very bright behind dark glass, such as a pale sun, keeps the color of the light around it. Before, it turned into a
  gray disc.
- Search finds Oriel's own settings one by one, such as the seconds of the clock, and opens Settings at that row.
- While a menu or a panel is open, the menu bar answers a click over its whole height; its lower part, beside the panel,
  did not before. A click in the space around a panel puts the panel away.
- Remove from Dock is in the menu of Oriel's own icons now, too, and Settings, under Dock, brings them back.
- When the menu bar is too narrow for everything, the title of what is playing goes first, then the menus from Help
  backwards. The time always stays.
- Settings has a page for the App Grid, and a small picture on the pages for the dock, Search and the App Grid shows what you
  have chosen.
- Large text, contrast themes, the keyboard and screen readers are served better. The dock, the App Grid, Search and the
  calendar make room for very large text. In a contrast theme you see which button has the keyboard and which page of the
  App Grid you are on. A screen reader hears what a choice in the App Grid's menu did.

### Fixed

- A program that has only a small picture was shown tiny, in a thin frame. It fills its square now.

### Before you update from 0.2.0

- Quit the old version first. Your settings stay, and what is new starts with its usual value, so Oriel looks much as it did.
  Three things you will see: the app icons sit on tiles of one shape, menus and panels fade out when you close them, and if
  your wallpaper design is Any, it can be another one.
- If you go back to 0.2.0, it reads the settings that 0.3.0 has saved, but it does not know the new ones, and loses them when
  it saves its own.

## 0.2.0

Not released yet.

### New

- **Glass of two kinds.** The bar, the dock and the panels bend what is behind them along their edges, like
  a lens. The look from before is still there: Settings, Appearance, Glass, Frosted. There are five strengths,
  from Clear to Solid.
- **An accent color**, and light or dark text on glass, on the same page. As before, the text finds its
  color by itself if you do not choose one.
- **Wallpapers drawn by Oriel.** Four designs, Haze, Ridges, Silk and Cut Paper, in several sets of colors, light and
  dark. They are drawn on your computer at the size of your display. Oriel leaves your wallpaper alone until
  you click a design, and Put Back the One from Before brings the old picture back.
- **Four looks for the Control Hub**, Tiles, List, Board and Rings. You choose which parts and which quick
  switches it shows, and in what order. It can also show how busy the processor and the memory are.
- **Folders of your own in the dock.** Drag one there from File Explorer. A click shows its newest files, and
  files dropped on it go into it.
- **Settings that are easier to find and to undo.** A field finds a setting by what it does, a button puts a page
  back to its usual values, and Undo takes that back.
- **Search knows its way around Windows.** It finds 40 more pages of Windows Settings, Device Manager and Disk
  Management, and it understands the words people use, such as "add or remove programs". It also opens the pages of
  Oriel's own Settings.

### Changed

- The Control Hub has a new symbol in the menu bar, three small sliders, and the App Grid has a new icon in the
  dock.
- Games that fill the screen keep `Alt+Space` and Oriel's other shortcuts to themselves. A shortcut that another
  program was holding works a few seconds after that program has let go of it.
- Glass keeps the picture of your wallpaper in more cases. If the file cannot be read, Oriel uses the copy that Windows
  has of it, and tries again a little later if there is none.
- If you let the uninstaller delete Oriel's data, it puts your old wallpaper back first.

### Before you update from 0.1.0

- Quit the old version first.
- Your settings stay. Oriel 0.1.0 cannot read them any more once 0.2.0 has saved them. The old file is kept beside
  the new one, as `%APPDATA%\Oriel\settings.json.v1`.
- If "Open Oriel when I sign in" was on and the program lies in another folder now, switch it off and on again.

## 0.1.0

The first test version, from 25 December 2026: menu bar, dock, Search, App Grid, All Windows, Quick Preview,
Screen Corners, Control Hub, Today, and Settings.
