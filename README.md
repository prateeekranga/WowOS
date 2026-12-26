<div align="center">

<img src="src-tauri/icons/icon.png" alt="The WowOS mark: an arched window on a blue tile" width="120" height="120">

# WowOS

**A menu bar, a dock, an app grid and one search field for your Windows 11 desktop, written from scratch.**<br>
A Rust core and a Svelte interface. It patches nothing, loads nothing into other programs, needs no
administrator rights and never uses the network.

[![CI](https://github.com/prateeekranga/WowOS/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/prateeekranga/WowOS/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-2a5fe6)](LICENSE)
![Windows 11, 22H2 or later](https://img.shields.io/badge/Windows%2011-22H2%2B-0078d4)
![Rust 1.90 or later](https://img.shields.io/badge/Rust-1.90%2B-b7410e)
![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db)
![Svelte 5](https://img.shields.io/badge/Svelte-5-ff3e00)
![Status: early](https://img.shields.io/badge/status-early-e0a800)

[What it does](#what-it-does-today) · [Pictures](#pictures) · [Build and run](#build-and-run) ·
[Using it](#using-it) · [Getting the taskbar back](#getting-the-taskbar-back) · [Privacy](#privacy) ·
[Questions](#questions-people-ask) · [Contributing](#contributing) · [License](#license)

<img src="docs/assets/desktop.webp" alt="WowOS's menu bar along the top and its dock along the bottom, over a desktop with a few windows" width="100%">

<sub>The menu bar and the dock, on the stage that WowOS is developed on: its real pages over a stand-in desktop with
made-up apps. Every picture on this page is of that stage, and none is of anybody's computer.</sub>

</div>

---

WowOS runs beside Windows Explorer. It does not replace the Windows shell, patch system files or
load code into other programs, and it needs no administrator rights. While it runs, the Windows taskbar is
hidden and the dock stands in its place. The taskbar is back when you quit WowOS, and sooner if you ask for it.

| | |
|:---|:---|
| **Version** | 0.4.0, and early. There is nothing to download yet: you [build it from source](#build-and-run). |
| **Runs on** | Windows 11, version 22H2 or later |
| **Made of** | A Rust core for everything that involves Windows. The interface is Svelte 5, shown in transparent WebView2 windows through Tauri 2. |
| **Leaves alone** | Windows' own files, Explorer and your other programs. No administrator rights, no services, no drivers. |
| **Network** | None: no telemetry, no accounts, no check for updates. See [Privacy](#privacy). |
| **Tests** | 1,735 in Rust and 3,566 of the interface |
| **License** | [MIT](LICENSE) |
| **Earlier name** | Oriel, up to version 0.3.2. If you used it then, [your settings are kept](#questions-people-ask). |

## Pictures

| | |
|:---:|:---:|
| <img src="docs/assets/search.webp" alt="Search with the word no typed: an app, pages of Windows Settings and files" width="100%"><br>**Search**: apps, open windows, files, Windows Settings, sums | <img src="docs/assets/control-hub.webp" alt="The Control Hub: Wi-Fi, Bluetooth, dark mode, keeping awake, brightness, sound, what is playing, battery" width="100%"><br>**Control Hub**, in the look Tiles |
| <img src="docs/assets/app-grid.webp" alt="The App Grid: four rows of apps over the whole screen, with a field to filter them" width="100%"><br>**App Grid**. A made-up app has no icon of its own, and so a plain tile. | <img src="docs/assets/settings-dock.webp" alt="The Dock page of Settings: four looks, the position, the size of the icons, magnification and hiding" width="100%"><br>**Settings**, the Dock page |
| <img src="docs/assets/settings-wallpaper.webp" alt="The Wallpaper page of Settings with WowOS's own designs: Haze, Ridges, Silk, Cut Paper, Ribbons, Clear Night and more" width="100%"><br>**Wallpaper**: eight designs of WowOS's own, drawn on your computer | |

The stage shows the pages as they are, in a browser. The program draws the same pages in windows of their own
over your real desktop, as glass over your own wallpaper.

## Status

Early. There is nothing to download yet: you build it from source, and you can make an installer from your
build. It was renamed from Oriel in version 0.4.0, and under the new name it has so far only been through its
automated tests: nobody has started `wowos.exe` on a desktop yet. What follows was seen with the versions before
the new name. It has run on one computer so far (Windows 11, one display) and has been checked mostly by scripts.
Several displays have only been tried by pretending that there are some, and dragging files or folders
onto the dock only with drags that a script plays, not with a real mouse. Its wallpaper has been put on
the real desktop of that computer once, for ten minutes, and the picture from before came back afterwards.
Slideshows, Windows Spotlight and plain colors as the background before have only been tried in tests, and
so have your own pictures as a slideshow on the desktop and a new picture every day. Most of what is new in
version 0.3.0 has been tried in the running program by a script, but not by hand yet. The keys of the App
Switcher (Alt+Tab), which is off until you switch it on, have never been used on a real desktop. Starting in the
place of the Windows taskbar, which is new in 0.3.2, has had a few runs of a minute or less there. Nobody has used
WowOS for a whole day yet.

## What it does today

- **Menu bar** along the top of every display: a logo menu, the name and menu of the app in front, File /
  Edit / View / Window / Help menus that send each command's usual shortcut to that app, and a status area
  with the time and the symbols you choose: keeping awake, battery, network, sound, input language, what
  is playing, Search and the Control Hub. It goes from edge to edge, or is two rounded pieces with the
  wallpaper between them.
- **Dock** along the bottom, or along the left or right side: pinned and running apps with their real
  icons, magnification, marks for open apps, attention marks, right-click menus, Downloads and the folders
  you keep beside it, each with its newest files, the Recycle Bin, and today's date if you want it there.
  Drag an icon to move it, or out of the dock to remove it. Drop files on an app to open them with it.
  Rest the pointer on an open app to see its windows. On first run the dock starts with the apps pinned to
  your taskbar. It can slide out of the way, always or only while the window in front lies over it. It has
  four looks, Shelf, Capsule, Ledge and Bare, and you can change each part of them. With several displays
  it stays on the main one, or goes to the one you call it to.
- **Search**: apps, open windows, files and folders by name, pages of Windows Settings, WowOS's own
  settings, a few of Windows' tools such as Device Manager, sums and unit conversions, actions such as
  Lock Screen, and web search as a last result. A pane beside the list can show what is selected. It knows
  the words people use: "add or remove programs" finds Installed Apps.
- **App Grid**: every installed app in pages, with type-to-filter, over the whole screen or as a window in
  the middle of it. Put the apps in an order of your own, and in folders, hide those you do not need
  there, and choose how large the icons are and how many stand on a page.
- **All Windows**: every open window side by side as a live picture, or only the windows of one app, to
  go to one or close it.
- **App Switcher**, if you want it: hold `Alt` and press `Tab` to see an icon for every open app, with the one
  you used last first. It is off until you switch it on in Settings, under Keyboard Shortcuts.
- **Screen Corners**, if you want them: push the pointer into a corner of the screen to see your windows
  or the desktop, to open the App Grid or Search, or to lock the screen.
- **Quick Preview**: press Space on a file in File Explorer or on the desktop to see it large without opening
  it. It shows pictures, films, PDFs and texts, and plays sounds. Of any other file it shows the picture
  that Windows has, if there is one. It works on the files in Search and on the newest ones in Downloads
  and in the other folders of the dock too.
- **Control Hub and Today** panels: Wi-Fi, Bluetooth, light and dark mode, keeping the computer awake,
  brightness, volume, where sound comes out and how loud each app is, media controls, and a calendar. The
  Control Hub comes in four looks, Tiles, List, Board and Rings, and you choose which parts and which
  quick switches it shows, and in what order. The calendar is a panel of its own, or a tab in the Control
  Hub.
- **Settings** window: a field to find a setting by what it does, a button on most pages that puts the
  page back to its usual values, and Undo to take that back. Six ready-made styles change the whole look
  with one click, and your settings can be saved in a file and loaded again.
- **App icons in one shape**: every app sits on a tile of the same shape and size, so the dock and the App
  Grid look even. An icon that is a tile already fills it, and any other lies on a light tile, or on a dark
  one if you could not see it on light. Settings can also show each app's own picture as it is.
- **Wallpaper**: eight designs of WowOS's own, Haze, Ridges, Silk, Cut Paper, Ribbons, Clear Night,
  Shallows and Sands, each in sets of colors, light or dark, or following dark mode as you choose. WowOS
  draws one at exactly the pixels of each display, on your computer, and puts it on your desktop, and
  draws a new one every day if you like. Or it has Windows show a folder of your own pictures, one after
  the other. It never touches your wallpaper until you ask for one of these. Put Back the One from Before
  gives you your old picture again, and Save a Copy writes the design into the folder WowOS in your
  Pictures folder, at the size of your display or larger.
- **Glass**: the bar, dock and panels are drawn as glass over your wallpaper. The usual kind, liquid, is
  nearly clear and bends the wallpaper along its edges, like a lens, and the light on its rim follows
  the pointer. The other, frosted, shows a blurred copy of it. There are five strengths, from Clear to
  Solid, and text on glass switches between light and dark by itself to stay readable, whatever the
  wallpaper. Only your wallpaper shows through the glass, never the windows behind it. You can also
  choose an accent color and fewer animations.
- **Taking the taskbar's place**: when you start WowOS, the Windows taskbar goes away, other windows are
  kept out from under the bar and dock, and the Windows key opens Search. The menu at the far left of the
  menu bar shows the taskbar for as long as you need it, and a switch in Settings, under General, keeps it for
  good. This has only had a few short runs on that one computer. The taskbar came back each time. Read
  [Getting the taskbar back](#getting-the-taskbar-back) before you start it.

Not there yet: a dock on every display at once, notifications, icons from the notification area. The
order of work is in [docs/ROADMAP.md](docs/ROADMAP.md).

## Requirements

- Windows 11, version 22H2 or later (WebView2 is part of it).
- [Rust](https://rustup.rs) 1.90 or later and [Node.js](https://nodejs.org) 24 or later.
- A linker, one of:
  - Microsoft's C++ Build Tools (the usual choice for Rust on Windows; the checks on GitHub compile
    and test with them, but a finished program has not been made this way yet), or
  - the llvm-mingw toolchain, which needs no installer and no administrator rights. A script in
    this repository fetches it. WowOS has been built this way so far.

## Build and run

```powershell
git clone https://github.com/prateeekranga/WowOS.git
cd WowOS
npm install
```

If you do not have Microsoft's Build Tools, fetch the alternative toolchain once, then prepare
each new terminal:

```powershell
.\tools\get-toolchain.ps1     # once: about 190 MB to download, 720 MB on disk, inside the repository
. .\tools\dev-env.ps1         # in every new terminal (note the leading dot)
```

Then build the interface and the program:

```powershell
npm run release
.\target\release\wowos.exe
```

Use this rather than `cargo build --release`, above all for a copy you give to someone else: a program
that cargo builds on its own contains your Windows user name.

The bar appears along the top and the dock along the bottom, and the Windows taskbar goes away. Know the way
back first: [Getting the taskbar back](#getting-the-taskbar-back). To keep the taskbar and have the dock above
it, start `.\target\release\wowos.exe --beside`. The very first time a short welcome opens in Settings: four steps for the look, the keys and what to switch on, which you can skip. It
does not come again by itself; Settings, About, Show the welcome brings it back. To quit, open the logo menu
at the left end of the bar and choose Quit WowOS, or run `.\target\release\wowos.exe --quit`. If files
you dropped on Downloads or on a folder in the dock are still being copied, the bar and the dock go at
once and the copy is finished first.

## Using it

- **Open Search** with `Alt+Space`, or with the magnifying glass in the menu bar. If another program
  already holds that shortcut, Settings says so and offers others; if that program lets go of it, it works
  a few seconds later. While a game has the whole screen, it keeps all its keys. How large Search is,
  where on the screen it opens and how many results it shows are in Settings, under Search.
- **Type a name**, or part of one. `Enter` opens what is selected, and `Ctrl+Enter` shows a file in
  its folder. Files are found by name, in the places Windows indexes. A program, script or shortcut
  found that way is shown in its folder and never started.
- **Type a sum** (`15% of 80`) **or a conversion** (`5 km in miles`), and press `Enter` to copy the
  answer.
- **See what is selected** beside the list of results: in Settings, under Search, choose the look List
  with a preview. For a file the pane shows its picture or the beginning of its text, its size and its
  date, and for an open app its windows. Of a file on a server, or one that is only in the cloud, nothing
  is read.
- **Choose what Search finds** on the same page. Open windows, pages of Windows Settings, actions, sums,
  files and the web can each be switched off. With the web off, `Enter` never starts a web search. With it
  on, the search goes to Bing, Google, DuckDuckGo, Brave, Ecosia, Startpage or an address of your own,
  which starts with https:// and has `%s` where your words go. Learn what I open is off until you switch it
  on. The apps, pages and actions you open most then come first, and Search can show them before you type.
- **Click an icon in the dock** to open an app or bring it forward. If it is already in front, a click
  goes to its next window, or minimizes the only one. That last part can be switched off in Settings,
  under Dock. There, too, a click on an app with several windows can show all of them to choose from, and
  a middle click can open a new window or close the app's windows.
- **Rest the pointer on an icon** of an open app to see its windows as small live pictures. Click one to
  go to it, or close it with the button in its corner. Settings can switch this off.
- **Click Downloads**, or a folder you keep in the dock, to see its newest files, with small pictures of
  what is in them. Click one to open it, or hold `Ctrl` as you click to see it in its folder. Programs,
  scripts and shortcuts are always shown in the folder and never started. If you would rather have the
  folder itself, right-click Downloads and switch off Show Newest Files on Click. That is one switch for
  all of them. A folder that takes too long to read, such as one on a server that does not answer, is
  opened in File Explorer instead.
- **Keep a folder in the dock**, next to Downloads. Drag it there from File Explorer and let go between
  two icons, where the pointer says Keep in Dock; the icons make room. Or right-click the thin line
  between the icons, or open Settings, under Dock, and choose Add Folder…. Windows' own window for
  choosing a folder opens. A shortcut to a folder, or a whole drive, will do, but Downloads is there
  already. The dock keeps 20 folders at most, each under the name Windows gives it. Drag a folder along
  the dock to move it, or use Move Left and Move Right in its menu (Move Up and Move Down when the dock
  is at the side). To take it out, drag it off the dock or choose Remove from Dock; the folder itself
  stays as it is. If it is moved or deleted, its icon stays where it is, and a click says that it could
  not be opened. Search finds a kept folder by the name the dock shows, and opens it in File Explorer.
- **Right-click an icon** for the rest. Hold `Shift` as you do to have Force Quit… in place of Quit.
- **Choose how the dock looks** in Settings, under Dock. Shelf is a floating panel, Capsule a rounder and
  lighter one, Ledge a darker one that stands on the edge of the screen, and Bare is icons without a
  panel. Below the four you set each part by itself: the size of the icons, how much they grow under the
  pointer (Off, Subtle, Large or Custom), the panel, its distance from the edge, how round it is, the space
  between the icons, the mark for open apps and its color, and how long the dock waits before it comes back
  or slides away. A small dock on the page shows each change as you make it.
- **Choose WowOS's own icons in the dock** on the same page. Files, App Grid, Downloads and the Recycle
  Bin stand before the apps or after them, or are off, and so does the Today tile, which shows the date,
  opens the calendar and is off at first. Remove from Dock, in the menu of such an icon, switches it off
  as well.
- **See all open windows** side by side with `Win+Ctrl+Up`, or only those of the app in front with
  `Win+Ctrl+Down`; Settings, under Keyboard Shortcuts, has other keys for both. Click one to go to it, or
  close it with the button beside its name. The arrow keys, `Enter` and `Delete` do the same, and `Escape`
  takes you back. All Windows is in the logo menu too, and an open app has Show All Windows in the menu
  of its icon.
- **Go from app to app** with `Alt+Tab`, after you have switched on the App Switcher in Settings, under Keyboard
  Shortcuts. Each open app has one icon, however many windows it has. A quick press goes straight back to the
  app you used before. Keep `Alt` held and you see the whole row: `Tab` and the arrow keys move along it, and
  `Shift+Tab` goes the other way. Let go of `Alt`, press `Enter` or click an icon to go to that app, or press
  `Escape` to stay where you are. Windows' own list opens as before while the switcher is off, while a game
  has the whole screen, and when the window in front runs as administrator.
- **Arrange the App Grid** by dragging its apps. Drop one on another to make a folder, or on the dock to
  keep it there. With a finger, rest it on the app for a moment first. On the keyboard, `Ctrl` and an arrow
  key move an app, `F2` names a folder, and `Ctrl+Z` takes back what you did last. A right-click has the
  rest, such as Sort by Name.
- **Hide an app from the App Grid** with a right-click on it. Search still finds it, and Settings, under App
  Grid, lists the hidden apps, each with the button Show Again. On that page you also choose whether the App
  Grid fills the screen or opens as a window in the middle, how large the icons are, how many stand across
  and down, whether they have names, what is behind them and how dark it is, whether the dock stays in
  view, and at which page it opens.
- **Choose what the menu bar shows** in Settings, under Menu Bar: its height, the File to Help menus, the
  symbols at its right end and their order, the space between them, the battery percentage, the clock
  (seconds, 24 hours, the date and its form, and whether it stands under the time), the logo and what a
  click on it opens, and whether the bar goes from edge to edge or is two rounded pieces. A right-click on
  the bar has the list of symbols, too, and a right-click on the logo always opens its menu. The time always
  stays. When the bar is too narrow for everything, the title of what is playing goes first, then the menus
  from Help backwards.
- **Corners of the screen** do nothing until you choose something for them in Settings, under Screen
  Corners.
- **Look at a file without opening it:** select it in File Explorer or on the desktop and press `Space`. The
  arrow keys go on to other files, and `Space` again or `Escape` puts the preview away. Its button opens the
  file. Settings can switch this off, under Keyboard Shortcuts. In WowOS's own lists it is `Space` for the
  newest files of Downloads or of a folder in the dock, and `Ctrl+Space` for a file in Search, or a click
  on the small eye beside the file.
- **Open the Control Hub** with the symbol of three upright faders in the menu bar. In the usual look,
  the round buttons switch Wi-Fi and Bluetooth; the words beside them open that page of Windows'
  Settings. Click the name of your speakers to choose where sound comes out and how loud each app is.
  Keep Awake holds the display on, and the computer from going to sleep by itself, until you switch it
  off or quit WowOS. A cup in the menu bar shows that it is on.
- **Open the calendar** with a click on the time. In Settings, under Control Hub, the row Calendar makes
  it a tab in the Control Hub. The hub then has the two tabs Controls and Today: its symbol opens the
  first, and the time the second.
- **Choose what the Control Hub shows** in Settings, under Control Hub. Each look is a small picture to
  click. The hub's parts (Wi-Fi and Bluetooth, Quick switches, Display, Sound, Now playing, Processor and
  memory, Battery) and the quick switches it has (Dark Mode, Keep Awake, Lock, Show Desktop, Night Light,
  Do Not Disturb and Mobile Hotspot) are lists in which you switch each one on or off and pull it to the
  place you like. A part your computer does not have, such as a battery on a desktop, is left out without
  a gap. Windows lets no program switch Night Light, Do Not Disturb or Mobile Hotspot, so a press on them
  opens the page of Windows' Settings that belongs to them, as does a right-click on any quick switch.
  The load of the processor and of the memory is read only while the hub shows it. A hub with nothing in
  it says so, and offers this page. The button Open Control Hub on the page opens the real one, to look
  at it.
- **Drop files on an icon** to open them with that app, or on Downloads, a folder you keep in the dock
  or the Recycle Bin to put them there. The pointer says what will happen before you let go. Hold them
  over a running app for a moment and its window comes forward, so that you can drop them in it.
- **To move the dock** to the left or right side, or back to the bottom, right-click the thin line
  between its icons, or choose Position in Settings, under Dock.
- **With several displays**, each has a menu bar, and what you open appears on the display where you
  opened it; Search and its shortcut take the display you are working on. Under Settings you can keep
  the bar to the main display, and let the dock go to any of them: hold the pointer for half a second
  against the edge of a display where the dock would be, and it comes there.
- **Settings** are in the logo menu at the left end of the bar. Press `Ctrl+F` in the window, or click the
  field at the top, and type what you are after, such as "dock size" or "clock": the rows that fit are
  listed, and the one you choose is brought into view and lit for a moment. Most pages have Reset This Page
  at the bottom, which puts that page's settings back to their usual values; the apps and folders in the
  dock, the apps hidden from the App Grid and Learn what I open are left as they are. Right after, a line
  says what was reset and offers Undo, which still works after you have closed the window. Dock
  Settings…, in the menu of the thin line between the dock's icons, opens Settings on the page for the
  dock.
- **Save your settings in a file** with Save… in Settings, under General, and take them from it with
  Load…, on this computer or on another. The file has your looks, sizes, colors and choices. It does not
  have your wallpaper, the apps and folders in your dock, the order of the App Grid and the apps hidden
  from it, the address of a web search of your own, what Search has learned, whether WowOS opens when you
  sign in, or whether it hides the Windows taskbar: all of these stay as they are when you load a file.
  Undo takes a loaded file back.
- **Choose a style** in Settings, under Appearance, to change the whole look with one click. Clear Day,
  Ink, Paper, Quiet and Large each set the glass, the colors, the menu bar, the dock and the Control Hub
  together, and As It Comes puts all of these back to their usual values. You can change any of it
  afterwards. Your wallpaper stays as it is unless you tick Also change the wallpaper first. Undo takes
  the style back, and the wallpaper with it.
- **Choose a wallpaper** in Settings, under Wallpaper. A click on a design puts it on your desktop, and
  Any takes one of them for you. Below the designs you choose its colors, or turn them round the color
  wheel, and whether the picture is light, dark, or changes with dark mode in Windows or in the Control
  Hub. While a design is up, Another One draws another picture of the same design and colors, and
  Previous One goes back through the last eight. If you choose Every day in the row Change it by itself,
  a new one comes after midnight, of another design if you chose Any, and Previous One cannot be used
  until you switch that off. Save a Copy writes the design you have chosen into the folder WowOS in your
  Pictures folder, whatever picture is on your desktop, at the size of this display or at 4K, 5K, 6K or
  8K, and Show in Folder opens it. Put Back the One from Before gives you the picture you had before
  WowOS changed it, and so does Reset This Page there. If your old background was Windows Spotlight, what
  comes back is the one picture it showed, and you switch Spotlight on again in Windows Settings. If you
  choose another picture in Windows, WowOS leaves it alone and says so on the page. A click on a design
  puts WowOS's back. With several displays, each gets a picture of its own size, and you choose whether
  it is the same picture everywhere or another on each. With several virtual desktops, a new picture
  reaches only the one in front. When you quit WowOS, the picture stays.
- **Show your own pictures** with Choose Folder… on the same page. Windows shows the pictures of that
  folder one after the other, on every display. You choose how often the picture changes, whether they
  come in a random order, and whether a picture fills the screen or is shown whole. WowOS only starts the
  slideshow and never changes your pictures. If the folder is empty or gone, your desktop is left as it
  was, and the page says so. Put Back the One from Before works here, too.
- **Choose the glass** in Settings, under Appearance. In the row Glass you choose Liquid or Frosted, and
  in the row Strength you go from Clear through Thin, Standard and Dense to Solid. The menu bar and the
  dock can have a strength of their own, under Menu Bar and Dock. Text on glass is Automatic, or always
  Light or Dark. The accent color is one of eight colors, the color Windows uses, or one taken from your
  wallpaper, and the menus, Search, the Control Hub and Settings follow it. Animations can be As in
  Windows or Fewer. If you had WowOS before, its glass is now the liquid kind. For the glass you had,
  choose Frosted there. When Windows has its transparency effects off (Windows' own Settings, under
  Accessibility, Visual effects), all glass is solid.
- **Choose how app icons look** in Settings, under Appearance, in the row App icons. With In one shape,
  every app sits on a tile of the same shape and size, wherever WowOS shows it. With As they are, each app
  keeps its own picture. Folders, files, and the dock's own Files, App Grid and Recycle Bin look the same
  either way.

## Running modes

| Start it with | What it does |
|---|---|
| nothing | **In the taskbar's place.** Hides the Windows taskbar, keeps other apps' windows out from under the bar and dock, and opens Search when you press the Windows key by itself. The first and the last can be switched off in Settings, and WowOS remembers it. To see the taskbar for a moment, choose Show Windows Taskbar in the menu at the far left of the menu bar; it is there until you hide it again or quit, and the next start hides it again. To have more room for windows, let the dock hide itself (Settings, Dock). |
| `--beside` | **Beside the taskbar.** The bar and dock appear, other apps' windows are kept out from under them, and the shortcuts work, but the Windows taskbar stays as it is with the dock above it, and the Windows key goes on opening Start, unless you ask WowOS to take its place: in Settings, General, "Hide the Windows taskbar" then tries it for 20 seconds and asks whether to keep it. |
| `--full` | The same as nothing. A build for development, which starts with `--safe`, takes the taskbar's place only with this. |
| `--safe` | Touches nothing outside its own windows: no shortcut, no change to the list of apps that open at sign-in, and no change to the wallpaper (Save a Copy still works). For development and automated checks. Setting the environment variable `WOWOS_SAFE=1` forces this whatever else is asked. |
| `--welcome` | Shows the welcome of the first start at this start too, in any mode. It waits while a game or a film has the whole screen. It is no mode: it changes nothing else. While WowOS is running, Settings, About, Show the welcome does the same. |

One copy runs at a time, and starting it again does nothing. If the one that runs was started from another
folder, an older version for example, WowOS asks whether to quit that one and use this one instead. (It cannot tell
where a copy runs from that has only just started or was started with `--safe`, and then does nothing.) If Windows
opened the other one when you sign in, it opens this one from then on. To change the mode, quit WowOS first. Open WowOS
when I sign in (Settings, General) starts it with nothing after its name, so in the taskbar's place unless you
have switched that off. A copy in the build folder is refused: install WowOS first.

The first two modes keep room free at the edges of the screen. Windows has it back at once when WowOS
quits, and also when WowOS is ended by force. Meanwhile Windows arranges the desktop's icons in what is
left, so some of them may be in another column while WowOS runs. If you place your icons by hand
instead of letting Windows arrange them, an icon that had to give way may not go back by itself.

## Getting the taskbar back

When WowOS hides the taskbar it changes two things that are yours: whether the taskbar hides
automatically, and whether it can be seen. It writes down how they were before touching them, and
puts them back:

- when you quit WowOS, choose Show Windows Taskbar in its menu, switch "Hide the Windows taskbar" off, sign
  out or shut down;
- with `--beside`, when the 20 seconds of the trial are over and you have not said Keep, or you say Put It
  Back or press Escape, or you close the Settings window;
- if WowOS stops responding for about half a minute, or the web engine it draws with ends;
- if WowOS crashes or is ended from Task Manager, through a small second program,
  `wowos-guard.exe`, that only watches for that. It has to be in the same folder as `wowos.exe`;
  without it WowOS leaves the taskbar alone;
- the next time WowOS starts, if anything was left behind;
- the next time you sign in, if all else failed.

Your settings do not change until you say Keep. So a computer that is switched off during a trial does not
hide the taskbar again, and what WowOS wrote down beforehand puts it back the next time you sign in. If WowOS
is ended by force while the taskbar is kept hidden, the guard brings the taskbar back, and it goes again the
next time you start WowOS. To stop that, switch "Hide the Windows taskbar" off, or run
`wowos.exe --restore-taskbar` and then switch it off.

You can also ask for it yourself at any time:

```powershell
.\target\release\wowos.exe --restore-taskbar
```

That works whether or not WowOS is running. If it is running, it stops managing the taskbar
until you start it again.

Three of these have been seen to work with a taskbar that was really hidden: quitting, ending WowOS by force,
after which everything was back in 1.3 seconds, and ending it together with its whole process tree. Show Windows
Taskbar was seen to work in an earlier form, which switched the setting off. As it is now, showing the taskbar only
for the moment, it has been tested with stand-ins only, like the other ways back.

WowOS leaves the taskbar alone, and says so in Settings, when the taskbar is not at the bottom
of the screen. While it is hidden, Windows' own switch "Automatically hide the taskbar" does not bring it back:
WowOS's menu and WowOS's switch do. With several displays the taskbar of each is hidden, and the dock is on one.

What is only on the taskbar is out of reach while it is hidden. Above all these are the small icons beside its
clock, such as those of OneDrive, an antivirus program or a VPN, which WowOS does not show yet. Choose Show
Windows Taskbar in the menu at the far left of the menu bar, click what you need, and choose Hide Windows Taskbar
there. If you forget, the next start of WowOS hides it.

## Getting your wallpaper back

WowOS changes your wallpaper only when you ask for it: with a design or a folder of pictures on the
Wallpaper page, or with a style if you ticked Also change the wallpaper. Before it changes a display for
the first time, it makes a copy of the picture that the display shows, and writes down how pictures lay,
what color was behind them, and whether the desktop was a slideshow. The copies are in
`%LOCALAPPDATA%\WowOS\wallpapers`, and the note is `%LOCALAPPDATA%\WowOS\wallpaper.json` (in
`%LOCALAPPDATA%\Oriel` if you used the program under its [earlier name](#privacy)). WowOS puts all
that back:

- when you press Put Back the One from Before, reset the Wallpaper page, or take back a style that changed
  the wallpaper (As It Comes does the same with its tick on);
- when you uninstall WowOS and ask for its data to be deleted (see below).

It does not put it back when you quit WowOS, or when WowOS ends in any other way. The picture stays, as
dark mode does, and a slideshow of your own pictures goes on, because Windows shows it. It puts back only
the displays that show WowOS's picture, or the slideshow that WowOS started. A display where you have
chosen another picture keeps it. If the file of your old picture is gone, WowOS puts back its copy. If the
note is lost while WowOS's picture is up, WowOS cannot know what was there before. The page says so, and
you choose another picture in Windows Settings, Personalization, Background.

## Install and uninstall

`npm run installer` packs your build into a setup file. It installs for you alone, asks for no
administrator rights, and can be removed under Settings, Apps, Installed apps. Uninstalling gives the
taskbar back first, and keeps your settings unless you ask for them to be deleted. If you ask for them
to be deleted, it puts your old desktop picture back first, as well. If it cannot, it keeps the copy and
the note of it, in the two places named above, says where they are, and you can delete them by hand when
you do not need them. If WowOS held the only copy of your old picture left (the file of the picture
itself was gone), the uninstaller saves that copy into the folder WowOS in your Pictures folder, as
"Wallpaper from before", and says so.

**Nobody has run the installer or the uninstaller yet.** Try them in a virtual machine or a spare
Windows account first. [docs/INSTALLER.md](docs/INSTALLER.md) says what they do and how to try them. The
uninstaller looks for WowOS's notes and data only in the folders named WowOS: if yours are still named Oriel
(see [Privacy](#privacy)), that document says what to do first.

## Privacy

WowOS has no telemetry and makes no network requests. The web engine that draws its windows (WebView2,
part of Windows) would ask Microsoft for its configuration, so WowOS starts it cut off from everything
but your own computer. "Search the web" opens your own browser with what you typed.

Its settings, which include where the folders you keep in the dock are, and a plain-text log stay on your
computer, under `%APPDATA%\WowOS` and `%LOCALAPPDATA%\WowOS`. If you used the program while it was called Oriel
(up to version 0.3.2), the two folders it made then are named Oriel, and WowOS goes on using them as they are: nothing
is moved, and wherever this page says `%APPDATA%\WowOS` or `%LOCALAPPDATA%\WowOS`, yours is `%APPDATA%\Oriel` or
`%LOCALAPPDATA%\Oriel`. The log is written without the names of your
apps, windows, files or folders, and without what you search for. What Search finds is held in memory only
while Search is open. WowOS looks into Downloads, or into a folder you keep in the dock, when you click on
it, and forgets what is there when you close the list. Which apps have sound is looked at only while the
Control Hub lists them, and so are the load of the processor and of the memory, where the hub shows them.
Quick Preview, and the preview beside the results of Search, read a file to show it, and forget it when it
goes. The live pictures of windows, next to the dock and in All Windows, are drawn by Windows itself:
WowOS says where, and never sees them. The wallpaper is drawn on your computer, and nothing is downloaded.
The copy of the picture you had before is kept under `%LOCALAPPDATA%\WowOS`, and so is where your folder
of pictures is, if you chose one. Copies of designs that you save go to the folder WowOS in your Pictures
folder.

What you open from Search is written down only if you switch on Learn what I open. WowOS then keeps a list
of the apps, Files, Downloads and the Recycle Bin, the pages of Windows Settings and a few actions that
you opened there, and of how often, in `%LOCALAPPDATA%\WowOS\used.json`. What you typed is never in it,
and neither are files, windows or sums. The button Forget empties the list, and switching this off
deletes it.

The settings are one file, `settings.json`, beside a copy of the one before it (`settings.json.bak`). If a value in
the file is wrong, WowOS keeps all the others, takes that one from the copy if the copy has a good one, and else uses
the usual value. A file that cannot be read at all is not used: WowOS reads the copy, and if that fails too, starts
with the usual settings. This version writes version 2 of the file. The first time it saves over a file of version 1,
it keeps that file once, as `settings.json.v1`, beside it. A copy of WowOS that is older than this cannot read
version 2. It does not use that file, and when it saves it keeps it first, as `settings.json.v2`, so that it is not
lost. To go back by hand, quit WowOS and copy `settings.json.v1` over `settings.json`; to come forward again, copy
`settings.json.v2`. The two are not merged, so what you changed in one is not in the other.

When a part of the web engine crashes, the engine writes down what it was doing, and pieces of what was on
the screen can be among that. Usually Windows may send this to Microsoft if you have agreed to such reports.
WowOS tells the engine not to send it, and deletes it.

WowOS uses a keyboard hook only while something needs one: opening Search with the Windows key while the
taskbar is hidden, and `Alt+Tab` if you have switched on the App Switcher. For the first it notices whether the Windows key was
pressed alone. For the second it keeps the `Tab` of `Alt+Tab` from the app in front and, for as long as the
switcher is open, the keys that steer it: `Tab`, the arrow keys, `Home`, `End`, `Enter` and `Escape`. Every other
key goes through untouched, and none is written down.

Quick Preview needs no hook. While a list of files has the keyboard, Windows tells WowOS of Space, and of Escape
when a preview is open. WowOS also asks whether an arrow key or a mouse button was used to select a file. Quick
Preview sees nothing of what you type. To know when a game has the screen, WowOS compares the
program in front with the list of games that Windows keeps, and writes neither down.

## How it is built

A Rust core does everything that involves Windows; the interface is web content (Svelte) shown
in transparent windows through Tauri and WebView2. The whole interface also runs in an ordinary
browser against a stand-in core, which is how most of it is developed.

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): how it works and why.
- [docs/ROADMAP.md](docs/ROADMAP.md): what is done and what comes next.
- [docs/CHANGELOG.md](docs/CHANGELOG.md): what is new in each version, for the people who use it.
- [CONTRIBUTING.md](CONTRIBUTING.md): building, testing and changing it.
- [docs/INSTALLER.md](docs/INSTALLER.md): the setup file.
- [docs/ASSETS.md](docs/ASSETS.md): where every drawing and dependency comes from.

WowOS is built from open-source packages, the Rust standard library and Microsoft's WebView2
loader. The installer puts their licenses beside the program, in `THIRD-PARTY-LICENSES.txt`.

## Questions people ask

**Does WowOS replace the Windows shell?**
No. Explorer goes on running and WowOS runs beside it, as an ordinary program with your own rights. It hides the
taskbar and gives it back; it does not remove, patch or restart anything of Windows.

**How do I get my taskbar back?**
Quit WowOS, from the menu at the far left of its menu bar. If that is not possible, run `wowos.exe --restore-taskbar`,
which works whether WowOS runs or not. [Getting the taskbar back](#getting-the-taskbar-back) lists every way,
and which of them have been seen to work.

**Where is the download?**
There is none yet. WowOS is early, nobody has used it for a whole day, and its setup file has never been run. Until
that has changed you [build it yourself](#build-and-run), which takes Rust, Node.js and a few minutes.

**Does it send anything anywhere?**
No. It makes no network requests, and it starts the web engine that draws its windows cut off from everything
but your own computer. [Privacy](#privacy) says what it keeps, and where.

**Is this macOS for Windows?**
It gives a Windows desktop that arrangement: a menu bar at the top, a dock at the bottom, a grid of apps, one search
field. It is not a copy of anything. Everything in it is the project's own work, from the code to the icons and the wallpapers, and its parts have
names of their own, such as App Grid, Control Hub and Quick Preview. See [Independence](#independence).

**I used it when it was called Oriel. What happens to my settings?**
Nothing. WowOS goes on with the folders that Oriel made, so your settings, your dock and the note of the wallpaper
you had before are all there, and a settings file that you saved then can still be loaded. Start WowOS while an
old copy runs and it asks whether to quit the other one. The old program files (`oriel.exe`, `oriel-guard.exe`)
can be deleted afterwards.

**Something does not work.**
[Open an issue](https://github.com/prateeekranga/WowOS/issues/new/choose), with what [Reporting a problem](CONTRIBUTING.md#reporting-a-problem)
asks for. Something that could be used against other people goes to [SECURITY.md](SECURITY.md) instead.

## Contributing

Changes are welcome: repairs, tests on computers that are not like the one it was written on (several displays,
other scalings, a taskbar that hides), and the things on the [roadmap](docs/ROADMAP.md).
[CONTRIBUTING.md](CONTRIBUTING.md) says how to build it, how to work on the interface in a browser without building
the program at all, how to check a change, and the rules a change has to keep. For anything larger than a small
repair, open an issue first. Everybody who takes part keeps to the [code of conduct](CODE_OF_CONDUCT.md).

## License

WowOS is open source under the [MIT License](LICENSE): you may use it, change it and pass it on, also for money, as
long as the copyright notice and the license text stay with it. It comes without any warranty.

The packages it is built from keep their own licenses. They are listed, with their texts, in
`THIRD-PARTY-LICENSES.txt`, which `npm run licences` writes and the installer puts beside the program.

## Independence

WowOS is an independent project, written from scratch. It is not made by, endorsed by or
affiliated with Microsoft or Apple. It uses no artwork, fonts or code from either, or from other
desktop shells. Windows is a trademark of Microsoft, and macOS is a trademark of Apple.
